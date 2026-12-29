mod build_identity;
#[allow(dead_code)]
mod mcp;

use serde_json::{Value, json};
use std::io::{IsTerminal, Read, Write};
use std::net::TcpStream;
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use atk_mesh::{command_catalog, feedback, viewer_context};
mod recording;
mod transaction_jobs;

mod discovery;
mod managed_editor;
mod mesh_mcp;
fn main() {
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--editor")) {
        if let Err(error) = managed_editor::run() {
            eprintln!("{error}");
            std::process::exit(1);
        }
        return;
    }
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--interfaces")) {
        if let Err(error) = discovery::interfaces() {
            eprintln!("{error}");
            std::process::exit(1);
        }
        return;
    }
    if std::env::args_os().skip(1).eq([std::ffi::OsStr::new("--discover")]) {
        if let Err(error) = discovery::discover() {
            eprintln!("{error}");
            std::process::exit(1);
        }
        return;
    }
    if std::env::args_os().skip(1).eq([std::ffi::OsStr::new("--manifest")]) {
        let manifest = serde_json::json!({
            "editor": {"schema":1,"scope":"session","actions":["status","renew","pin","unpin","close_when_idle"],"transport":"--editor"},
            "interfaces": {"schema":1,"args":["--interfaces","SESSION"],"root":"cwd"},
            "exchange": {
                "schema": 1,
                "inputs": [{"format":"atk/material-v1","command":"material_import","mode":"snapshot","usage":"Import from the same project with session and material_revision. Requires packed ORM. Use a new name or replace:true with current Mesh revision."},
                    {"format":"image/png","command":"texture_import","mode":"file","usage":"Stage a nonanimated PNG inside the Mesh workspace, pass relative path. Maximum 4096x4096 and 80 MiB. Requires editor."},
                    {"format":"atk/cad-snapshot-v1","command":"import_obj","mode":"adapter","usage":"Use the CAD adapter, not raw JSON. Converts Z-up mm to Y-up metres and retains placement names."},
                    {"format":"atk/registered-contours-v1","command":"extrude_polygon","mode":"mapping","usage":"Map a simple closed contour to points, use its axis and supply depth in metres. Handle holes separately."}],
                "outputs": [{"format":"atk/material-source-v1","command":"material_source","usage":"Supply the Mesh revision and texture or UV scope, then call texture_from_mesh in Materials."},{"format":"image/png","command":"capture","usage":"Use editor port and --output preview.png"}]
            },
            "discovery": {"schema":1,"args":["--discover"],"root":"cwd"},
            "schema": 1,
            "id": "mesh",
            "version": env!("CARGO_PKG_VERSION"),
            "capabilities": ["mesh.edit", "mesh.import", "mesh.export", "mesh.offline_build"],
            "produces": ["model/gltf-binary", "model/obj", "model/stl"],
            "consumes": ["application/json", "model/gltf-binary"],
            "usage": "atk-mesh-cli --new-workspace .mesh/workspaces/model --file recipes/model.json --output model.glb for offline builds. Use --port PORT for an existing editor."
        });
        println!("{manifest}");
        return;
    }

    let mut replied = false;
    if let Err(error) = run(&mut replied) {
        if !replied {
            println!("{}", serde_json::json!({"ok": false, "error": error.to_string()}));
        }
        eprintln!("{error}");
        std::process::exit(1);
    }
}

fn offline_build(workspace: &Path, output: &Path, request: Value) -> Result<(), Box<dyn std::error::Error>> {
    let Value::Array(commands) = request else {
        return Err("--new-workspace requires a JSON array of document commands".into());
    };
    if !output.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("glb")) {
        return Err("offline output must end in .glb".into());
    }
    if output.try_exists()? || workspace.try_exists()? {
        return Err("choose a fresh workspace and GLB output".into());
    }

    let mut document = atk_mesh::Document::empty();
    let count = commands.len();
    let mut intent = None;
    let mut construction = atk_mesh::Construction::default();
    let mut bindings = atk_mesh::composition::Bindings::default();
    for (index, mut command) in commands.into_iter().enumerate() {
        let step_error = |error: String| format!("command {}: {error}", index + 1);
        if command["command"] == "intent" {
            if command.get("as").is_some() {
                return Err(step_error("offline intent metadata cannot bind a result".into()).into());
            }
            if let Some(value) = command.get("description") {
                intent = Some(value.as_str().ok_or("intent description must be text")?.trim().to_owned());
            }
            continue;
        }
        let name = bindings.prepare(&mut command).map_err(step_error)?;
        construction.observe(&command);
        if let Some(name) = name {
            let result = document.execute(command).map_err(step_error)?;
            bindings.record(name, &result);
        } else {
            document.execute_recipe_step(command).map_err(step_error)?;
        }
    }
    let export = document.execute(json!({"command":"export","format":"glb"}))?;
    let encoded = export["glb_base64"].as_str().ok_or("missing GLB payload")?;
    let bytes = atk_mesh::base64::decode(encoded)?;

    atk_mesh::session::Session::create_tree(workspace, &document)?;
    std::fs::create_dir_all(output.parent().unwrap_or(Path::new(".")))?;
    let mut file = std::fs::File::create_new(output)?;
    file.write_all(&bytes)?;
    let mut result = json!({"commands":count,"revision":document.revision(),"bytes":bytes.len()});
    let description = intent.as_deref().filter(|text| !text.is_empty());
    if let Some(description) = description {
        let mut session = atk_mesh::session::Session::open_workspace(workspace.to_owned())?;
        let reply = session.execute(json!({"command":"intent","description":description}));
        if reply["ok"] != true {
            return Err(reply.to_string().into());
        }
        result["modelling_intent"] = reply["result"]["description"].clone();
    } else {
        result["brief_advice"] = json!({"kind":"missing_brief","message":"Infer the finished asset from the request. Save a subject-specific intent for review or handoff."});
    }
    construction.suggest_for_document(&mut result, &mut Default::default(), description, &document);
    println!("{}", json!({"ok":true,"result":result}));
    Ok(())
}

