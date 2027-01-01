#[path = "../web/explorer.rs"]
mod explorer;
mod build_identity;
#[allow(dead_code)]
mod mcp;

use atk_mesh::{command_catalog, session::Session, viewer_context};
use editor_lease::EditorLease;
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, Shutdown, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use viewer_updates::{ViewerUpdates, WorkspaceUpdates};
use workspace_host::WorkspaceHost;

mod viewer_updates;
mod workspace_host;
mod batch_jobs;
mod editor_lease;
mod transaction_jobs;

const MAX_VIEWER_STREAMS: usize = 16;
const DEFAULT_IDLE_TIMEOUT_SECONDS: u64 = 1800;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let arguments: Vec<_> = std::env::args().skip(1).collect();
    if arguments.len() == 1 && matches!(arguments[0].as_str(), "--help" | "-h") {
        println!(
            "atk-mesh [ROOT | --project ROOT | --workspace PATH] [--port PORT] [--lan] [--headless]\n\nRun a read-only project viewer or an API-only editor for one mesh workspace.\n\n  ROOT              Serve saved meshes under this directory\n  --project ROOT    Serve saved meshes in the project (default current directory)\n  --workspace PATH  Edit one mesh workspace through the JSON API\n  --port PORT       Listen port (overrides MESH_PORT; omitted or 0 picks an available port)\n  --lan             Allow LAN access to the read-only viewer (default localhost, incompatible with --workspace)\n  --headless        Accepted for compatibility\n  -h, --help        Show this help\n  -V, --version     Show version\n\nFor CLI calls, use the port printed on startup. Stop with Ctrl+C."
        );
        println!(
            "\nList meshes: atk-mesh-cli --port 7878 --list-workspaces\nStart an editor: atk-mesh --workspace PATH --port 7879\nCommand discovery: echo '{{\"command\":\"help\"}}' | atk-mesh-cli --port 7879\nWorkflow guidance: send {{\"command\":\"help\",\"topic\":\"workflow\"}}."
        );
        println!("Use atk-mesh-cli --debug to record a command timeline. The editor's --debug flag retains full server traces for query_record and timeout recovery.");
        println!("Editor lifecycle: --idle-timeout SECONDS defaults to 1800; --keep-open starts pinned.");
        return Ok(());
    }

    if arguments.len() == 1 && matches!(arguments[0].as_str(), "--version" | "-V") {
        build_identity::print_version()?;
        println!("Features: batch, empty-workspaces, masters-only-uv, preview-reuse, camera-only-reviews");
        return Ok(());
    }

    let mut workspace = None;
    let mut project = None;
    let mut port = None;
    let mut lan = false;
    let mut headless = false;
    let mut debug_session = false;
    let mut compress_recordings = false;
    let mut idle_timeout = None;
    let mut keep_open = false;
    let mut arguments = arguments.iter();
    while let Some(argument) = arguments.next() {
        let target = match argument.as_str() {
            "--workspace" => &mut workspace,
            "--project" => &mut project,
            "--port" => &mut port,
            "--idle-timeout" => &mut idle_timeout,
            "--keep-open" => {
                keep_open = true;
                continue;
            }
            "--lan" => {
                if lan {
                    return Err("--lan specified more than once".into());
                }
                lan = true;
                continue;
            }
            "--debug" => {
                debug_session = true;
                continue;
            }
            "--compress-recordings" => {
                compress_recordings = true;
                continue;
            }
            "--headless" => {
                if headless {
                    return Err("--headless specified more than once".into());
                }
                headless = true;
                continue;
            }
            _ if !argument.starts_with('-') => {
                if project.replace(argument.clone()).is_some() {
                    return Err("Specify the viewer root once, as a path or with --project".into());
                }
                continue;
            }
            _ => return Err(format!("unknown argument: {argument}; use --help").into()),
        };
        if argument == "--project" && target.is_some() {
            return Err("Specify the viewer root once, as a path or with --project".into());
        }
        let value = arguments
            .next()
            .ok_or_else(|| format!("{argument} requires a value"))?;
        let previous = target.replace(value.clone());
        if previous.is_some() {
            return Err(format!("{argument} specified more than once").into());
        }
    }
    if workspace.is_some() && project.is_some() {
        return Err("A viewer root and --workspace are mutually exclusive".into());
    }
    if lan && workspace.is_some() {
        return Err("--lan is only available for the read-only project viewer and cannot be combined with --workspace".into());
    }
    if debug_session && workspace.is_none() {
        return Err("--debug requires a workspace editor".into());
    }
    if compress_recordings && workspace.is_none() {
        return Err("--compress-recordings requires a workspace editor".into());
    }
    if workspace.is_none() && (idle_timeout.is_some() || keep_open) {
        return Err("--idle-timeout and --keep-open require a workspace editor".into());
    }
    let idle_seconds = match idle_timeout {
        Some(value) => value.parse::<u32>().ok().filter(|value| *value > 0).map(u64::from)
            .ok_or("--idle-timeout must be a positive integer number of seconds")?,
        None => DEFAULT_IDLE_TIMEOUT_SECONDS,
    };
    let port = port.unwrap_or_else(|| std::env::var("MESH_PORT").unwrap_or_else(|_| "0".into()));
    let port: u16 = port
        .parse()
        .map_err(|_| "port must be an integer from 0 to 65535")?;

    let bind_ip = if lan { Ipv4Addr::UNSPECIFIED } else { Ipv4Addr::LOCALHOST };
    let listener = TcpListener::bind((bind_ip, port))?;
    let jobs = workspace.as_deref().map(|path| batch_jobs::Jobs::new(Path::new(path)));
    let editor_path = workspace.as_ref().map(PathBuf::from);
    let host = if let Some(workspace) = workspace {
        WorkspaceHost::open_editor(PathBuf::from(workspace), debug_session || compress_recordings, true)?
    } else {
        let root = project.as_deref().unwrap_or(".");
        WorkspaceHost::open_viewer(Path::new(root))?
    };
    let port = listener.local_addr()?.port();
    let url = format!("http://127.0.0.1:{port}");
    if matches!(&host, WorkspaceHost::Viewer { .. }) {
        println!("Project viewer: {url}");
        if lan {
            println!("LAN viewer: http://<host-LAN-IP>:{port}");
        }
        println!("List meshes: atk-mesh-cli --port {port} --list-workspaces");
    } else {
        println!("Mesh editor API: {url}");
        println!("Send commands with atk-mesh-cli --port {port}");
    }
    let updates = Arc::new(ViewerUpdates::default());
    let host = Arc::new(Mutex::new(host));
    let mut lease = jobs.as_ref().map(|_| EditorLease::new(Duration::from_secs(idle_seconds), keep_open));
    listener.set_nonblocking(lease.is_some())?;
    if let (Some(lease), Some(path)) = (&mut lease, editor_path) {
        let path = path.canonicalize()?;
        let endpoint = path.join(".mesh-editor.port");
        if endpoint.try_exists()? {
            std::fs::remove_file(&endpoint)?;
        }
        let mut file = std::fs::File::create_new(endpoint)?;
        write!(file, "{port}")?;
        lease.workspace = Some(path);
    }
    loop {
        if let (Some(lease), Some(jobs)) = (&mut lease, &jobs)
            && lease.should_exit(jobs.activity())
        {
            if let Some(path) = &lease.workspace {
                let _ = std::fs::remove_file(path.join(".mesh-editor.port"));
            }
            return Ok(());
        }
        match listener.accept() {
            Ok((mut stream, _)) => {
                stream.set_nonblocking(false)?;
                if let Err(error) = handle(&mut stream, &host, jobs.as_ref(), lease.as_mut(), &updates, lan) {
                    eprintln!("Request failed: {error}");
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(error) => eprintln!("Connection failed: {error}"),
        }
    }
}

fn handle(
    stream: &mut TcpStream,
    shared_host: &Arc<Mutex<WorkspaceHost>>,
    jobs: Option<&batch_jobs::Jobs>,
    mut lease: Option<&mut EditorLease>,
    updates: &Arc<ViewerUpdates>,
    lan: bool,
) -> Result<(), Box<dyn std::error::Error>> {
    let lan_client = lan && !stream.peer_addr()?.ip().is_loopback();
    stream.set_read_timeout(Some(Duration::from_secs(3)))?;
    stream.set_write_timeout(Some(Duration::from_secs(3)))?;
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut line = String::new();
    reader.by_ref().take(8192).read_line(&mut line)?;
    let first_line = line.clone();
    let mut length = 0;
    let mut if_none_match = None;
    let mut has_origin = false;
    let mut origin = "";
    let mut host_header = "";
    let mut content_type = "";
    let mut invalid_capture_headers = false;
    let mut capture_headers = Vec::<(String, String)>::new();
    let mut header_bytes = line.len();
    loop {
        line.clear();
        reader.by_ref().take(8192).read_line(&mut line)?;
        header_bytes += line.len();
        if header_bytes > 16384 {
            return Err("headers too large".into());
        }
        if line == "\r\n" || line == "\n" {
            break;
        }
        if line.is_empty() {
            return Err("incomplete headers".into());
        }
        if let Some((name, value)) = line.split_once(':') {
            if matches!(name.to_ascii_lowercase().as_str(), "host" | "origin" | "content-type" | "content-length" | "transfer-encoding") {
                let name = name.to_ascii_lowercase();
                invalid_capture_headers |= name == "transfer-encoding" || capture_headers.iter().any(|(previous, _)| previous == &name);
                capture_headers.push((name, value.trim().to_owned()));
            }
            if name.eq_ignore_ascii_case("content-length") {
                length = value.trim().parse::<usize>()?;
            } else if name.eq_ignore_ascii_case("if-none-match") {
                if_none_match = Some(value.trim().to_owned());
            } else if name.eq_ignore_ascii_case("origin") {
                has_origin = true;
            }
        }
    }
    for (name, value) in &capture_headers {
        match name.as_str() {
            "host" => host_header = value,
            "origin" => origin = value,
            "content-type" => content_type = value,
            _ => {}
        }
    }
    let mut route: Vec<_> = first_line.split_whitespace().collect();
    let mut query = "";
    if let Some(target) = route.get_mut(1)
        && let Some((path, parameters)) = target.split_once('?')
    {
        *target = path;
        query = parameters;
    }
    if lan_client && matches!(route.as_slice(), [method, path, _] if *method != "GET" || *path == "/mcp") {
        write!(stream, "HTTP/1.0 404 Response\r\nContent-Type: text/plain\r\nCache-Control: no-store\r\nContent-Length: 9\r\nConnection: close\r\n\r\nNot found")?;
        stream.shutdown(Shutdown::Write)?;
        return Ok(());
    }

    if route.get(1) == Some(&"/api/review-feedback") && length > 2 * 1024 * 1024 {
        return Err("review too large".into());
    }
    if length > 64 * 1024 * 1024 || (route.get(1) == Some(&"/api/viewer-context") && length > 128 * 1024) {
        return Err("body too large".into());
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body)?;

    if let (Some(jobs), Some(lease)) = (jobs, lease.as_deref_mut())
        && let [method, path @ ("/batch-jobs" | "/editor-lease"), _] = route.as_slice()
    {
        let result = if has_origin || !query.is_empty() {
            Err("editor controls require a local client and accept no query parameters".into())
        } else if *path == "/editor-lease" && *method == "POST" {
            serde_json::from_slice(&body).map_err(|error| error.to_string())
                .and_then(|request| lease.command(&request, jobs.activity().0))
        } else if *path == "/editor-lease" {
            Err("use POST for editor lease commands".into())
        } else {
            jobs.route(method, &body, shared_host, updates, lease.closing())
        };
        let (status, _, output) = capture_response(result);
        write!(stream, "HTTP/1.0 {status} Response\r\nContent-Type: application/json\r\nCache-Control: no-store\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{output}", output.len())?;
        return Ok(());
    }

    if let (Some(jobs), Some(lease)) = (jobs, lease.as_deref_mut())
        && let ["POST", "/mcp", _] = route.as_slice()
        && !has_origin && query.is_empty()
        && let Ok(request) = serde_json::from_slice::<Value>(&body)
        && is_independent_mcp_request(&request)
    {
        let response = mcp::dispatch_request(&request, "atk-mesh", command_catalog::editor_tools(), true, &mut |name, arguments| {
            let command = mcp::native_command(name, arguments)?;
            let result = if name == "editor_lease" {
                lease.command(&command, jobs.activity().0)?
            } else {
                let command = if name == "transaction" {
                    transaction_jobs::submission(&command)?.ok_or("expected a background transaction")?
                } else {
                    command
                };
                jobs.route("POST", command.to_string().as_bytes(), shared_host, updates, lease.closing())?
            };
            Ok(json!({"ok":true,"result":result}))
        });
        let (status, output) = match response {
            Some(response) => (200, response.to_string()),
            None => (202, String::new()),
        };
        write!(stream, "HTTP/1.0 {status} Response\r\nContent-Type: application/json\r\nCache-Control: no-store\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{output}", output.len())?;
        return Ok(());
    }

    let closing = lease.as_ref().is_some_and(|lease| lease.closing());
    let (false, Ok(mut host_guard)) = (closing, shared_host.try_lock()) else {
        let output = r#"{"ok":false,"error":"editor is busy or closing"}"#;
        write!(stream, "HTTP/1.0 503 Service Unavailable\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{output}", output.len())?;
        return Ok(());
    };
    let host = &mut *host_guard;
    let revision_before = match &*host {
        WorkspaceHost::Editor { session, .. } => Some(session.revision()),
        _ => None,
    };

    if let ["GET", "/api/events", _] = route.as_slice() {
        match workspace_updates(host, query) {
            Ok(source) if Arc::strong_count(updates) <= MAX_VIEWER_STREAMS => {
                let stream = stream.try_clone()?;
                let updates = Arc::clone(updates);
                std::thread::Builder::new()
                    .name("mesh-viewer-events".into())
                    .spawn(move || {
                        let _ = updates.serve(stream, source);
                    })?;
                return Ok(());
            }
            Ok(_) => {
                write!(stream, "HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")?;
                return Ok(());
            }
            Err(error) => {
                write!(stream, "HTTP/1.1 400 Bad Request\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{error}", error.len())?;
                return Ok(());
            }
        }
    }

    let mut etag_header = String::new();
    let (status, content_type, output) = match route.as_slice() {
        [_, "/mcp", _] if has_origin => (403, "text/plain", "Browser origins are disabled for MCP".into()),
        ["POST", "/mcp", _] => {
            let (status, output) = mcp_route(host, query, &body, updates);
            (status, "application/json", output)
        }
        [_, "/mcp", _] => (405, "text/plain", String::new()),
        ["GET", "/api/viewer-snapshots", _] if stream.peer_addr()?.ip().is_loopback() => {
            let result = capture_root(host).and_then(|root| {
                if let Some(id) = query.strip_prefix("id=") {
                    viewer_context::get(root, Some(id), true, |session| viewer_context::model_revision(root, session))
                } else {
                    viewer_context::list(root, true)
                }
            });
            capture_response(result)
        }
        ["POST", endpoint @ ("/api/viewer-context" | "/api/review-feedback"), _] => {
            let same_origin = viewer_context::same_origin(stream.peer_addr()?, stream.local_addr()?.port(), host_header, origin);
            let result = if invalid_capture_headers || !same_origin || content_type != "application/json" {
                Err("Viewer context requests require a local viewer origin and a JSON body".into())
            } else {
                capture_root(host).and_then(|root| {
                    if *endpoint == "/api/review-feedback" {
                        let request = serde_json::from_slice(&body).map_err(|error| error.to_string())?;
                        return viewer_context::review_feedback::run(root, &request);
                    }
                    let request = serde_json::from_slice(&body).map_err(|error| error.to_string())?;
                    viewer_context::update(root, request, |session| viewer_context::model_revision(root, session))
                })
            };
            capture_response(result)
        }
        ["GET", "/project-style", _] => {
            let (pick, query) = match query.strip_prefix("pick=") {
                Some(value) => {
                    let (id, rest) = value.split_once('&').unwrap_or((value, ""));
                    (Some(id), rest)
                }
                None => (None, query),
            };
            let resolve = |directory: &std::path::Path| match pick {
                Some(id) => atk_render::mesh_preview(directory, &decode_query(id, "shader selection")?),
                None => atk_render::mesh_style(directory),
            };
            let result = match &*host {
                WorkspaceHost::Editor { session, .. } => session.workspace()
                    .ok_or_else(|| "missing workspace".to_string())
                    .and_then(resolve),
                WorkspaceHost::Viewer { root, .. } => parse_workspace_query(query)
                    .and_then(|workspace| workspace_host::resolve(root,workspace.as_deref()))
                    .and_then(|directory| {
                        if directory.ancestors().nth(3).is_some_and(|p| p.starts_with(root.as_path())) {
                            resolve(&directory)
                        } else {
                            Ok(Value::Null)
                        }
                    }),
            };
            capture_response(result)
        }
        ["GET", "/workspaces", _] => (200, "application/json", host.list().to_string()),
        ["GET", "/workspace-thumbnail", _] if matches!(&host, WorkspaceHost::Viewer { .. }) => {
            let result = parse_workspace_query(query)
                .and_then(|workspace| host.thumbnail(workspace.as_deref(), if_none_match.as_deref()));
            match result {
                Ok((tag, image)) => {
                    if let Some(tag) = tag {
                        etag_header = format!("ETag: {tag}\r\n");
                    }
                    if let Some(image) = image {
                        write!(stream, "HTTP/1.0 200 OK\r\nContent-Type: image/png\r\nCache-Control: no-cache\r\n{etag_header}Content-Length: {}\r\nConnection: close\r\n\r\n", image.len())?;
                        stream.write_all(&image)?;
                    } else {
                        write!(stream, "HTTP/1.0 304 Not Modified\r\nCache-Control: no-cache\r\n{etag_header}Connection: close\r\n\r\n")?;
                    }
                    return Ok(());
                }
                Err(error) => (400, "application/json", json!({"ok":false,"error":error}).to_string()),
            }
        }
        ["GET", "/state/meta", _] => {
            let response = parse_workspace_query(query)
                .and_then(|workspace| host.state_metadata(workspace.as_deref()));
            match response {
                Ok(value) => (200, "application/json", value.to_string()),
                Err(error) => (
                    400,
                    "application/json",
                    json!({"ok":false,"error":error}).to_string(),
                ),
            }
        }
        ["GET", path, _] if path.starts_with("/textures/") => {
            let image = parse_workspace_query(query)
                .and_then(|workspace| host.texture_file(workspace.as_deref(), &path[1..]));
            match image {
                Ok(mut file) => {
                    let length = file.metadata()?.len();
                    write!(stream, "HTTP/1.0 200 OK\r\nContent-Type: image/png\r\nX-Content-Type-Options: nosniff\r\nCache-Control: private, max-age=31536000, immutable\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n")?;
                    std::io::copy(&mut file, stream)?;
                    return Ok(());
                }
                Err(_) => (404, "text/plain", "Texture unavailable".into()),
            }
        }
        ["GET", path @ ("/project.json" | "/viewer-project.json"), _] => {
            let file = parse_workspace_query(query).and_then(|workspace| host.project_file(workspace.as_deref()));
            match file {
                Ok((mut file, length, directory, tag)) => {
                    if let Some(tag) = tag {
                        etag_header = format!("ETag: {tag}\r\n");
                        if if_none_match.as_ref() == Some(&tag) {
                            write!(stream, "HTTP/1.0 304 Not Modified\r\n{etag_header}Connection: close\r\n\r\n")?;
                            return Ok(());
                        }
                    }
                    if *path == "/viewer-project.json" {
                        write!(stream, "HTTP/1.0 200 OK\r\nContent-Type: application/json\r\nCache-Control: no-cache\r\n{etag_header}Content-Length: {length}\r\nConnection: close\r\n\r\n")?;
                        std::io::copy(&mut file, stream)?;
                        return Ok(());
                    }
                    let mut source = String::new();
                    file.read_to_string(&mut source)?;
                    let project = atk_mesh::session::Session::workspace_value(&directory, &source)?;
                    let bytes = serde_json::to_vec(&project)?;
                    let length = bytes.len();
                    write!(stream, "HTTP/1.0 200 OK\r\nContent-Type: application/json\r\nCache-Control: no-cache\r\n{etag_header}Content-Length: {length}\r\nConnection: close\r\n\r\n")?;
                    stream.write_all(&bytes)?;
                    return Ok(());
                }
                Err(error) => (400, "application/json", json!({"ok":false,"error":error}).to_string()),
            }
        }
        ["GET", "/state", _] => {
            let response = parse_workspace_query(query)
                .and_then(|workspace| host.state(workspace.as_deref(), if_none_match.as_deref()));
            match response {
                Ok((etag, state)) => {
                    if let Some(tag) = etag {
                        etag_header = format!("ETag: {tag}\r\n");
                    }
                    match state {
                        Some(value) => (200, "application/json", value.to_string()),
                        None => (304, "application/json", String::new()),
                    }
                }
                Err(error) => (
                    400,
                    "application/json",
                    json!({"ok":false,"error":error}).to_string(),
                ),
            }
        }
        [method, path, _] if is_workspace_route(method, path) => {
            let response = workspace_route(host, path, query, &body, updates, has_origin);
            match response {
                Ok((status, value)) => (status, "application/json", value.to_string()),
                Err(error) => (
                    400,
                    "application/json",
                    json!({"ok":false,"error":error}).to_string(),
                ),
            }
        }
        ["GET", "/explorer.js", _] if matches!(&host, WorkspaceHost::Viewer { .. }) =>
            (200, "text/javascript", include_str!("../web/explorer.js").to_owned()),
        ["GET", "/api/techniques", _] if matches!(&host, WorkspaceHost::Viewer { .. }) => {
            let result = query.strip_prefix("intent=").ok_or_else(|| "expected intent".to_owned())
                .and_then(|value| decode_query(value, "intent"))
                .and_then(|intent| atk_mesh::discover_techniques(&json!({"intent":intent})));
            match result {
                Ok(result) => (200, "application/json", json!({"ok":true,"result":result}).to_string()),
                Err(error) => (400, "application/json", json!({"ok":false,"error":error}).to_string()),
            }
        }
        ["GET", "/api/explorer", _] if matches!(&host, WorkspaceHost::Viewer { .. }) =>
            (200, "application/json", explorer::snapshot(capture_root(host).unwrap(), "mesh")),
        ["GET", path, _] if matches!(&host, WorkspaceHost::Viewer { .. }) => viewer_asset(path),
        _ => (404, "text/plain", "Not found".into()),
    };
    if let (Some(lease), Some(revision), WorkspaceHost::Editor { session, .. }) = (lease, revision_before, &*host)
        && session.revision() != revision
    {
        lease.renew();
    }
    write!(
        stream,
        "HTTP/1.0 {status} Response\r\nContent-Type: {content_type}\r\nCache-Control: no-store\r\n{etag_header}Content-Length: {}\r\nConnection: close\r\n\r\n{output}",
        output.len()
    )?;
    Ok(())
}

fn is_independent_mcp_request(request: &Value) -> bool {
    if request["method"] != "tools/call" {
        return true;
    }
    let params = &request["params"];
    let name = params["name"].as_str().unwrap_or_default();
    let arguments = &params["arguments"];
    let background_transaction = name == "transaction" && (arguments["wait"] != true || arguments.get("job_id").is_some());
    background_transaction || command_catalog::editor_control_path(name).is_some()
}

#[test]
fn viewer_adapts_the_shared_paint_inputs_and_pbr_dispatch() {
    let (status, _, module) = viewer_asset("/renderer.js");
    assert_eq!(status, 200);
    assert!(module.contains("vec3 surfacePaint;"));
    assert!(!module.contains("in vec3 surfacePaint;"));
    assert!(module.contains("vec3 base = meshBase(texel.rgb);"));
    assert!(module.contains("if (surfaceUv.z < 0.5 && !paintOnly)"));
}

fn viewer_asset(path: &str) -> (u16, &'static str, String) {
    let (content_type, content) = match path {
        "/" => ("text/html", include_str!("../web/index.html")),
        "/app.js" => ("text/javascript", include_str!("../web/app.js")),
        "/studio.js" => ("text/javascript", include_str!("../web/studio.js")),
        "/screen-pipeline.js" => ("text/javascript", include_str!("../web/screen-pipeline.js")),
        "/renderer.js" => {
            // Adapt the shared display-paint presets at the Mesh shader boundary.
            let surfaces = atk_render::viewer_surfaces()
                .replace("in vec3 surfacePaint;", "vec3 surfacePaint;")
                .replace("linearRgb(texel.rgb) * linearRgb(surfacePaint)", "meshBase(texel.rgb)")
                .replace("if (surfaceUv.z < 0.5)", "if (surfaceUv.z < 0.5 && !paintOnly)");
            let module = include_str!("../web/renderer.js")
                .replace("/* atk-surfaces */", &surfaces)
                .replace("/* atk-dispatch */", &atk_render::viewer_dispatch())
                .replace("/* atk-presets */[]", &json!(atk_render::PRESETS).to_string());
            return (200, "text/javascript", module);
        }
        "/geometry.js" => ("text/javascript", include_str!("../web/geometry.js")),
        "/animation.js" => ("text/javascript", include_str!("../web/animation.js")),
        "/viewer-captures.js" => ("text/javascript", include_str!("../web/viewer-captures.js")),
        "/inspection.js" => ("text/javascript", include_str!("../web/inspection.js")),
        "/review-feedback.js" => ("text/javascript", include_str!("../web/review-feedback.js")),
        "/review-feedback.css" => ("text/css", include_str!("../web/review-feedback.css")),
        "/viewer-captures.css" => ("text/css", include_str!("../web/viewer-captures.css")),
        "/objects.js" => ("text/javascript", include_str!("../web/objects.js")),
        "/viewer.css" => ("text/css", include_str!("../web/viewer.css")),
        "/project-browser.js" => ("text/javascript", include_str!("../web/project-browser.js")),
        "/project-browser.css" => ("text/css", include_str!("../web/project-browser.css")),
        _ => return (404, "text/plain", "Not found".into()),
    };
    (200, content_type, content.into())
}

fn workspace_updates(host: &WorkspaceHost, query: &str) -> Result<WorkspaceUpdates, String> {
    let workspace = parse_workspace_query(query)?;
    match (host, workspace) {
        (WorkspaceHost::Editor { .. }, None) => Ok(WorkspaceUpdates::Editor),
        (WorkspaceHost::Viewer { root, .. }, Some(workspace)) => Ok(WorkspaceUpdates::Saved {
            root: root.clone(),
            workspace,
        }),
        (WorkspaceHost::Editor { .. }, Some(_)) => Err("the editor port already identifies the mesh; omit the workspace query".into()),
        (WorkspaceHost::Viewer { .. }, None) => Err("select a mesh workspace".into()),
    }
}

fn is_workspace_route(method: &str, path: &str) -> bool {
    match method {
        "GET" => path == "/sessions" || path.starts_with("/sessions/"),
        "POST" => matches!(path, "/command" | "/command/debug"),
        _ => false,
    }
}

fn mcp_route(host: &mut WorkspaceHost, query: &str, body: &[u8], updates: &ViewerUpdates) -> (u16, String) {
    let request: Value = match serde_json::from_slice(body) {
        Ok(request) => request,
        Err(_) => return (400, json!({"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":"Parse error"}}).to_string()),
    };
    let tools = command_catalog::editor_tools();
    let response = mcp::dispatch_request(&request, "atk-mesh", tools, true, &mut |name, arguments| {
        if name == "list_workspaces" {
            return Ok(host.list());
        }
        if name == "version" {
            return Ok(json!({"ok":true,"version":env!("CARGO_PKG_VERSION")}));
        }
        if let WorkspaceHost::Viewer { root, .. } = host {
            let command = mcp::native_command(name, arguments)?;
            if let Some(result) = viewer_context::run(root, &command, |session| viewer_context::model_revision(root, session)) {
                return result.map(|result| json!({"ok":true,"result":result}));
            }
        }
        let workspace = parse_workspace_query(query)?;
        let session = host.editor(workspace.as_deref())?;
        let previous_revision = session.revision();
        let snapshots = request["params"]["_meta"]["atk-mesh/debug"] == true;
        let reply = if name == "batch" {
            execute_batch(session, mcp::batch_commands(arguments)?.to_vec(), snapshots, arguments)
        } else {
            let mut command = mcp::native_command(name, arguments)?;
            if name == "transaction" {
                command.as_object_mut().unwrap().remove("wait");
            }
            execute_command(session, command, snapshots)
        };
        if session.revision() != previous_revision {
            updates.publish();
        }
        Ok(reply)
    });
    match response {
        Some(response) => (200, response.to_string()),
        None => (202, String::new()),
    }
}