fn stream_updates(root: &Path) -> Result<(), Box<dyn std::error::Error>> {
    use std::io::BufRead;

    let mut output = std::io::stdout().lock();
    for line in std::io::stdin().lock().lines() {
        let line = line?;
        let commands: Vec<String> = serde_json::from_str(&line)?;
        let result = atk_mesh::mesh_tree::storage::update(root, &commands)?;
        let reply = json!({"ok":true,"result":result});
        writeln!(output, "{reply}")?;
        output.flush()?;
    }
    Ok(())
}

fn run(replied: &mut bool) -> Result<(), Box<dyn std::error::Error>> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    if arguments.first().is_some_and(|arg| arg == "tree") {
        let result = match &arguments[1..] {
            [action] if action == "help" => json!(include_str!("mesh_tree/modeling.md")),
            [action, topic] if action == "help" && topic == "compatibility" => {
                json!(include_str!("mesh_tree/compatibility.md"))
            }
            [action, root] if action == "new" => {
                let path = Path::new(root);
                if path.try_exists()? {
                    return Err("choose a new workspace path".into());
                }
                atk_mesh::session::Session::create_tree(path, &atk_mesh::Document::empty())?;
                json!({"revision":0,"objects":0})
            }
            [action,source,output,targets @ ..] if action=="generate-lods" && !targets.is_empty()=>{
                let unwrap = targets[0] == "--reunwrap";
                let mut args = &targets[usize::from(unwrap)..];
                let mut protect = Vec::new();
                if let [flag, ids, rest @ ..] = args && flag == "--protect" {
                    protect = serde_json::from_str::<Vec<u64>>(ids)?;
                    args = rest;
                }
                let counts = args.iter()
                    .map(|x| x.parse::<usize>()).collect::<Result<Vec<_>,_>>()?;
                if counts.is_empty() || counts.contains(&0) || counts.windows(2).any(|p|p[0]<=p[1]) {return Err("provide decreasing triangle budgets".into())}
                let dest=Path::new(output);
                let master = atk_mesh::mesh_tree::storage::open(Path::new(source))?;
                std::fs::create_dir(dest)?;
                let mut levels=vec![];
                for (i,n) in counts.into_iter().enumerate(){
                    let path=dest.join(format!("lod{i}"));
                    let result=atk_mesh::mesh_tree::storage::lod(&master,&path,n,unwrap,&protect)?;
                    levels.push(json!({"path":path,"result":result}));
                }
                json!({"levels":levels})
            }
            [action, source, output, flags @ ..] if action == "export-glb" && (flags.is_empty() || flags == ["--compact"]) => {
                let path = Path::new(output);
                if !path.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("glb")) {
                    return Err("expected a new .glb file".into());
                }
                let mut doc = atk_mesh::mesh_tree::storage::open(Path::new(source))?;
                let export = doc.execute(json!({"command":"export","format":"glb","compact_vertices":!flags.is_empty()}))?;
                let encoded = export["glb_base64"].as_str().ok_or("missing GLB payload")?;
                let bytes = atk_mesh::base64::decode(encoded)?;
                std::fs::File::create_new(path)?.write_all(&bytes)?;
                json!({"bytes":bytes.len(),"revision":doc.revision()})
            }
            [action, source, output] if action == "branch" => atk_mesh::mesh_tree::storage::branch(Path::new(source), Path::new(output))?,
            [action, source, output] if action == "promote" => atk_mesh::mesh_tree::storage::promote(Path::new(source), Path::new(output))?,
            [action, source, candidates @ ..] if action == "compare" => atk_mesh::mesh_tree::storage::compare(Path::new(source), candidates)?,
            [action, source, flag] if action == "update" && flag == "--stream" => {
                return stream_updates(Path::new(source));
            }
            [action, source, commands @ ..] if action == "update" => atk_mesh::mesh_tree::storage::update(Path::new(source), commands)?,
            [action, source, output] if action == "sparse" => atk_mesh::mesh_tree::storage::create_sparse(Path::new(source), Path::new(output))?,
            [action, source, output] if action == "migrate" => atk_mesh::mesh_tree::storage::revise(Path::new(source), Path::new(output), &[])?,
            [action, source, output, commands @ ..] if action == "revise" && !commands.is_empty() => atk_mesh::mesh_tree::storage::revise(Path::new(source), Path::new(output), commands)?,
            [action, source, output] if action == "legacy" => {
                let doc = atk_mesh::mesh_tree::storage::open(Path::new(source))?;
                atk_mesh::session::Session::create_from_document(Path::new(output), &doc)?;
                json!({"revision":doc.revision()})
            }
            [action, source, root, output, commands @ ..] if action == "edit" => atk_mesh::mesh_tree::edit(Path::new(source), Path::new(root), Path::new(output), commands)?,
            [action, source, root] if action == "export-pages" => atk_mesh::mesh_tree::export_pages(Path::new(source), Path::new(root))?,
            [action, source, root] if action == "export-json" => atk_mesh::mesh_tree::export_json(Path::new(source), Path::new(root))?,
            [action, source, root] if action == "export" => atk_mesh::mesh_tree::run(Path::new(source), Path::new(root), None)?,
            [action, source, root, output] if action == "apply" => atk_mesh::mesh_tree::run(Path::new(source), Path::new(root), Some(Path::new(output)))?,
            _ => return Err("See atk-mesh-cli tree help for native revisions, in-place updates and snapshot compatibility".into()),
        };
        println!("{}", json!({"ok":true,"result":result}));
        return Ok(());
    }
    if arguments.first().is_some_and(|arg| arg == "discover") {
        let intent = arguments[1..].join(" ");
        if arguments.get(1).is_some_and(|arg| arg == "--commands") {
            let reply = mesh_mcp::schema(&json!({"names":&arguments[2..]}))?;
            println!("{reply}");
            return Ok(());
        }
        let result = if arguments.get(1).is_some_and(|arg| arg == "--brief") {
            atk_mesh::discover_techniques(&json!({"intent":arguments[2..].join(" "),"brief":true}))?
        } else if arguments.get(1).is_some_and(|arg| arg == "--topic") {
            if !(3..=4).contains(&arguments.len()) {
                return Err("use discover --topic TOPIC [OFFSET]".into());
            }
            let offset = arguments.get(3).map(|value| value.parse::<usize>()).transpose()?.unwrap_or(0);
            let request = json!({"command":"help","topic":arguments[2],"offset":offset,"limit":256});
            atk_mesh::Document::empty().execute(request)?
        } else if intent.is_empty() {
            atk_mesh::Document::empty().execute(json!({"command":"help","topic":"workflow"}))?
        } else {
            atk_mesh::discover_techniques(&json!({"intent":intent}))?
        };
        println!("{}", json!({"ok":true,"result":result}));
        return Ok(());
    }
    if arguments.as_slice() == ["--commands"] {
        println!("{}", json!({"tools":command_catalog::cli_tools()}));
        return Ok(());
    }

    if arguments.first().is_some_and(|argument| argument == "--replay") {
        return match arguments.as_slice() {
            [_, path] => recording::replay(Path::new(path), None),
            [_, path, option, value] if option == "--frame" => {
                let frame = value.parse().map_err(|_| "--frame requires a nonnegative number")?;
                recording::replay(Path::new(path), Some(frame))
            }
            _ => Err("Use --replay FILE [--frame NUMBER]".into()),
        };
    }
    if arguments.len() == 1 && matches!(arguments[0].as_str(), "--help" | "-h") {
        println!(
            "atk-mesh-cli tree help  (native operations and examples)\natk-mesh-cli tree branch SOURCE DESTINATION\natk-mesh-cli tree compare SOURCE CANDIDATE [CANDIDATE ...]\natk-mesh-cli tree promote CANDIDATE SOURCE\natk-mesh-cli tree update WORKSPACE --stream  (one JSON argument array per line)\natk-mesh-cli tree update WORKSPACE OP PATH ARGS [-- OP PATH ARGS ...]\natk-mesh-cli tree new WORKSPACE\natk-mesh-cli tree export-glb WORKSPACE NEW.glb\natk-mesh-cli tree sparse SOURCE DESTINATION  (managed edits, schema 5)\natk-mesh-cli tree migrate SOURCE DESTINATION  (editable files, schema 4)\natk-mesh-cli tree revise SOURCE DESTINATION OP PATH ARGS [-- OP PATH ARGS ...]\natk-mesh-cli tree help compatibility  (checked file exchange and older formats)\n\natk-mesh-cli discover  (choose a construction strategy)\natk-mesh-cli discover --brief INTENT  (original manufactured asset procedure and signatures)\natk-mesh-cli discover --commands NAME...  (1..16 short signatures)\natk-mesh-cli discover INTENT  (find modeling techniques before choosing commands, no editor needed)\natk-mesh-cli discover --topic TOPIC [OFFSET]  (read a help topic offline)\natk-mesh-cli discover FAMILY ACTION  (read parameters and usage without an editor)\natk-mesh-cli [--port PORT] [--batch] [--input FILE | JSON | -] [--output FILE]\natk-mesh-cli [--port PORT] --list-workspaces\n\nSend JSON commands to a running mesh editor. The editor's port selects the mesh.\nWith no input, read stdin. The legacy form atk-mesh-cli JSON OUTPUT is supported.\n\n      --list-workspaces  List meshes discovered by the project viewer\n  -i, --input FILE       Read command JSON from a UTF-8 file\n  -o, --output FILE      Save an artifact or result JSON\n      --batch            Send a JSON array in one request\n      --port PORT        Server port printed by atk-mesh (overrides MESH_PORT; legacy default 7878)\n      --timeout SECONDS  Optional socket read timeout for commands\n  -h, --help             Show this help\n  -V, --version          Show version\n\nExit status: 0 for success, 1 for command, input, connection or output errors.\nServer replies are JSON on stdout; diagnostics go to stderr."
        );
        println!(
            "\nDiscover commands: echo '{{\"command\":\"help\"}}' | atk-mesh-cli --port 7879\nRead workflow: echo '{{\"command\":\"help\",\"topic\":\"workflow\"}}' | atk-mesh-cli --port 7879"
        );
        println!(
            "\nSend a JSON array to run commands in order. Use --batch to require an array. Stops at the first error; earlier commands remain applied. Each reply is one JSON line. --output is unavailable for arrays."
        );
        println!("Use --file FILE as an alias for --input FILE, or --command JSON for inline input.");
        println!("Offline build: atk-mesh-cli --new-workspace DIR --file commands.json --output model.glb. Supply a document command array and fresh destinations.");
        println!("Transactions return a job receipt by default. Use --wait for a blocking transaction.");
        println!("Use --debug to record requests, replies, and session state. Use --replay FILE [--frame NUMBER] to read a recording.");
        println!("\nLocal reconstruction commands: reference_guides (JSON/SVG), depth_mesh, fit_depth and reconstruct_volume (project JSON/OBJ). Use --input and --output with no editor required.");
        println!("\nMesh sculpting: send JSON help with topic \"local-sculpting\" to an editor for move_vertices, sculpt_stroke, and local connectivity checks.");
        println!("\nLocal feedback commands: feedback_submit (kind, summary, goal, observed) and feedback_list (optional kind, limit, before). Run as single JSON requests without an editor. MESH_FEEDBACK_DIR overrides the per-user inbox.");
        println!("\nUse --mcp with --port PORT or --project DIR --session NAME for stdio MCP. Add --compact for interactive modelling with mesh_edit previews. Use --commands for machine-readable help.");
        println!("Use --project ROOT for local viewer context, snapshot queries and review_feedback, including in stdio MCP.");
        return Ok(());
    }

    if arguments.len() == 1 && matches!(arguments[0].as_str(), "--version" | "-V") {
        build_identity::print_version()?;
        println!("Features: batch, request-correlation, configurable-read-timeout");
        return Ok(());
    }

    let mut workspace = None;
    let mut source = None;
    let mut command = None;
    let mut output = None;
    let mut port = None;
    let mut project = None;
    let mut timeout = None;
    let mut list_workspaces = false;
    let mut positional = Vec::new();
    let mut batch = false;
    let mut wait = false;
    let mut debug = false;
    let mut mcp_mode = false;
    let mut offline = false;
    let mut compact = false;
    let mut session = None;
    let mut batch_guidance = true;
    let mut arguments = arguments.iter();
    while let Some(argument) = arguments.next() {
        match argument.as_str() {
            "--debug" if !debug => debug = true,
            "--mcp" => mcp_mode = true,
            "--offline" => offline = true,
            "--compact" => compact = true,
            "--no-batch-guidance" => batch_guidance = false,
            "--wait" => wait = true,
            "--batch" => {
                if batch {
                    return Err("--batch specified more than once".into());
                }
                batch = true;
            }
            "--list-workspaces" => {
                if list_workspaces {
                    return Err("--list-workspaces specified more than once".into());
                }
                list_workspaces = true;
            }
            "-i" | "--input" | "--file" | "--command" | "-o" | "--output" | "--port" | "--timeout" | "--project" | "--new-workspace" | "--session" => {
                let value = arguments
                    .next()
                    .ok_or_else(|| format!("{argument} requires a value"))?;
                let target = match argument.as_str() {
                    "-i" | "--input" | "--file" => &mut source,
                    "--command" => &mut command,
                    "-o" | "--output" => &mut output,
                    "--timeout" => &mut timeout,
                    "--project" => &mut project,
                    "--session" => &mut session,
                    "--new-workspace" => &mut workspace,
                    _ => &mut port,
                };
                let previous = target.replace(value.clone());
                if previous.is_some() {
                    return Err(format!("{argument} specified more than once").into());
                }
            }
            "--" => {
                positional.extend(arguments.cloned());
                break;
            }
            "-" => positional.push(argument.clone()),
            value if value.starts_with('-') => {
                return Err(format!("unknown option: {value}; use --help").into());
            }
            _ => positional.push(argument.clone()),
        }
    }
    let explicit_sources = usize::from(source.is_some()) + usize::from(command.is_some());
    if positional.len() > 2 || explicit_sources > 1 || (explicit_sources > 0 && !positional.is_empty()) {
        return Err(
            "use one JSON argument or --input FILE, and at most one output path; see --help".into(),
        );
    }

    if positional.len() == 2 {
        let previous = output.replace(positional[1].clone());
        if previous.is_some() {
            return Err("output specified more than once".into());
        }
    }

    let read_port = || -> Result<u16, &'static str> {
        let value = port.clone().unwrap_or_else(|| std::env::var("MESH_PORT").unwrap_or_else(|_| "7878".into()));
        value.parse().ok().filter(|port| *port != 0).ok_or("port must be an integer from 1 to 65535")
    };
    let timeout = timeout
        .map(|value| {
            value.parse::<u64>().ok().filter(|seconds| *seconds > 0)
                .map(Duration::from_secs).ok_or("--timeout must be a positive number of seconds")
        })
        .transpose()?;

    if offline && (!mcp_mode || port.is_some() || project.is_some() || session.is_some()) {
        return Err("--offline requires --mcp without a connection".into());
    }
    let online = mcp_mode || wait || debug || list_workspaces || port.is_some() || timeout.is_some() || project.is_some();
    if workspace.is_some() && online {
        return Err("--new-workspace accepts only command input and a GLB output".into());
    }
    if !mcp_mode && (compact || session.is_some()) {
        return Err("--compact and --session require --mcp".into());
    }
    if mcp_mode {
        *replied = true;
        if batch || wait || debug || list_workspaces || explicit_sources > 0 || output.is_some() || !positional.is_empty() {
            return Err("--mcp accepts only connection options".into());
        }
        if session.is_some() && (port.is_some() || project.is_none()) {
            return Err("--session requires --project and cannot be combined with --port".into());
        }
        let fixed_port = if !offline && session.is_none() { Some(read_port()?) } else { None };
        let tools = mesh_mcp::catalog(compact);
        return Ok(mcp::serve("atk-mesh", &tools, batch_guidance, |name, arguments, params| {
            if name == "mesh_schema" {
                return mesh_mcp::schema(arguments);
            }
            if offline {
                if name != "help" || ["object", "region", "faces", "vertices"].iter().any(|k| arguments.get(k).is_some()) {
                    return Err("select_workspace before requesting live mesh data".into());
                }
                let request = mcp::native_command(name, arguments)?;
                let result = atk_mesh::Document::empty().execute(request)?;
                return Ok(json!({"ok":true,"result":result}));
            }
            if let Some(project) = project.as_deref() {
                let root = Path::new(project);
                let request = if name == "batch" { Value::Null } else { mcp::native_command(name, arguments)? };
                if let Some(result) = viewer_context::run(root, &request, |session| viewer_context::model_revision(root, session)) {
                    return result.map(|result| json!({"ok":true,"result":result}));
                }
            }
            let port = match fixed_port {
                Some(port) => port,
                None => {
                    let lease = managed_editor::lease(Path::new(project.as_ref().unwrap()), session.as_ref().unwrap(), "renew")
                        .map_err(|e| e.to_string())?;
                    lease["result"]["port"].as_u64().ok_or("missing managed editor port")? as u16
                }
            };
            let summarize = compact && params["_meta"]["atk-mesh/raw"] != true;
            // Keep the overlay inline and compact the selection only after resolving the pick.
            let mut adjusted;
            let inventory = name == "query_mesh" && arguments["kind"] == "objects";
            let project_reply = matches!(name, "pick" | "inspect_defects") || inventory;
            let input = if summarize && project_reply && arguments.get("response").is_none() {
                adjusted = arguments.clone();
                adjusted["response"] = if name == "pick" { json!("full") } else { json!("compact") };
                &adjusted
            } else {
                arguments
            };
            let mut reply = mesh_mcp::call(name, input, port, timeout, summarize)?;
            if summarize {
                mesh_mcp::compact_feedback(name, &params["arguments"], &mut reply);
            }
            Ok(reply)
        })?);
    }

    if list_workspaces {
        if batch || debug || explicit_sources > 0 || output.is_some() || !positional.is_empty() {
            return Err("--list-workspaces does not take command input or output".into());
        }
        let response = request_json("GET", "/workspaces", None, read_port()?, timeout.or(Some(Duration::from_secs(120))))?;
        println!("{}", serde_json::to_string(&response)?);
        *replied = true;
        if response["ok"] != true {
            return Err("could not list mesh workspaces; see JSON response on stdout".into());
        }
        return Ok(());
    }

    let mut input = String::new();
    if let Some(json) = command {
        input = json;
    } else if let Some(path) = source {
        if path == "-" {
            std::io::stdin().read_to_string(&mut input)?;
        } else {
            input = std::fs::read_to_string(path)?;
        }
    } else if let Some(value) = positional.first().filter(|value| value.as_str() != "-") {
        input = value.clone();
    } else {
        if std::io::stdin().is_terminal() {
            return Err("provide a JSON command, --input FILE, or piped stdin; see --help".into());
        }
        std::io::stdin().read_to_string(&mut input)?;
    }
    let mut request: Value = serde_json::from_str(input.trim_start_matches('\u{feff}'))?;
    if let Some(path) = workspace {
        let output = output.ok_or("--new-workspace requires --output FILE.glb")?;
        return offline_build(Path::new(&path), Path::new(&output), request);
    }
    if !batch && request["command"] == "mesh_schema" {
        request.as_object_mut().unwrap().remove("command");
        let reply = mesh_mcp::schema(&request)?;
        println!("{reply}");
        return Ok(());
    }
    let transaction = !batch && request["command"] == "transaction";
    if wait && !transaction {
        return Err("--wait applies to a single transaction".into());
    }
    if transaction {
        if wait {
            request["wait"] = json!(true);
        }
        if let Some(job) = transaction_jobs::submission(&request)? {
            if debug || project.is_some() || output.is_some() {
                return Err("background transactions require an editor port and return a job receipt; use --wait with --debug or --output".into());
            }
            eprintln!("Transaction job {}", job["id"].as_str().unwrap());
            let response = submit_transaction(&job, read_port()?, timeout)?;
            println!("{response}");
            *replied = true;
            return if response["ok"] == true { Ok(()) } else { Err("transaction job submission failed".into()) };
        }
    }
    if !batch && let Some(route) = request["command"].as_str().and_then(command_catalog::editor_control_path) {
        if debug || project.is_some() || output.is_some() {
            return Err("editor controls require an editor port and return JSON to stdout".into());
        }
        let timeout = timeout.or_else(|| (route == "/batch-jobs").then_some(Duration::from_secs(10)));
        let response = request_json("POST", route, Some(&request), read_port()?, timeout)?;
        println!("{response}");
        *replied = true;
        return if response["ok"] == true { Ok(()) } else { Err("editor control request failed".into()) };
    }
    if !batch && !request.is_array() {
        if let Some(project) = project.as_deref() {
            let root = Path::new(project);
            if let Some(result) = viewer_context::run(root, &request, |session| viewer_context::model_revision(root, session)) {
                println!("{}", json!({"ok":true,"result":result?}));
                return Ok(());
            }
            return Err("--project is available for viewer context, snapshot queries and review_feedback".into());
        }
        let local = feedback::is_command(&request)
            || request["command"].as_str().is_some_and(atk_mesh::reconstruction::is_local);
        if local {
            let mut recording = if debug {
                Some(recording::Recording::create(Path::new(".mesh/recordings"), "", Value::Null)?)
            } else {
                None
            };
            if let Some(recording) = &mut recording {
                recording.begin(&request)?;
            }
            let result = execute_local(&request, output.as_deref());
            if let Some(recording) = &mut recording {
                let reply = match &result {
                    Ok(reply) => reply.clone(),
                    Err(error) => json!({"ok": false, "error": error.to_string()}),
                };
                recording.finish(&reply, Value::Null)?;
            }
            println!("{}", result?);
            return Ok(());
        }
        let port = read_port()?;
        let recording = open_recording(debug, port, timeout)?;
        return send(request, port, output.as_deref(), timeout, replied, recording);
    }

    if output.is_some() {
        return Err("--batch cannot be combined with --output".into());
    }

    let commands = request
        .as_array()
        .filter(|commands| !commands.is_empty() && commands.len() <= 1024)
        .ok_or("batch input must be a JSON array of 1..1024 commands")?;
    for (index, command) in commands.iter().enumerate() {
        if feedback::is_command(command) {
            return Err(format!("command {}: feedback commands must run without --batch", index + 1).into());
        }
        if !command["command"]
            .as_str()
            .is_some_and(|name| !name.is_empty())
        {
            return Err(format!(
                "command {}: expected a JSON object with a nonempty command string",
                index + 1
            )
            .into());
        }
    }

    let port = read_port()?;
    let mut recording = open_recording(debug, port, timeout)?;
    assign_request_id(&mut request)?;
    if let Some(recording) = &mut recording {
        recording.submit_batch(&request)?;
    }
    let route = if debug { "/command/debug" } else { "/command" };
    let response = request_json("POST", route, Some(&request), port, timeout);
    let mut response = match response {
        Ok(response) => response,
        Err(error) => {
            if let Some(recording) = &mut recording {
                recording.batch_failure(&error.to_string())?;
            }
            return Err(error);
        }
    };
    if let Some(replies) = response["replies"].as_array_mut() {
        if let Some(recording) = &mut recording {
            let commands = request.as_array().expect("validated batch");
            for (command, reply) in commands.iter().zip(replies.iter_mut()) {
                recording.begin(command)?;
                let state = remove_debug_state(reply)?;
                recording.finish(reply, state)?;
            }
        }
        for reply in replies {
            println!("{}", serde_json::to_string(reply)?);
            *replied = true;
        }
    }
    if let Some(replies) = response["replies"].as_array() {
        if let Some(index) = replies.iter().position(|reply| reply["recording_error"].is_string()) {
            return Err(format!("command {}: workspace persistence failed; see recording_error on stdout", index + 1).into());
        }
    }
    if response["ok"] != true {
        if let Some(error) = response["error"].as_str() {
            return Err(error.to_string().into());
        }
        let index = response["failed_command"]
            .as_u64()
            .ok_or("invalid batch response")?;
        return Err(format!("command {index}: command failed; see JSON response on stdout").into());
    }
    Ok(())
}

fn execute_mcp_tool(name: &str, arguments: &Value, port: u16, timeout: Option<Duration>) -> Result<Value, Box<dyn std::error::Error>> {
    if name == "replay" {
        let path = arguments["path"].as_str().ok_or("path must be a string")?;
        let frame = arguments.get("frame").map(|frame| {
            frame.as_u64().and_then(|value| usize::try_from(value).ok()).ok_or("frame must be a nonnegative integer")
        }).transpose()?;
        let mut output = Vec::new();
        recording::replay_to(Path::new(path), frame, &mut output)?;
        let output = String::from_utf8(output)?;
        return Ok(json!({"ok":true,"output":output.trim_end()}));
    }
    if name == "version" {
        return Ok(json!({"ok":true,"version":env!("CARGO_PKG_VERSION")}));
    }
    if name == "list_workspaces" {
        return request_json("GET", "/workspaces", None, port, timeout);
    }
    if let Some(route) = command_catalog::editor_control_path(name) {
        let request = mcp::native_command(name, arguments)?;
        let timeout = timeout.or_else(|| (route == "/batch-jobs").then_some(Duration::from_secs(10)));
        return request_json("POST", route, Some(&request), port, timeout);
    }
    let mut request = if name == "batch" {
        let commands = mcp::batch_commands(arguments)?;
        if ["compact", "save_once", "summary", "preview_summary", "preview_spatial"].iter().any(|key| arguments.get(key).is_some()) {
            mcp::native_command(name, arguments)?
        } else {
            json!(commands)
        }
    } else {
        mcp::native_command(name, arguments)?
    };
    if name == "transaction" && let Some(job) = transaction_jobs::submission(&request)? {
        return submit_transaction(&job, port, timeout);
    }
    if feedback::is_command(&request) || atk_mesh::reconstruction::is_local(name) {
        let output = arguments.get("output_path").and_then(Value::as_str);
        return execute_local(&request, output);
    }
    assign_request_id(&mut request)?;
    request_json("POST", "/command", Some(&request), port, timeout)
}