fn workspace_route(
    host: &mut WorkspaceHost,
    path: &str,
    query: &str,
    body: &[u8],
    updates: &ViewerUpdates,
    has_origin: bool,
) -> Result<(u16, Value), String> {
    let workspace = parse_workspace_query(query)?;
    let workspace = workspace.as_deref();
    if matches!(path, "/command" | "/command/debug") {
        let request = serde_json::from_slice::<Value>(body).map_err(|error| error.to_string())?;
        if has_origin && request["command"] == "review_feedback" {
            return Err("Use the local review panel for browser feedback".into());
        }
        if let WorkspaceHost::Viewer { root, .. } = host {
            if let Some(result) = viewer_context::run(root, &request, |session| viewer_context::model_revision(root, session)) {
                return Ok((200, json!({"ok":true,"result":result?})));
            }
        }
        let session = host.editor(workspace)?;
        let snapshots = path == "/command/debug";
        let previous_revision = session.revision();
        let output = match request {
            Value::Array(commands) => execute_batch(session, commands, snapshots, &Value::Null),
            value => execute_command(session, value, snapshots),
        };
        if session.revision() != previous_revision {
            updates.publish();
        }

        let status = if output["ok"] == true { 200 } else { 400 };
        return Ok((status, output));
    }

    match host.recordings(workspace, path) {
        Ok(value) => Ok((200, value)),
        Err(error) => Ok((404, json!({"error":error}))),
    }
}