fn submit_transaction(job: &Value, port: u16, timeout: Option<Duration>) -> Result<Value, Box<dyn std::error::Error>> {
    let timeout = timeout.or(Some(Duration::from_secs(10)));
    request_json("POST", "/batch-jobs", Some(job), port, timeout).map_err(|error| {
        format!("could not confirm transaction job {}: {error}. Check batch_status before retrying with the same job_id", job["id"]).into()
    })
}

fn execute_local(request: &Value, output: Option<&str>) -> Result<Value, Box<dyn std::error::Error>> {
    let result = if feedback::is_command(request) {
        if output.is_some() {
            return Err("feedback commands write their replies to stdout; omit --output".into());
        }
        feedback::run(request)?
    } else {
        atk_mesh::reconstruction::run(request, output)?.ok_or("expected a reconstruction command")?
    };
    Ok(json!({"ok": true, "result": result}))
}

fn open_recording(
    debug: bool,
    port: u16,
    timeout: Option<Duration>,
) -> Result<Option<recording::Recording>, Box<dyn std::error::Error>> {
    if !debug {
        return Ok(None);
    }

    let mut state = request_json("GET", "/state", None, port, timeout)?;
    let workspace = state["workspace"].as_str().ok_or("--debug requires a mesh editor port")?;
    let directory = Path::new(workspace).join("recordings");
    let session = workspace.to_owned();
    let state = state["result"].take();
    Ok(Some(recording::Recording::create(&directory, &session, state)?))
}