fn parse_workspace_query(query: &str) -> Result<Option<String>, String> {
    if query.is_empty() {
        return Ok(None);
    }

    let value = query
        .strip_prefix("workspace=")
        .ok_or("expected a workspace query parameter")?;
    decode_query(value, "workspace path").map(Some)
}

fn decode_query(value: &str, field: &str) -> Result<String, String> {
    let mut bytes = value.bytes();
    let mut decoded = Vec::with_capacity(value.len());
    while let Some(byte) = bytes.next() {
        let byte = match byte {
            b'%' => {
                let high = bytes.next().and_then(|byte| char::from(byte).to_digit(16));
                let low = bytes.next().and_then(|byte| char::from(byte).to_digit(16));
                let (Some(high), Some(low)) = (high, low) else {
                    return Err("invalid percent escape in workspace path".into());
                };
                (high * 16 + low) as u8
            }
            b'+' => b' ',
            b'&' => return Err("expected one workspace query parameter".into()),
            byte => byte,
        };
        if byte.is_ascii_control() {
            return Err(format!("{field} must not contain control characters"));
        }
        decoded.push(byte);
    }
    String::from_utf8(decoded)
        .map_err(|_| format!("{field} must be UTF-8"))
}

fn execute_command(session: &mut Session, command: Value, snapshot: bool) -> Value {
    let mut reply = session.execute(command);
    if snapshot {
        reply["debug_state"] = session.state();
    }
    reply
}

fn compact_replies(output: &mut Value) {
    let Some(replies) = output["replies"].as_array_mut() else { return };
    if replies.len() < 2 {
        return;
    }

    let mut common = json!({});
    for key in ["counts", "geometry", "selection", "topology", "validation"] {
        let Some(first) = replies[0]["result"].get(key) else { continue };
        if replies.iter().all(|reply| reply["result"].get(key) == Some(first)) {
            common[key] = first.clone();
            for reply in &mut *replies {
                reply["result"].as_object_mut().unwrap().remove(key);
            }
        }
    }
    output["common_result"] = common;
}

fn execute_batch(session: &mut Session, commands: Vec<Value>, snapshots: bool, options: &Value) -> Value {
    if let Err(error) = validate_batch(&commands) {
        return error;
    }

    for key in ["compact", "save_once", "summary"] {
        if options.get(key).is_some_and(|value| !value.is_boolean()) {
            return json!({"ok":false,"error":format!("{key} must be boolean"),"replies":[]});
        }
    }
    let defer = options["save_once"] == true && !snapshots;
    let revision = session.revision();
    let summary = options["summary"] == true;
    // Preserve individual binding results unless the caller explicitly requested a summary.
    let count = commands.len().saturating_sub(2);
    let preview_bindings = options["preview_bindings"] == true;
    let feedback = options["preview_summary"] == true && !summary && !snapshots && count > 0;
    let preview_tail = feedback && commands[count] == json!({"command":"query_mesh","kind":"objects"}) && commands[count + 1]["command"] == "capture";
    let preview_summary = preview_tail && commands[..count].iter().all(|step| {
        if preview_bindings {
            return step["command"] != "query_mesh" && Session::supports_summary(step);
        }
        count > 1 && Session::supports_preview_summary(step) && step.get("as").is_none()
    });
    if preview_summary && defer && let Some(mut output) = session.run_summary_edits(&commands[..count]) {
        output["result"] = session.batch_summary();
        if output["ok"] == true {
            let mut bindings = atk_mesh::composition::Bindings::default();
            let capture = session.batch_step(commands[count + 1].clone(), &mut bindings, defer);
            if capture["ok"] == true && !capture["recording_error"].is_string() {
                output["preview"] = capture["result"].clone();
            } else {
                output["ok"] = json!(false);
                output["failed_command"] = json!(count + 2);
                output["replies"] = json!([capture]);
            }
        }
        return finish_batch(session, output, revision, defer, options);
    }
    if summary {
        for (index, step) in commands.iter().enumerate() {
            if !Session::supports_summary(step) {
                let name = step["command"].as_str().unwrap_or("unknown command");
                let reason = if step.get("response").is_some() {
                    "has a response override"
                } else {
                    "does not support summary"
                };
                let error = format!("Step {} ({name}) {reason}. Remove summary to run the batch with individual replies.", index + 1);
                return json!({"ok":false,"error":error,"failed_command":index+1,"completed":0});
            }
        }
        if defer && let Some(output) = session.run_summary_edits(&commands) {
            return finish_batch(session, output, revision, defer, options);
        }
    }
    if defer && !summary && let Some(output) = session.run_position_edits(&commands) {
        return finish_batch(session, output, revision, defer, options);
    }
    let mut replies = Vec::with_capacity(commands.len());
    let mut bindings = atk_mesh::composition::Bindings::default();
    let mut queries = Vec::new();
    for command in commands {
        let keep_query = summary && command["command"] == "query_mesh";
        let mut reply = session.batch_step(command, &mut bindings, defer);
        if keep_query && reply["ok"] == true {
            queries.push(replies.len());
        }
        if snapshots {
            reply["debug_state"] = session.state();
        }
        let failed = reply["ok"] != true || reply["recording_error"].is_string();
        replies.push(reply);
        if failed {
            break;
        }
    }
    let last = replies.last().unwrap();
    let success = last["ok"] == true && !last["recording_error"].is_string();
    let mut output = json!({"ok":success});
    if !success {
        output["failed_command"] = json!(replies.len());
    }
    if success && !queries.is_empty() {
        output["queries"] = Value::Array(queries.into_iter().map(|index| json!({"step":index + 1,"result":replies[index]["result"].take()})).collect());
    }
    if preview_summary && success {
        output["completed"] = json!(count);
        output["result"] = session.batch_summary();
        output["preview"] = replies[count + 1]["result"].take();
    } else {
        output["replies"] = Value::Array(replies);
    }
    finish_batch(session, output, revision, defer, options)
}