fn remove_debug_state(reply: &mut Value) -> Result<Value, Box<dyn std::error::Error>> {
    reply.as_object_mut().and_then(|reply| reply.remove("debug_state")).ok_or_else(|| {
        "Mesh editor did not return a debug snapshot. Check the workspace before retrying.".into()
    })
}

fn send(
    mut request: Value,
    port: u16,
    output: Option<&str>,
    timeout: Option<Duration>,
    replied: &mut bool,
    mut recording: Option<recording::Recording>,
) -> Result<(), Box<dyn std::error::Error>> {
    let valid_command = request["command"]
        .as_str()
        .is_some_and(|command| !command.is_empty());
    if !request.is_object() || !valid_command {
        return Err("input must be a JSON object with a nonempty command string".into());
    }

    let binary_output = output.as_ref().and_then(|path| {
        let extension = std::path::Path::new(path).extension()?;
        ["fbx", "glb", "stl"].into_iter().find(|format| extension.eq_ignore_ascii_case(format))
    });
    if let Some(format) = binary_output {
        if request["command"] != "export" {
            return Err(format!("{} output requires an export command", format.to_uppercase()).into());
        }
        request["format"] = Value::String(format.into());
    }
    let route = if recording.is_some() { "/command/debug" } else { "/command" };
    assign_request_id(&mut request)?;
    if let Some(recording) = &mut recording {
        recording.begin(&request)?;
    }
    let result = request_json("POST", route, Some(&request), port, timeout);
    let mut response = match result {
        Ok(response) => response,
        Err(error) => {
            if let Some(recording) = &mut recording {
                recording.finish(&json!({"ok": false, "error": error.to_string()}), Value::Null)?;
            }
            return Err(error);
        }
    };
    let state = if recording.is_some() { remove_debug_state(&mut response)? } else { Value::Null };
    let result = write_requested_output(&mut response, &request, output, binary_output);
    if let Some(recording) = &mut recording {
        let reply = match &result {
            Ok(()) => response.clone(),
            Err(error) => json!({"ok": false, "error": error.to_string(), "server_reply": response}),
        };
        recording.finish(&reply, state)?;
    }
    result?;
    if response["recording_error"].is_string() {
        println!("{}", serde_json::to_string(&response)?);
        *replied = true;
        return Err("workspace persistence failed; see recording_error on stdout".into());
    }
    if response["ok"] != true {
        println!("{}", serde_json::to_string(&response)?);
        *replied = true;
        return Err("command failed; see JSON response on stdout".into());
    }

    println!("{}", serde_json::to_string(&response)?);
    Ok(())
}

fn write_requested_output(
    response: &mut Value,
    request: &Value,
    output: Option<&str>,
    binary_output: Option<&str>,
) -> Result<(), Box<dyn std::error::Error>> {
    if response["ok"] != true || response["recording_error"].is_string() {
        return Ok(());
    }
    if let Some(path) = output {
        if let Some(error) = response["artifact_error"].as_str() {
            return Err(format!("artifact could not be saved: {error}").into());
        }
        let result = &response["result"];
        let binary_output=if request["command"]=="capture" && request["sheet"]["animated"]==true{Some("webp")}else{binary_output};
        let png_output = std::path::Path::new(path)
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("png"));
        let extension = if let Some(format) = binary_output {
            format
        } else if png_output && request["command"] == "review_run" {
            if result["artifacts"].get("contact_sheet").is_some() || result["views"].get("contact_sheet").is_some() { "contact_sheet" } else { "neutral" }
        } else if png_output {
            "png"
        } else if request["command"] == "export_verify" {
            "report"
        } else if request["command"] == "save" {
            "project"
        } else if matches!(request["command"].as_str(), Some("capture" | "capture_uv" | "inspect_section")) {
            "svg"
        } else {
            "obj"
        };
        if let Some(source) = result["artifacts"][extension]["path"].as_str() {
            let source_path = std::path::Path::new(source);
            let destination = std::path::Path::new(path);
            let same_file = std::fs::canonicalize(destination).is_ok_and(|p| p == source_path);
            if !same_file {
                std::fs::copy(source_path, destination)?;
            }
        } else if let Some(format) = binary_output {
            let encoded = result[format!("{format}_base64")].as_str().ok_or_else(|| format!("missing {} data", format.to_uppercase()))?;
            let bytes = atk_mesh::base64::decode(encoded)?;
            std::fs::write(path, bytes)?;
        } else if png_output {
            let encoded = result["png_base64"].as_str()
                .or_else(|| result["views"][extension]["png_base64"].as_str())
                .ok_or("PNG output requires a capture command")?;
            let bytes = atk_mesh::base64::decode(encoded)?;
            std::fs::write(path, bytes)?;
        } else {
            let output = result["svg"]
                .as_str()
                .or(result["markdown"].as_str())
                .or(result["obj"].as_str())
                .map(str::to_string)
                .unwrap_or(serde_json::to_string_pretty(result)?);
            std::fs::write(path, output)?;
        }
        response["written"] = serde_json::json!({"path":std::fs::canonicalize(path)?,"bytes":std::fs::metadata(path)?.len()});
    }
    Ok(())
}