fn finish_batch(session: &Session, mut output: Value, revision: u64, defer: bool, options: &Value) -> Value {
    if defer && revision != session.revision() && let Err(error) = session.flush_batch() {
        output["ok"] = json!(false);
        output["error"] = json!(error.to_string());
        output["persistence"] = json!({"project_saved":false,"revision":session.revision(),"revision_changed_in_memory":true});
    }
    if options["preview_spatial"] == true && revision != session.revision() && output["ok"] == true {
        output["spatial"] = session.preview_spatial();
    }
    if options["summary"] == true {
        output["result"] = session.batch_summary();
        if output["ok"] == true && let Some(replies) = output["replies"].as_array() {
            let completed = replies.len();
            output["completed"] = json!(completed);
            output.as_object_mut().unwrap().remove("replies");
        }
    } else if options["compact"] == true {
        compact_replies(&mut output);
    }
    output
}

fn validate_batch(commands: &[Value]) -> Result<(), Value> {
    if commands.is_empty() || commands.len() > 1024 {
        return Err(json!({"ok":false,"error":"batch input must be a JSON array of 1..1024 commands","replies":[]}));
    }

    for (index, command) in commands.iter().enumerate() {
        if !command["command"]
            .as_str()
            .is_some_and(|name| !name.is_empty())
        {
            return Err(json!({
                "ok":false,
                "error":"input must contain JSON objects with nonempty command strings",
                "failed_command":index + 1,
                "replies":[]
            }));
        }
    }

    Ok(())
}

fn capture_root(host: &WorkspaceHost) -> Result<&Path, String> {
    match host {
        WorkspaceHost::Viewer { root, .. } => Ok(root),
        _ => Err("Viewer captures require the project viewer".into()),
    }
}

fn capture_response(result: Result<Value, String>) -> (u16, &'static str, String) {
    let (status, body) = match result {
        Ok(result) => (200, json!({"ok":true,"result":result})),
        Err(error) => (400, json!({"ok":false,"error":error})),
    };
    (status, "application/json", body.to_string())
}