fn assign_request_id(request: &mut Value) -> Result<(), Box<dyn std::error::Error>> {
    let timestamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    let id = Value::String(format!("{timestamp}-{}", std::process::id()));
    if let Some(commands) = request.as_array_mut() {
        for command in commands {
            command["cli_request_id"] = id.clone();
        }
    } else {
        request["cli_request_id"] = id;
    }
    Ok(())
}

fn request_json(
    method: &str,
    path: &str,
    request: Option<&Value>,
    port: u16,
    timeout: Option<Duration>,
) -> Result<Value, Box<dyn std::error::Error>> {
    let request_id = request.and_then(|request| {
        let command = request.as_array().and_then(|commands| commands.first()).unwrap_or(request);
        command["cli_request_id"].as_str()
    });
    let mesh_command = matches!(path, "/command" | "/command/debug");
    let mcp_request = if mesh_command {
        let mut envelope = mcp::tools_call(request.cloned().ok_or("Missing command request")?, "batch")?;
        envelope["params"]["_meta"]["atk-mesh/raw"] = json!(true);
        if path == "/command/debug" {
            envelope["params"]["_meta"] = json!({"atk-mesh/debug":true});
        }
        Some(envelope)
    } else {
        None
    };
    let route = if mesh_command { "/mcp" } else { path };
    let input = mcp_request.as_ref().or(request)
        .as_ref()
        .map(serde_json::to_string)
        .transpose()?
        .unwrap_or_default();
    let mut connection = TcpStream::connect(("127.0.0.1", port)).map_err(|error| format!("cannot connect to atk-mesh on 127.0.0.1:{port}: {error}; check the viewer or editor port"))?;
    connection.set_read_timeout(timeout)?;
    connection.set_write_timeout(Some(Duration::from_secs(120)))?;
    let response_error = |error: &dyn std::fmt::Display| match &request_id {
        Some(id) => format!("could not confirm the command outcome on port {port}: {error}. The server may still apply the request. Check the current workspace before retrying. If the editor was started with --debug, look for cli_request_id {id} in its session recordings"),
        None => format!("could not read the response on port {port}: {error}"),
    };
    write!(
        connection,
        "{method} {route} HTTP/1.0\r\nHost: 127.0.0.1\r\nAccept: application/json, text/event-stream\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        input.len(),
        input
    ).map_err(|error| response_error(&error))?;
    let mut response = String::new();
    connection.read_to_string(&mut response).map_err(|error| response_error(&error))?;
    let (_, body) = response
        .split_once("\r\n\r\n")
        .ok_or_else(|| response_error(&"invalid HTTP response"))?;
    let response: Value = serde_json::from_str(body).map_err(|error| response_error(&error))?;
    if !mesh_command {
        return Ok(response);
    }
    if let Some(reply) = response["result"].get("structuredContent") {
        return Ok(reply.clone());
    }
    if let Some(error) = response["error"]["message"].as_str() {
        return Ok(json!({"ok":false,"error":error}));
    }
    Err(response_error(&"invalid MCP response; update the Mesh editor and CLI together").into())
}
