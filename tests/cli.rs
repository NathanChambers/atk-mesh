mod common;

use serde_json::Value;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};

struct Server {
    child: Child,
    workspace: PathBuf,
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.workspace);
    }
}

fn invoke(port: u16, arguments: &[&str], input: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_atk-mesh-cli"))
        .env("MESH_PORT", "invalid")
        .args(["--port", &port.to_string()])
        .args(arguments)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(input.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

fn reply(output: &Output) -> Value {
    serde_json::from_slice(&output.stdout).unwrap_or_else(|error| {
        panic!(
            "invalid reply: {error}; stderr: {}",
            String::from_utf8_lossy(&output.stderr)
        )
    })
}

fn start_server(project_mode: bool) -> (Server, u16) {
    start_server_at(project_mode, None, true)
}

fn start_server_at(project_mode: bool, workspace: Option<PathBuf>, seed_cube: bool) -> (Server, u16) {
    start_server_with_options(project_mode, workspace, seed_cube, &[])
}

fn start_server_with_options(
    project_mode: bool,
    workspace: Option<PathBuf>,
    seed_cube: bool,
    options: &[&str],
) -> (Server, u16) {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);

    let workspace = workspace.unwrap_or_else(|| {
        std::env::temp_dir().join(format!("mesh-cli-test-{}-{port}", std::process::id()))
    });
    let mut command = Command::new(env!("CARGO_BIN_EXE_atk-mesh"));
    command
        .args(options)
        .env("MESH_PORT", "invalid")
        .args(["--port", &port.to_string()]);
    if project_mode {
        std::fs::create_dir(&workspace).unwrap();
        command.arg("--headless").arg(&workspace);
    } else {
        if seed_cube {
            common::write_cube_project(&workspace);
        }
        command.arg("--workspace").arg(&workspace);
    }
    let child = command
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut server = Server { child, workspace };
    let started = Instant::now();
    loop {
        assert!(
            server.child.try_wait().unwrap().is_none(),
            "server exited during startup"
        );
        if TcpStream::connect(("127.0.0.1", port)).is_ok() {
            break;
        }
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "server startup timed out"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    (server, port)
}

#[test]
fn compact_pick_resolves_named_faces_only_at_the_reviewed_revision() {
    use serde_json::json;
    let (_server, port) = start_server(false);
    let call = |name: &str, arguments: Value| {
        let request = json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":name,"arguments":arguments}});
        let out = invoke(port, &["--mcp", "--compact"], &request.to_string());
        let response: Value = serde_json::from_slice(&out.stdout).unwrap();
        response["result"].clone()
    };
    let setup = call("mesh_edit", json!({"commands":[
        {"command":"object_create_box","name":"Pad","min":[-2,-2,-0.6],"max":[2,2,0.6]},
        {"command":"refine","action":"subdivide","source":1,"levels":3,"name":"Shell"},
        {"command":"object_delete","object":1}
    ],"view":{"width":320,"height":240,"yaw":0,"pitch":0,"zoom":50}}));
    let view = &setup["structuredContent"]["replies"][4]["result"]["view_id"];
    let args = json!({"view_id":view,"rect":[110,90,210,150],"name":"slot"});
    let picked = call("pick", args.clone());
    assert_eq!(picked["content"][1]["type"], "image");
    let result = &picked["structuredContent"]["result"];
    assert!(result["face_count"].as_u64().unwrap() > 8);
    let mut full = args.clone();
    full["response"] = json!("full");
    let original = call("pick", full);
    assert_eq!(picked["content"][1], original["content"][1]);
    assert_eq!(result["apply"]["command"], "selection_define");
    assert!(result["apply"]["faces"]["pick"].is_string());
    let wrong = json!({"commands":[{"command":"select","vertices":result["apply"]["faces"]}]});
    assert!(call("batch", wrong).to_string().contains("original selection field"));

    let mut latest = Value::Null;
    for _ in 0..7 {
        latest = call("pick", args.clone());
    }
    let expired = call("batch", json!({"commands":[result["apply"]]}));
    assert!(expired.to_string().contains("expired or unknown pick reference"));

    let commands = json!({"commands":[latest["structuredContent"]["result"]["apply"]]});
    let applied = call("batch", commands.clone());
    assert_eq!(applied["isError"], false, "{applied}");
    let stale = call("batch", commands);
    assert_eq!(stale["isError"], true);
    assert!(stale.to_string().contains("expired or unknown pick reference"));
}

#[test]
fn compact_mcp_returns_inline_feedback_and_preserves_cli_captures() {
    use serde_json::json;
    let (_server,port)=start_server(false);
    let call=|id,name:&str,args:Value| json!({"jsonrpc":"2.0","id":id,"method":"tools/call","params":{"name":name,"arguments":args}});
    let requests=[
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}),
        json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
        json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}),
        call(3,"mesh_schema",json!({"name":"surface_add"})),
        call(4,"mesh_edit",json!({"commands":[{"command":"object_create_box","name":"TestBlock","min":[3,0,0],"max":[4,1,1]}],"view":{"width":128,"height":128,"mode":"topology"}})),
        call(5,"query_mesh",json!({"kind":"objects"})),
        call(6,"mesh_edit",json!({"commands":[{"command":"object_create_box","name":"SecondBlock","min":[5,0,0],"max":[6,1,1]}],"view":{"mode":"invalid_mode"}})),
        call(7,"capture",json!({"width":128,"height":128})),
        call(8,"batch",json!({"commands":[{"command":"capture","width":128,"height":128},{"command":"capture","width":128,"height":128}]})),
        call(9,"capture",json!({"width":128,"height":128,"response":"full"})),
        call(10,"mesh_edit",json!({"commands":[{"command":"query_mesh","kind":"objects"}],"view":{"width":128,"height":128,"response":"full"}})),
        call(11,"mesh_edit",json!({"save_once":true,"commands":[{"command":"object_create_box","name":"ThirdBlock","min":[7,0,0],"max":[8,1,1]},{"command":"object_rotate","object":9999,"value":[0,45,0]}]})),
        call(12,"mesh_schema",json!({"names":["sweep","revolve"]})),
        call(13,"mesh_schema",json!({"names":["unknown"]})),
        call(14,"inspect_defects",json!({})),
        call(15,"inspect_defects",json!({"offset":0})),
        call(16,"mesh_edit",json!({"commands":[
            {"command":"revolve","as":"ring","name":"TestRing","profile":[[1,0],[2,0],[2,1],[1,1]],"closed_profile":true,"segments":48},
            {"command":"object_rotate","object":5,"value":[0,45,0]}
        ],"view":{"width":128,"height":128}})),
        call(17,"mesh_schema",json!({"command":"deform","action":"region"})),
        call(18,"mesh_schema",json!({"names":["unknown","select_box"]})),
        call(19,"mesh_schema",json!({"search":"extrude polygon"})),
        call(20,"query_mesh",json!({"kind":"objects","ids":[2],"fields":["bounds","face_count"]})),
        call(21,"query_mesh",json!({"kind":"objects","response":"full","ids":[1]})),
        call(22,"query_mesh",json!({"kind":"objects","fields":["bad"]})),
        call(23,"inspect_defects",json!({"offset":0,"limit":1})),
        call(24,"inspect_defects",json!({"offset":0,"limit":1,"response":"full"})),
        call(25,"batch",json!({"commands":[{"command":"capture_views","form":true,"views":[{"name":"Body","view":{}}]}]})),
        call(26,"batch",json!({"commands":[{"command":"capture_views","surface_quality":true,"views":[{"name":"Body","view":{}}]}]})),
    ];
    let input=requests.iter().map(Value::to_string).collect::<Vec<_>>().join("\n");
    let out=invoke(port,&["--mcp","--compact"],&input);
    assert!(out.status.success(),"{:?}",out);
    let replies:Vec<Value>=std::str::from_utf8(&out.stdout).unwrap().lines().map(|line|serde_json::from_str(line).unwrap()).collect();
    assert_eq!(replies.len(),26);
    let result=|i:usize|&replies[i-1]["result"];
    assert_eq!(result(1)["protocolVersion"],"2025-06-18");
    assert!(result(2)["tools"].as_array().unwrap().iter().any(|t|t["name"]=="mesh_edit"));
    assert_eq!(result(3)["structuredContent"]["result"]["name"],"surface_add");
    assert_eq!(result(25)["content"].as_array().unwrap().len(), 2);
    assert_eq!(result(26)["content"].as_array().unwrap().len(), 2);
    for id in [4,7,8,25,26] {
        let r=result(id);
        assert_eq!(r["isError"],false,"{r}");
        assert_eq!(r["content"][1]["mimeType"],"image/png","{r}");
        assert!(r["content"][1]["data"].as_str().unwrap().starts_with("iVBORw0KGgo"));
        assert!(!r["content"][0]["text"].as_str().unwrap().contains("png_base64"));
    }
    assert_eq!(result(4)["structuredContent"]["replies"][2]["result"]["image_content_index"],1);
    assert!(result(5)["structuredContent"].to_string().contains("TestBlock"));
    assert_eq!(result(6)["isError"],true);
    assert_eq!(result(6)["structuredContent"]["edits_applied"],true);
    assert_eq!(result(8)["structuredContent"]["replies"][1]["result"]["image_content_index"],2);
    for id in [4,7,8,25] {
        assert!(!result(id)["content"][0]["text"].as_str().unwrap().contains("data:image/png;base64,"));
    }
    let capture=&result(7)["structuredContent"]["result"];
    assert!(capture["camera"].is_object());
    assert!(capture["objects"]["1"]["vertex_count"].is_number());
    assert!(capture["objects"]["1"].get("vertices").is_none());
    assert_eq!(result(7)["content"][1],result(9)["content"][1]);
    assert!(result(9)["structuredContent"]["result"]["svg"].is_string());
    assert!(result(10)["structuredContent"]["replies"][2]["result"]["svg"].is_string());
    assert_eq!(result(11)["structuredContent"]["failed_command"],2);
    assert_eq!(result(11)["structuredContent"]["failed_stage"],"commands");
    let saved=atk_mesh::mesh_tree::storage::source(&_server.workspace).unwrap();
    assert!(saved.contains("ThirdBlock"));
    assert!(result(12)["structuredContent"]["result"]["sweep"]["parameters"].as_array().unwrap().contains(&json!("path")));
    assert_eq!(result(13)["isError"],true);
    assert!(result(17)["structuredContent"]["result"]["inputSchema"]["properties"]["footprint"].is_object());
    let partial = &result(18)["structuredContent"]["result"];
    assert!(partial["unknown"]["error"].is_string());
    assert!(partial["select_box"]["parameters"].as_array().unwrap().contains(&json!("footprint")));
    let overview=&result(14)["structuredContent"]["result"];
    let details=&result(15)["structuredContent"]["result"];
    assert!(overview["overview"].is_string());
    assert_eq!(overview["scope"]["face_count"],details["scope"]["face_count"]);
    assert!(details["scope"].get("faces").is_none());
    let signatures = &result(19)["structuredContent"]["result"];
    assert!(signatures["extrude_polygon"]["usage"].as_str().unwrap().contains("depth/2"));
    assert!(signatures.as_object().unwrap().len() <= 6);
    let inventory = &result(5)["structuredContent"]["result"]["items"][0];
    assert_eq!(inventory.as_object().unwrap().len(), 3);
    let row = &result(20)["structuredContent"]["result"]["items"][0];
    assert_eq!(row["id"], 2);
    assert_eq!(row["face_count"], 6);
    assert_eq!(row["bounds"]["min"][0].as_f64(), Some(3.0));
    assert!(row.get("name").is_none());
    assert!(result(21)["structuredContent"]["result"]["items"][0]["instances"].is_array());
    assert_eq!(result(22)["isError"], true);
    let page = &result(23)["structuredContent"]["result"];
    let full = &result(24)["structuredContent"]["result"];
    assert_eq!(page["scope"]["face_count"], full["scope"]["faces"].as_array().unwrap().len());
    for key in ["items", "total", "next_offset", "complete", "revision"] {
        assert_eq!(page[key], full[key]);
    }
    for key in ["revision","geometry","complete","total","tested_triangle_pairs"] {
        assert_eq!(overview[key],details[key]);
    }
    let steps=&result(16)["structuredContent"]["replies"];
    assert_eq!(steps[0]["result"]["operation"]["object"],5);
    assert!(steps[0]["result"]["operation"].get("created_face_ids").is_none());
    assert!(steps[1]["result"]["topology"].is_object());
    assert_eq!(steps[2]["result"]["items"].as_array().unwrap().len(),1);
    assert_eq!(steps[3]["result"]["image_content_index"],1);
    let raw=reply(&invoke(port,&[],r#"{"command":"capture","width":128,"height":128}"#));
    assert!(raw["result"]["artifacts"]["png"]["path"].is_string());
    let full=reply(&invoke(port,&[],r#"{"command":"capture","response":"full","width":128,"height":128}"#));
    assert!(full["result"]["png_base64"].is_string());
}

#[test]
fn editor_create_is_blank_and_refuses_to_replace_a_saved_mesh() {
    let root=std::env::temp_dir().join(format!("mesh-create-{}",std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let create=|name:&str|Command::new(env!("CARGO_BIN_EXE_atk-mesh-cli"))
        .current_dir(&root).args(["--editor",name,"create"]).output().unwrap();
    assert!(!create("../bad").status.success());
    assert!(create("blank").status.success());
    let blank=root.join(".mesh/workspaces/blank");
    let file=blank.join("mesh.toml");
    let data=std::fs::read(&file).unwrap();
    assert!(!blank.join("project.json").exists());
    let project:Value=serde_json::from_str(&atk_mesh::mesh_tree::storage::source(&blank).unwrap()).unwrap();
    assert!(project["mesh"]["faces"].as_object().unwrap().is_empty());
    assert!(!create("blank").status.success());
    assert_eq!(data,std::fs::read(file).unwrap());
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn summary_supports_revolve_and_identifies_unsupported_steps_before_editing() {
    let (_server, port) = start_server_at(false, None, false);
    let step = serde_json::json!({"command":"revolve","name":"Cup","segments":12,"profile":[[0,0],[1,0],[1,1],[0,1]]});
    let mut batch = serde_json::json!({"command":"batch","summary":true,"save_once":true,"commands":[step,{"command":"inspect_defects"}]});
    let error = reply(&invoke(port, &[], &batch.to_string()));
    assert_eq!(error["completed"], 0);
    assert_eq!(error["failed_command"], 2);
    assert!(error["error"].as_str().unwrap().contains("inspect_defects"));
    batch["commands"] = serde_json::json!([step]);
    let result = reply(&invoke(port, &[], &batch.to_string()));
    assert_eq!(result["completed"], 1, "{result}");
    assert_eq!(result["result"]["revision"], 1);
    assert_eq!(result["result"]["validation"]["boundary_edges"], 0);
}

#[test]
fn summary_supports_collection_edits_and_focused_preview() {
    use serde_json::json;
    let (_server, port) = start_server_at(false, None, false);
    let setup = json!({"command":"batch","summary":true,"save_once":true,"commands":[
        {"command":"object_create_box","name":"Left","min":[0,0,0],"max":[1,1,1]},
        {"command":"object_create_box","name":"Right","min":[20,0,0],"max":[21,1,1]},
        {"command":"collection_create","name":"Study","objects":[1]},
        {"command":"collection_update","collection":1,"add_objects":[2]}
    ]});
    let result = reply(&invoke(port, &[], &setup.to_string()));
    assert_eq!(result["completed"], 4, "{result}");
    let update = json!({"command":"batch","summary":true,"save_once":true,"commands":[
        {"command":"query_mesh","kind":"objects","collection":1},
        {"command":"collection_delete","collection":1}
    ]});
    let result = reply(&invoke(port, &[], &update.to_string()));
    assert_eq!(result["queries"][0]["result"]["total"], 2, "{result}");
    assert_eq!(result["completed"], 2);

    let args = json!({"summary":true,"save_once":true,"commands":[
        {"command":"collection_create","name":"Focus","as":"group"},
        {"command":"collection_update","collection":{"ref":"group.collection"},"add_objects":[2]},
        {"command":"vertex_color_set","object":2,"color":[1,0,0]}
    ],"view":{"solo_collections":[{"ref":"group.collection"}],"mode":"shaded","yaw":0,"pitch":0,"fit":true,"width":160,"height":160}});
    let request = json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"mesh_edit","arguments":args}});
    let output = invoke(port, &["--mcp","--compact"], &request.to_string());
    let response: Value = serde_json::from_slice(&output.stdout).unwrap();
    let result = &response["result"]["structuredContent"];
    assert_eq!(result["completed"], 3, "{result}");
    assert!(result.get("replies").is_none());
    assert_eq!(result["preview"]["camera"]["center"][0].as_f64(), Some(20.5));
    assert_eq!(response["result"]["content"][1]["mimeType"], "image/png");
}

#[test]
fn summary_keeps_interleaved_mesh_queries_and_duplicate_bindings() {
    let (_server, port) = start_server_at(false, None, false);
    let batch = serde_json::json!({"command":"batch","summary":true,"save_once":true,"commands":[
        {"command":"revolve","name":"Dial","axis":"z","segments":8,"profile":[[0,0],[1,0],[1,2],[0,2]]},
        {"command":"query_mesh","kind":"objects","fields":["name","bounds"]},
        {"command":"object_duplicate","object":1,"as":"copy"},
        {"command":"object_move","object":{"ref":"copy.object"},"value":[3,0,0]},
        {"command":"vertex_color_set","object":{"ref":"copy.object"},"color":[1,0.5,0]},
        {"command":"query_mesh","kind":"objects","fields":["name","bounds"]}
    ]});
    let result = reply(&invoke(port, &[], &batch.to_string()));
    assert_eq!(result["completed"], 6, "{result}");
    assert_eq!(result["result"]["revision"], 4);
    assert!(result.get("replies").is_none());
    let queries = result["queries"].as_array().unwrap();
    assert_eq!(queries.len(), 2);
    assert_eq!(queries[0]["step"], 2);
    assert_eq!(queries[0]["result"]["total"], 1);
    assert_eq!(queries[0]["result"]["items"][0]["bounds"]["max"][2], 2.0);
    assert_eq!(queries[1]["step"], 6);
    assert_eq!(queries[1]["result"]["items"][1]["name"], "Dial Copy");
    let edits = serde_json::json!({"command":"batch","summary":true,"save_once":true,"commands":[
        {"command":"object_duplicate","object":1,"value":[6,0,0]},
        {"command":"vertex_color_set","object":3,"color":[0,0,1]}
    ]});
    let result = reply(&invoke(port, &[], &edits.to_string()));
    assert_eq!(result["completed"], 2, "{result}");
    assert_eq!(result["result"]["revision"], 6);
}

#[test]
fn summary_saves_consuming_cut_and_delete_before_failed_step() {
    let (server, port) = start_server_at(false, None, false);
    let batch = r#"{"command":"batch","summary":true,"save_once":true,"commands":[
        {"command":"object_create_box","name":"Base","min":[0,0,0],"max":[2,2,2]},
        {"command":"object_create_box","name":"Cutter","min":[1,1,1],"max":[3,3,3]},
        {"command":"solid_boolean","base":1,"tools":[2],"operation":"difference","consume_tools":true},
        {"command":"object_delete","object":1},
        {"command":"object_delete","object":2}
    ]}"#;
    let result = reply(&invoke(port, &[], batch));
    assert_eq!(result["completed"], 4, "{result}");
    assert_eq!(result["failed_command"], 5);
    assert_eq!(result["result"]["counts"]["objects"], 1);
    assert!(result.get("replies").is_none());
    let saved = atk_mesh::mesh_tree::storage::source(&server.workspace).unwrap().into_bytes();
    let project: Value = serde_json::from_slice(&saved).unwrap();
    assert_eq!(project["revision"], 4);
    assert_eq!(project["mesh"]["objects"].as_object().unwrap().len(), 1);
    assert!(project["mesh"]["objects"]["3"].is_object());
}

#[test]
fn summary_batch_keeps_valid_prefix_and_checks_revisions() {
    let (server, port) = start_server_at(false, None, false);
    let batch = r#"{"command":"batch","summary":true,"save_once":true,"commands":[
        {"command":"object_create_box","name":"Shell","min":[0,0,0],"max":[1,1,1],"revision":0},
        {"command":"uv_project","mode":"box","object":1,"revision":1},
        {"command":"uv_project","mode":"box","object":1,"revision":1}
    ]}"#;
    let result = reply(&invoke(port, &[], batch));
    assert_eq!(result["completed"], 2, "{result}");
    assert_eq!(result["failed_command"], 3);
    assert_eq!(result["result"]["revision"], 2);
    assert_eq!(result["result"]["validation"]["boundary_edges"], 0);
    assert!(result.get("replies").is_none());
    let saved = atk_mesh::mesh_tree::storage::source(&server.workspace).unwrap().into_bytes();
    let project: Value = serde_json::from_slice(&saved).unwrap();
    assert_eq!(project["revision"], 2);
    let undo = reply(&invoke(port, &[], r#"{"command":"undo"}"#));
    assert_eq!(undo["ok"], true, "{undo}");
    let query = r#"{"command":"query_mesh","kind":"objects"}"#;
    assert_eq!(reply(&invoke(port, &[], query))["result"]["total"], 1);
}

#[test]
fn bulk_textures_reject_invalid_scopes_without_partial_assignments() {
    let (server, port) = start_server_at(false, None, false);
    let batch = r#"{"command":"batch","summary":true,"save_once":true,"commands":[
        {"command":"object_create_box","name":"Shell","min":[0,0,0],"max":[1,1,1]},
        {"command":"object_create_box","name":"Lid","min":[0,1,0],"max":[1,2,1]}
    ]}"#;
    let result = reply(&invoke(port, &[], batch));
    assert_eq!(result["completed"], 2, "{result}");
    assert!(result.get("replies").is_none());
    let paint = r#"{"command":"texture_define","name":"green","width":1,"height":1,"rgba_base64":"AP8A/w=="}"#;
    assert_eq!(reply(&invoke(port, &[], paint))["ok"], true);
    let request = r#"{"command":"texture_assign_many","assignments":[{"objects":[1,2],"texture":"green"},{"objects":[2],"faces":[1],"texture":null}]}"#;
    assert_eq!(reply(&invoke(port, &[], request))["ok"], false);
    let read = || -> Value {
        let bytes = atk_mesh::mesh_tree::storage::source(&server.workspace).unwrap().into_bytes();
        serde_json::from_slice(&bytes).unwrap()
    };
    assert_eq!(read()["revision"], 3);
    let valid = request.replace("[2]", "[1]");
    assert_eq!(reply(&invoke(port, &[], &valid))["ok"], true);
    let saved = read();
    assert_eq!(saved["revision"], 4);
    assert!(saved["mesh"]["face_textures"]["1"].is_null());
    assert_eq!(saved["mesh"]["face_textures"]["2"], "green");
    assert_eq!(reply(&invoke(port, &[], r#"{"command":"undo"}"#))["ok"], true);
    assert!(read()["mesh"]["face_textures"]["2"].is_null());
}

#[test]
fn position_batch_matches_individual_edits_and_undo() {
    let (_ordinary, port) = start_server(false);
    let (_deferred, batch_port) = start_server(false);
    let mut batch = serde_json::json!({"command":"batch","commands":[
        {"command":"object_move","object":1,"value":[0,0,0]},
        {"command":"move_vertices","object":1,"offsets":[{"vertex":1,"delta":[0,0.125,0]}]},
        {"command":"object_move","object":1,"value":[1,0,0],"response":"compact"}
    ]});
    let expected = reply(&invoke(port, &[], &batch.to_string()));
    assert_eq!(expected["ok"], true, "{expected}");
    batch["save_once"] = Value::Bool(true);
    let actual = reply(&invoke(batch_port, &[], &batch.to_string()));
    assert_eq!(actual, expected);

    for command in ["save", "undo", "undo", "redo", "save"] {
        let request = serde_json::json!({"command":command,"response":"full"}).to_string();
        let expected = reply(&invoke(port, &[], &request));
        assert_eq!(expected["ok"], true, "{expected}");
        assert_eq!(reply(&invoke(batch_port, &[], &request)), expected);
    }
}

#[test]
fn position_batch_persists_only_valid_prefix() {
    let (server, port) = start_server_at(false, None, false);
    let create = r#"{"command":"object_create_box","name":"Block","min":[0,0,0],"max":[1,1,1]}"#;
    assert_eq!(reply(&invoke(port, &[], create))["ok"], true);
    let batch = r#"{"command":"batch","save_once":true,"commands":[
        {"command":"object_move","object":1,"value":[1,0,0],"revision":1},
        {"command":"move_vertices","object":1,"offsets":[{"vertex":999,"delta":[0,1,0]}],"revision":2},
        {"command":"object_move","object":1,"value":[2,0,0]}
    ]}"#;
    let result = reply(&invoke(port, &[], batch));
    assert_eq!(result["failed_command"], 2, "{result}");
    assert_eq!(result["replies"][0]["result"]["revision"], 2);
    assert!(result["replies"][1]["error"].as_str().unwrap().contains("999"));
    let saved = atk_mesh::mesh_tree::storage::source(&server.workspace).unwrap();
    let project: Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(project["revision"], 2);
    let current = reply(&invoke(port, &[], r#"{"command":"save","response":"full"}"#));
    assert_eq!(project["mesh"]["vertices"], current["result"]["mesh"]["vertices"]);
    let undo = reply(&invoke(port, &[], r#"{"command":"undo","response":"full"}"#));
    assert_eq!(undo["ok"], true);
    assert_ne!(project["mesh"]["vertices"], undo["result"]["mesh"]["vertices"]);
}

#[test]
fn compact_batch_persists_prefix_and_invalidates_cached_objects() {
    let (server, port) = start_server_at(false, None, false);
    let query = r#"{"command":"query_mesh","kind":"objects","if_revision":0}"#;
    assert_eq!(reply(&invoke(port, &[], query))["result"]["unchanged"], true);
    let batch = r#"{"command":"batch","compact":true,"save_once":true,"commands":[
        {"command":"object_create_box","name":"Shell","min":[0,0,0],"max":[1,1,1]},
        {"command":"object_create_box","name":"Shell","min":[0,0,0],"max":[1,1,1]}
    ]}"#;
    let result = reply(&invoke(port, &[], batch));
    assert_eq!(result["failed_command"], 2, "{result}");
    assert_eq!(reply(&invoke(port, &[], query))["result"]["total"], 1);
    let saved = atk_mesh::mesh_tree::storage::source(&server.workspace).unwrap().into_bytes();
    let project: Value = serde_json::from_slice(&saved).unwrap();
    assert_eq!(project["revision"], 1);

    let batch = r#"{"command":"batch","compact":true,"commands":[
        {"command":"uv_project","mode":"box","object":1},
        {"command":"uv_project","mode":"box","object":1}
    ]}"#;
    let result = reply(&invoke(port, &[], batch));
    assert_eq!(result["common_result"]["counts"]["objects"], 1, "{result}");
    assert!(result["replies"][0]["result"].get("counts").is_none());
}

#[test]
fn mcp_session_targets_the_locked_editor_by_project_and_name() {
    let root = std::env::temp_dir().join(format!("mesh-mcp-{}", std::process::id()));
    let workspace = root.join(".mesh/workspaces/study");
    let (server, _) = start_server_at(false, Some(workspace), true);
    let mut child = Command::new(env!("CARGO_BIN_EXE_atk-mesh-cli"))
        .args(["--mcp", "--compact", "--project"])
        .arg(&root)
        .args(["--session", "study"])
        .env("MESH_PORT", "invalid")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(
        br#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"query_mesh","arguments":{"kind":"objects"}}}"#
    ).unwrap();
    let output = child.wait_with_output().unwrap();
    let response = reply(&output);
    assert_eq!(response["result"]["isError"], false, "{response}");
    assert_eq!(response["result"]["structuredContent"]["result"]["items"].as_array().unwrap().len(), 1);
    drop(server);
    for dir in [root.join(".mesh/workspaces"), root.join(".mesh"), root] {
        std::fs::remove_dir(dir).unwrap();
    }
}

fn get(port: u16, path: &str) -> (u16, String) {
    let (status, _, body) = get_with_headers(port, path, "");
    (status, body)
}

fn get_with_headers(port: u16, path: &str, request_headers: &str) -> (u16, String, String) {
    let mut connection = TcpStream::connect(("127.0.0.1", port)).unwrap();
    write!(connection, "GET {path} HTTP/1.0\r\n{request_headers}\r\n").unwrap();
    let mut response = String::new();
    connection.read_to_string(&mut response).unwrap();
    let (headers, body) = response.split_once("\r\n\r\n").unwrap();
    let status = headers.split_whitespace().nth(1).unwrap().parse().unwrap();
    (status, headers.to_string(), body.to_string())
}

fn get_json(port: u16, path: &str) -> (u16, Value) {
    let (status, body) = get(port, path);
    (status, serde_json::from_str(&body).unwrap())
}

#[test]
fn batch_job_survives_disconnect_and_repeated_submission() {
    let (mut server, port) = start_server(false);
    let body = r#"{"id":"hardware","commands":[{"command":"object_create_box","name":"First edit","min":[3,0,0],"max":[4,1,1]},{"command":"capture","width":1200,"height":1000},{"command":"object_create_box","name":"Last edit","min":[5,0,0],"max":[6,1,1]}]}"#;
    let mut connection = TcpStream::connect(("127.0.0.1", port)).unwrap();
    write!(connection, "POST /batch-jobs HTTP/1.0\r\nContent-Length: {}\r\n\r\n{body}", body.len()).unwrap();
    drop(connection);

    let status_request = r#"{"command":"batch_status","id":"hardware"}"#;
    let acknowledged = reply(&invoke(port, &[], status_request));
    assert_eq!(acknowledged["result"]["id"], "hardware", "{acknowledged}");
    let submission = body.replacen('{', r#"{"command":"batch_submit","#, 1);
    let replay = reply(&invoke(port, &[], &submission));
    assert_eq!(replay["result"]["id"], "hardware", "{replay}");

    let started = Instant::now();
    let status = loop {
        let response = reply(&invoke(port, &[], status_request));
        let status = &response["result"];
        if status["state"] == "completed" {
            break status.clone();
        }
        assert!(matches!(status["state"].as_str(), Some("queued" | "running")), "{response}");
        assert!(started.elapsed() < Duration::from_secs(10), "{response}");
        std::thread::sleep(Duration::from_millis(20));
    };
    assert_eq!(status["completed"], 3);
    let last = reply(&invoke(port, &[], r#"{"command":"batch_status","id":"hardware","reply":3}"#));
    assert_eq!(last["result"]["reply"]["ok"], true, "{last}");
    let repeated = reply(&invoke(port, &[], &submission));
    assert_eq!(repeated["result"]["saved_revision"], status["saved_revision"]);
    let conflict = submission.replace("Last edit", "Other edit");
    assert!(!invoke(port, &[], &conflict).status.success());

    let objects = invoke(port, &[], r#"{"command":"query_mesh","kind":"objects","response":"full"}"#);
    let output = String::from_utf8(objects.stdout).unwrap();
    assert_eq!(output.matches("First edit").count(), 1, "{output}");
    assert_eq!(output.matches("Last edit").count(), 1, "{output}");

    server.child.kill().unwrap();
    server.child.wait().unwrap();
    let (_reopened, new_port) = start_server_at(false, Some(server.workspace.clone()), false);
    let reopened = reply(&invoke(new_port, &[], &submission));
    assert_eq!(reopened["result"], status);
}

#[test]
fn transaction_defaults_to_a_reconnectable_job_across_mcp_and_cli() {
    let (_server, port) = start_server(false);
    let commands = serde_json::json!([
        {"command":"object_create_box","name":"Reconnectable edit","min":[3,0,0],"max":[4,1,1]}
    ]);
    let rpc = serde_json::json!({
        "jsonrpc":"2.0","id":1,"method":"tools/call",
        "params":{"name":"transaction","arguments":{"job_id":"cartridge-edit","commit":true,"commands":commands}}
    }).to_string();
    let mut connection = TcpStream::connect(("127.0.0.1", port)).unwrap();
    write!(connection, "POST /mcp HTTP/1.0\r\nContent-Length: {}\r\n\r\n{rpc}", rpc.len()).unwrap();
    drop(connection);

    let status_request = r#"{"command":"batch_status","id":"cartridge-edit"}"#;
    let accepted = reply(&invoke(port, &[], status_request));
    assert_eq!(accepted["result"]["id"], "cartridge-edit", "{accepted}");
    let retry = serde_json::json!({"command":"transaction","job_id":"cartridge-edit","commit":true,"commands":commands});
    let retried = reply(&invoke(port, &[], &retry.to_string()));
    assert_eq!(retried["result"]["id"], "cartridge-edit", "{retried}");

    let started = Instant::now();
    loop {
        let response = reply(&invoke(port, &[], status_request));
        let state = response["result"]["state"].as_str();
        if state == Some("completed") {
            break;
        }
        assert!(matches!(state, Some("queued" | "running")), "{response}");
        assert!(started.elapsed() < Duration::from_secs(10));
        std::thread::sleep(Duration::from_millis(20));
    }

    let receipt = reply(&invoke(port, &[], r#"{"command":"batch_status","id":"cartridge-edit","reply":1}"#));
    assert_eq!(receipt["result"]["reply"]["ok"], true, "{receipt}");
    let objects = invoke(port, &[], r#"{"command":"query_mesh","kind":"objects","response":"full"}"#);
    let output = String::from_utf8(objects.stdout).unwrap();
    assert_eq!(output.matches("Reconnectable edit").count(), 1, "{output}");

    let preview = r#"{"command":"transaction","commit":false,"commands":[{"command":"object_move","object":1,"value":[2,0,0]}]}"#;
    let default_job = reply(&invoke(port, &[], preview));
    let generated_id = default_job["result"]["id"].as_str().expect("CLI generated job id");
    assert!(generated_id.starts_with("transaction-"));
}

#[test]
fn editor_lease_can_be_pinned_renewed_and_expire_despite_polling() {
    let (mut server, port) = start_server_with_options(false, None, true, &["--idle-timeout", "1", "--keep-open"]);
    let status_request = r#"{"command":"editor_lease"}"#;
    let pinned = reply(&invoke(port, &[], status_request));
    assert_eq!(pinned["result"]["pinned"], true);
    assert!(pinned["result"]["idle_remaining_ms"].is_null());
    std::thread::sleep(Duration::from_millis(1100));
    assert!(server.child.try_wait().unwrap().is_none());

    let unpin = reply(&invoke(port, &[], r#"{"command":"editor_lease","action":"unpin"}"#));
    assert_eq!(unpin["result"]["pinned"], false);
    std::thread::sleep(Duration::from_millis(300));
    let before = reply(&invoke(port, &[], status_request));
    let renewed = reply(&invoke(port, &[], r#"{"command":"editor_lease","action":"renew"}"#));
    assert!(renewed["result"]["idle_remaining_ms"].as_u64() > before["result"]["idle_remaining_ms"].as_u64());

    let started = Instant::now();
    loop {
        if let Some(exit) = server.child.try_wait().unwrap() {
            assert!(exit.success());
            break;
        }
        assert!(started.elapsed() < Duration::from_secs(3), "polling prevented expiry");
        let _ = invoke(port, &[], status_request);
        std::thread::sleep(Duration::from_millis(50));
    }

    let (_reopened, next_port) = start_server_at(false, Some(server.workspace.clone()), false);
    assert!(invoke(next_port, &[], status_request).status.success());
}

#[test]
fn close_when_idle_drains_the_batch_and_releases_the_workspace() {
    let (mut server, port) = start_server_with_options(false, None, true, &["--keep-open"]);
    let submit = r#"{"command":"batch_submit","id":"drain","commands":[{"command":"capture","width":2048,"height":2048},{"command":"object_create_box","name":"Drained edit","min":[3,0,0],"max":[4,1,1]}]}"#;
    assert!(invoke(port, &[], submit).status.success());
    let close = reply(&invoke(port, &[], r#"{"command":"editor_lease","action":"close_when_idle"}"#));
    assert_eq!(close["result"]["closing"], true, "{close}");
    assert_eq!(close["result"]["job_active"], true, "{close}");

    let started = Instant::now();
    loop {
        if let Some(exit) = server.child.try_wait().unwrap() {
            assert!(exit.success());
            break;
        }
        assert!(started.elapsed() < Duration::from_secs(10), "editor failed to drain the job");
        std::thread::sleep(Duration::from_millis(50));
    }

    let (_reopened, next_port) = start_server_at(false, Some(server.workspace.clone()), false);
    let last = reply(&invoke(next_port, &[], r#"{"command":"batch_status","id":"drain","reply":2}"#));
    assert_eq!(last["result"]["state"], "completed", "{last}");
    assert_eq!(last["result"]["reply"]["ok"], true);
    let objects = invoke(next_port, &[], r#"{"command":"query_mesh","kind":"objects","response":"full"}"#);
    assert!(String::from_utf8(objects.stdout).unwrap().contains("Drained edit"));
}

fn connect_updates(port: u16, query: &str) -> BufReader<TcpStream> {
    let mut connection = TcpStream::connect(("127.0.0.1", port)).unwrap();
    connection.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    write!(connection, "GET /api/events{query} HTTP/1.1\r\nHost: localhost\r\n\r\n").unwrap();
    let mut reader = BufReader::new(connection);
    let mut headers = String::new();
    loop {
        let mut line = String::new();
        assert_ne!(reader.read_line(&mut line).unwrap(), 0);
        if line == "\r\n" {
            break;
        }
        headers.push_str(&line);
    }
    assert!(headers.starts_with("HTTP/1.1 200"));
    assert!(headers.contains("Content-Type: text/event-stream"));
    assert_eq!(read_update(&mut reader), ": connected");
    reader
}

fn read_update(reader: &mut BufReader<TcpStream>) -> String {
    let mut message = String::new();
    loop {
        let mut line = String::new();
        assert_ne!(reader.read_line(&mut line).unwrap(), 0);
        if line == "\n" {
            return message.trim_end().to_owned();
        }
        message.push_str(&line);
    }
}

#[test]
fn viewer_streams_referenced_images_and_preserves_portable_json() {
    use serde_json::json;
    let (viewer, port) = start_server_with_options(true, None, true, &["--lan"]);
    let mut doc = atk_mesh::Document::default();
    doc.execute(json!({"command":"texture_define","name":"skin","width":16,"height":16,"rgba_base64":atk_mesh::base64::encode(&[255, 0, 0, 255].repeat(256))})).unwrap();
    let directory = viewer.workspace.join("model");
    atk_mesh::session::Session::create_from_document(&directory, &doc).unwrap();
    let (status, manifest) = get_json(port, "/viewer-project.json?workspace=model");
    assert_eq!(status, 200);
    let file = manifest["mesh"]["textures"]["skin"]["rgba_base64"]["file"].as_str().unwrap();
    let mut connection = TcpStream::connect(("127.0.0.1", port)).unwrap();
    write!(connection, "GET /{file}?workspace=model HTTP/1.0\r\n\r\n").unwrap();
    let mut response = Vec::new();
    connection.read_to_end(&mut response).unwrap();
    assert!(response.starts_with(b"HTTP/1.0 200"));
    assert!(response.ends_with(&std::fs::read(directory.join(file)).unwrap()));
    assert_eq!(get(port, "/textures/../project.json?workspace=model").0, 404);
    assert_eq!(get(port, &format!("/{file}?workspace=../model")).0, 404);
    let (_, portable) = get_json(port, "/project.json?workspace=model");
    assert!(portable["mesh"]["textures"]["skin"]["rgba_base64"].is_string());
}

#[test]
fn lan_viewer_reads_saved_mesh_over_loopback() {
    let (viewer, port) = start_server_with_options(true, None, true, &["--lan"]);
    common::write_cube_project(&viewer.workspace.join("model"));

    let list = invoke(port, &["--list-workspaces"], "");
    assert!(list.status.success());
    assert_eq!(reply(&list)["result"]["workspaces"][0]["path"], "model");
    assert_eq!(get(port, "/").0, 200);
    assert_eq!(get(port, "/project.json?workspace=model").0, 200);

    let rejected = invoke(port, &[], r#"{"command":"move","value":[0,1,0]}"#);
    assert!(!rejected.status.success());
    assert!(
        reply(&rejected)["error"]
            .as_str()
            .unwrap()
            .contains("read-only")
    );
}

#[test]
fn lan_option_rejects_workspace_editor_before_binding() {
    let (viewer, port) = start_server(true);
    let workspace = viewer.workspace.join("editor");
    let output = Command::new(env!("CARGO_BIN_EXE_atk-mesh"))
        .args(["--lan", "--workspace"])
        .arg(&workspace)
        .args(["--port", &port.to_string()])
        .output()
        .unwrap();

    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("cannot be combined with --workspace"));
    assert!(!workspace.exists());
}

#[test]
fn viewer_updates_cover_partial_batches_and_saved_edits() {
    let (viewer, viewer_port) = start_server(true);
    let (_editor, editor_port) = start_server_at(false, Some(viewer.workspace.join("model")), true);
    let query = "?workspace=model";
    let mut editor_events = connect_updates(editor_port, "");
    let mut saved_events = connect_updates(viewer_port, query);

    let before = get_json(editor_port, "/state").1["result"]["revision"].as_u64().unwrap();
    let batch = r#"[
        {"command":"object_create_box","name":"Part","min":[2,0,0],"max":[3,1,1]},
        {"command":"invalid_command"}
    ]"#;
    let output = invoke(editor_port, &["--batch"], batch);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(read_update(&mut editor_events), "event: change\ndata: {}");
    assert_eq!(read_update(&mut saved_events), "event: change\ndata: {}");

    let (_, saved) = get_json(viewer_port, &format!("/state{query}"));
    assert_eq!(saved["result"]["revision"].as_u64().unwrap(), before + 1);
    assert!(saved["result"]["mesh"]["objects"].as_object().unwrap().values().any(|object| object["name"] == "Part"));

    drop(saved_events);
    let undo = invoke(editor_port, &[], r#"{"command":"undo"}"#);
    assert!(undo.status.success());
    let _reconnected = connect_updates(viewer_port, query);
    let (_, latest) = get_json(viewer_port, &format!("/state{query}"));
    assert_eq!(latest["result"]["revision"].as_u64().unwrap(), before + 2);
}

#[test]
fn cli_imports_obj_scan_coordinates_and_polygon_winding() {
    let (server, port) = start_server_at(false, None, false);
    let scan = "o Panel\nvn 0 0 1\nv 12 0 4\nv 17 0 4\nv 17 3 4\nv 12 3 4\nf 1//1 2//1 3//1 4//1\n";
    std::fs::write(server.workspace.join("scan.obj"), scan).unwrap();
    let output = invoke(port, &[], r#"{"command":"import_obj","path":"scan.obj"}"#);
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stdout));
    let saved: Value = serde_json::from_slice(&atk_mesh::mesh_tree::storage::source(&server.workspace).unwrap().into_bytes()).unwrap();
    assert_eq!(saved["mesh"]["vertices"]["1"], serde_json::json!([12.0,0.0,4.0]));
    assert_eq!(saved["mesh"]["faces"]["1"], serde_json::json!([1,2,3,4]));
}

#[test]
fn cli_imports_binary_fbx_and_persists_editable_geometry() {
    let mut source = atk_mesh::Document::default();
    source.execute(serde_json::json!({"command":"object_create_box","name":"Cargo","min":[2,0,0],"max":[3,1,1],"origin":[2,0,0]})).unwrap();
    let exported = source.execute(serde_json::json!({"command":"export","format":"fbx"})).unwrap();
    let bytes = atk_mesh::base64::decode(exported["fbx_base64"].as_str().unwrap()).unwrap();

    let (server, port) = start_server_at(false, None, false);
    std::fs::write(server.workspace.join("cargo.fbx"), bytes).unwrap();
    let output = invoke(port, &[], r#"{"command":"import_fbx","path":"cargo.fbx","response":"full"}"#);
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stdout));
    let response = reply(&output);
    assert_eq!(response["result"]["operation"]["vertices"], 16);
    assert_eq!(response["result"]["operation"]["faces"], 12);
    let mesh = &response["result"]["mesh"];
    assert_eq!(mesh["objects"]["2"]["name"], "Cargo");
    assert_eq!(mesh["objects"]["2"]["origin"], serde_json::json!([2.0,0.0,0.0]));
    assert_eq!(mesh["vertices"]["9"], serde_json::json!([2.0,0.0,0.0]));
    assert_eq!(mesh["faces"]["7"].as_array().unwrap().len(), 4);
    let saved: Value = serde_json::from_slice(&atk_mesh::mesh_tree::storage::source(&server.workspace).unwrap().into_bytes()).unwrap();
    assert_eq!(&saved["mesh"], mesh);

    std::fs::write(server.workspace.join("broken.fbx"), b"not an FBX file").unwrap();
    let rejected = invoke(port, &[], r#"{"command":"import_fbx","path":"broken.fbx"}"#);
    assert_eq!(rejected.status.code(), Some(1));
    let (_, state) = get_json(port, "/state");
    assert_eq!(&state["result"]["mesh"], mesh);
    let undone = invoke(port, &[], r#"{"command":"undo","response":"full"}"#);
    assert_eq!(reply(&undone)["result"]["mesh"]["objects"], serde_json::json!({}));
}

#[test]
fn cli_imports_ascii_fbx_with_units_and_mirrored_winding() {
    let (server, port) = start_server_at(false, None, false);
    let ascii = r#"; FBX 7.4.0 project file
FBXHeaderExtension: {
    FBXHeaderVersion: 1003
    FBXVersion: 7400
}
GlobalSettings: {
    Properties70: {
        P: "UpAxis", "int", "Integer", "", 1
        P: "UpAxisSign", "int", "Integer", "", 1
        P: "FrontAxis", "int", "Integer", "", 2
        P: "FrontAxisSign", "int", "Integer", "", 1
        P: "CoordAxis", "int", "Integer", "", 0
        P: "CoordAxisSign", "int", "Integer", "", 1
        P: "UnitScaleFactor", "double", "Number", "", 1
    }
}
Objects: {
    Geometry: 100, "Geometry::Panel", "Mesh" {
        Vertices: *9 { a: 0,0,0,100,0,0,0,100,0 }
        PolygonVertexIndex: *6 { a: 0,1,-3,0,1,-1 }
    }
    Model: 200, "Model::Panel", "Mesh" {
        Properties70: {
            P: "Lcl Translation", "Lcl Translation", "", "A", 200,0,0
            P: "Lcl Scaling", "Lcl Scaling", "", "A", -1,1,1
        }
    }
}
Connections: {
    C: "OO",100,200
    C: "OO",200,0
}
"#;
    std::fs::write(server.workspace.join("panel.fbx"), ascii).unwrap();
    let output = invoke(port, &[], r#"{"command":"import_fbx","path":"panel.fbx","response":"full"}"#);
    let response = reply(&output);
    assert!(output.status.success(), "{response}");
    let mesh = &response["result"]["mesh"];
    assert_eq!(mesh["objects"]["1"]["name"], "Panel");
    assert_eq!(mesh["objects"]["1"]["origin"], serde_json::json!([2.0, 0.0, 0.0]));
    assert_eq!(mesh["vertices"]["2"], serde_json::json!([1.0, 0.0, 0.0]));
    assert_eq!(mesh["faces"]["1"], serde_json::json!([1, 3, 2]));
    assert_eq!(mesh["faces"].as_object().unwrap().len(), 1);
}

#[test]
fn binary_stl_export_works_with_compact_and_full_replies() {
    let (server, port) = start_server_at(false, None, false);
    let create = invoke(port, &[], r#"{"command":"object_create_box","name":"Part","min":[2,0,-0.25],"max":[3,0.5,0.75],"origin":[2,0,0]}"#);
    assert_eq!(reply(&create)["ok"], true);

    let path = server.workspace.join("part.stl");
    let output_path = path.to_str().unwrap();
    let compact = reply(&invoke(port, &["--output", output_path], r#"{"command":"export"}"#));
    assert_eq!(compact["ok"], true, "{compact}");
    assert_eq!(compact["result"]["artifacts"]["stl"]["bytes"], 684);
    assert!(compact["result"]["stl_base64"].is_null());

    let bytes = std::fs::read(&path).unwrap();
    assert_eq!(bytes.len(), 84 + 12 * 50);
    assert_eq!(u32::from_le_bytes(bytes[80..84].try_into().unwrap()), 12);
    let mut bounds = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
    for facet in bytes[84..].chunks_exact(50) {
        let values: Vec<_> = facet[..48]
            .chunks_exact(4)
            .map(|word| f32::from_le_bytes(word.try_into().unwrap()))
            .collect();
        let normal_length_squared: f32 = values[..3].iter().map(|value| value * value).sum();
        assert_eq!(normal_length_squared, 1.0);
        assert_eq!(facet[48..], [0, 0]);
        for vertex in values[3..].chunks_exact(3) {
            for axis in 0..3 {
                bounds.0[axis] = bounds.0[axis].min(vertex[axis]);
                bounds.1[axis] = bounds.1[axis].max(vertex[axis]);
            }
        }
    }
    assert_eq!(bounds, ([2000.0, -750.0, 0.0], [3000.0, 250.0, 500.0]));

    let full = reply(&invoke(port, &["--output", output_path], r#"{"command":"export","response":"full"}"#));
    assert_eq!(full["ok"], true, "{full}");
    assert_eq!(full["result"]["unit"], "millimeter");
    assert_eq!(full["result"]["up_axis"], "Z");
    assert_eq!(std::fs::read(path).unwrap(), bytes);
}

#[test]
fn camera_only_review_and_preview_commit_work_through_cli() {
    let (_server, port) = start_server(false);
    let send = |input: Value| {
        let flags: &[&str] = if input["command"] == "transaction" { &["--wait"] } else { &[] };
        reply(&invoke(port, flags, &input.to_string()))
    };
    let preview = send(serde_json::json!({
        "command":"transaction", "commit":false,
        "commands":[{"command":"object_move","object":1,"value":[2,0,0]}],
        "preview":{"width":64,"height":64}
    }));
    assert_eq!(preview["ok"], true);
    assert!(preview.get("turn_handoff").is_none());
    let request = serde_json::json!({
        "command":"transaction", "commit":true,
        "preview_id":preview["result"]["preview_id"], "revision":preview["result"]["revision"]
    });
    let defined = send(serde_json::json!({
        "command":"review_define","name":"approach",
        "view":{"width":64,"height":64,"yaw":24},
        "dimensions":[{"object":1}],"wireframe":false,"defects":false
    }));
    assert_eq!(defined["ok"], true);
    let reviewed = send(serde_json::json!({"command":"review_run","name":"approach","preset_version":1}));
    assert_eq!(reviewed["ok"], true, "{reviewed}");
    let result = &reviewed["result"];
    assert_eq!(result["artifacts"].as_object().unwrap().len(), 2);
    assert!(result["artifacts"]["neutral"]["path"].is_string());
    assert_eq!(result["dimensions"][0]["bounds"]["min"], serde_json::json!([-1.0,-1.0,-1.0]));

    let committed = send(request.clone());
    assert_eq!(committed["ok"], true, "{committed}");
    let base = preview["result"]["revision"].as_u64().unwrap();
    assert_eq!(committed["result"]["revision"], base + 1);
    assert!(committed.get("turn_handoff").is_none());
    assert!(committed["result"].get("defects_after").is_none());
    assert_eq!(send(request)["ok"], false);
    let state = send(serde_json::json!({"command":"query_mesh","kind":"objects"}));
    assert_eq!(state["result"]["items"][0]["origin"], serde_json::json!([2.0,0.0,0.0]));
    assert!(state.get("turn_handoff").is_none());
    assert_eq!(send(serde_json::json!({"command":"undo"}))["ok"], true);
    let state = send(serde_json::json!({"command":"query_mesh","kind":"objects"}));
    assert_eq!(state["result"]["items"][0]["origin"], serde_json::json!([0.0,0.0,0.0]));
    let selected = send(serde_json::json!({"command":"select","vertices":[1]}));
    assert_eq!(selected["ok"], true);
    assert!(selected.get("turn_handoff").is_none());
}

#[test]
fn empty_editor_accepts_first_object_and_persists_last_object_deletion() {
    let (mut server, port) = start_server_at(false, None, false);
    let send = |input| reply(&invoke(port, &[], input));
    let initial = send(r#"{"command":"inspect"}"#);
    assert_eq!(initial["result"]["counts"]["objects"], 0);
    assert!(initial.get("trace").is_none());
    let capture = send(r#"{"command":"capture","width":64,"height":64}"#);
    assert_eq!(capture["ok"], true);
    let record = capture["trace"]["record"].as_str().unwrap();
    let (status, event) = get_json(port, record);
    assert_eq!(status, 200);
    assert_eq!(event["input"]["command"], "capture");
    let session = capture["trace"]["session"].as_str().unwrap();
    let snapshot = event["summary"]["snapshot"].as_u64().unwrap();
    assert_eq!(get_json(port, &format!("/sessions/{session}/states/{snapshot}")).0, 200);
    let created = send(r#"{"command":"object_create_box","name":"Box","min":[0,0,0],"max":[1,1,1]}"#);
    assert_eq!(created["ok"], true);
    assert_eq!(send(r#"{"command":"object_instance","object":1,"name":"Copy"}"#)["ok"], true);
    assert_eq!(send(r#"{"command":"uv_project","mode":"box","masters_only":true}"#)["ok"], true);
    assert_eq!(send(r#"{"command":"inspect_uv"}"#)["result"]["missing_uv_faces"], 0);
    assert_eq!(send(r#"{"command":"object_delete","object":2}"#)["ok"], true);
    assert_eq!(send(r#"{"command":"object_delete","object":1}"#)["ok"], true);
    assert_eq!(send(r#"{"command":"undo"}"#)["ok"], true);
    assert_eq!(send(r#"{"command":"inspect"}"#)["result"]["counts"]["objects"], 1);
    assert_eq!(send(r#"{"command":"redo"}"#)["ok"], true);

    server.child.kill().unwrap();
    server.child.wait().unwrap();
    let reopened = atk_mesh::session::Session::open_workspace(server.workspace.clone()).unwrap();
    assert_eq!(reopened.state()["mesh"]["objects"], serde_json::json!({}));
    assert_eq!(reopened.state()["mesh"]["object_id_high_watermark"], 2);
}

#[test]
fn persistence_failure_reports_applied_revision_and_stops_batch() {
    let (server, port) = start_server_at(false, None, false);
    let project = server.workspace.join("mesh.toml");
    // A concurrent manifest change must block both saves.
    let mut original = std::fs::read(&project).unwrap();
    original.extend_from_slice(b"\n# externally edited\n");
    std::fs::write(&project,&original).unwrap();

    let output = invoke(port, &[], r#"{"command":"object_create_box","name":"First","min":[0,0,0],"max":[1,1,1]}"#);
    assert_eq!(output.status.code(), Some(1));
    let response = reply(&output);
    assert_eq!(response["ok"], true);
    assert!(response["recording_error"].is_string());
    assert_eq!(response["persistence"]["revision_changed_in_memory"], true);
    assert_eq!(response["persistence"]["project_saved"], false);
    assert_eq!(std::fs::read(&project).unwrap(), original);

    let output = invoke(port, &["--batch"], r#"[
        {"command":"object_create_box","name":"Second","min":[0,0,0],"max":[1,1,1]},
        {"command":"object_create_box","name":"Skipped","min":[0,0,0],"max":[1,1,1]}
    ]"#);
    assert_eq!(output.status.code(), Some(1));
    let response = reply(&output);
    assert_eq!(response["ok"], true);
    assert_eq!(response["persistence"]["project_saved"], false);
    let (_, state) = get_json(port, "/state");
    assert_eq!(state["result"]["revision"], response["persistence"]["revision"]);
    assert_eq!(state["result"]["mesh"]["objects"].as_object().unwrap().len(), 2);
    assert_eq!(std::fs::read(&project).unwrap(), original);
}

#[test]
fn timed_out_write_reports_the_id_sent_to_the_server() {
    let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let client = std::thread::spawn(move || invoke(port, &["--timeout", "1"], r#"{"command":"cube"}"#));
    let (stream, _) = listener.accept().unwrap();
    stream.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let mut reader = BufReader::new(stream);
    let mut length = 0;
    loop {
        let mut header = String::new();
        assert_ne!(reader.read_line(&mut header).unwrap(), 0);
        if header == "\r\n" {
            break;
        }
        if let Some(value) = header.strip_prefix("Content-Length: ") {
            length = value.trim().parse().unwrap();
        }
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body).unwrap();
    let request: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(request["method"], "tools/call");
    assert_eq!(request["params"]["name"], "cube");
    let id = request["params"]["arguments"]["cli_request_id"].as_str().unwrap();

    let result = client.join().unwrap();
    assert!(!result.status.success());
    let failure = reply(&result);
    assert_eq!(failure["ok"], false);
    assert!(failure["error"].as_str().unwrap().contains(id));
    let error = String::from_utf8(result.stderr).unwrap();
    assert!(error.contains("could not confirm the command outcome"));
    assert!(error.contains("Check the current workspace before retrying"));
    assert!(error.contains("If the editor was started with --debug"));
    assert!(error.contains(id));
}

#[test]
fn debug_replay_preserves_request_ids_and_requires_saved_snapshots() {
    let (server, port) = start_server_with_options(false, None, false, &["--debug"]);
    let output = invoke(port, &["--debug"], r#"{"command":"inspect"}"#);
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let response = reply(&output);
    let (_, event) = get_json(port, response["trace"]["record"].as_str().unwrap());
    let id = event["input"]["cli_request_id"].as_str().unwrap();

    let recordings = server.workspace.join("recordings");
    let recording = std::fs::read_dir(recordings).unwrap().next().unwrap().unwrap().path();
    let replay = |frame: &str| {
        Command::new(env!("CARGO_BIN_EXE_atk-mesh-cli"))
            .arg("--replay")
            .arg(&recording)
            .args(["--frame", frame])
            .output()
            .unwrap()
    };
    let timeline = std::fs::read_to_string(&recording).unwrap();
    let request: Value = serde_json::from_str(timeline.lines().nth(1).unwrap()).unwrap();
    assert_eq!(request["request"]["cli_request_id"], id);
    let saved = replay("1");
    assert!(saved.status.success());
    assert_eq!(reply(&saved)["revision"], 0);

    let mut file = std::fs::OpenOptions::new().append(true).open(&recording).unwrap();
    writeln!(file, r#"{{"type":"reply","sequence":2,"reply":{{"ok":false}},"state":null}}"#).unwrap();
    drop(file);
    let missing = replay("2");
    assert_eq!(missing.status.code(), Some(1));
    let failure = reply(&missing);
    assert_eq!(failure["ok"], false);
    assert_eq!(failure["error"], "Recording has no saved snapshot for frame 2");
}

#[test]
fn installed_binaries_support_project_workspaces_and_structured_failures() {
    let (server, port) = start_server(false);
    assert_eq!(get(port, "/").0, 404);
    assert_eq!(get(port, "/app.js").0, 404);

    let discovered = invoke(port, &[], r#"{"command":"help"}"#);
    assert!(discovered.status.success());
    assert_eq!(
        reply(&discovered)["result"]["tasks"]["model_geometry"][0],
        "reference-preparation"
    );
    let catalog = invoke(port, &[], r#"{"command":"help","all":true}"#);
    assert!(catalog.status.success());
    assert_eq!(
        reply(&catalog)["result"]["topics"]["batch-commands"],
        "Batch commands"
    );
    let guidance = invoke(port, &[], r#"{"command":"help","topic":"workflow"}"#);
    assert!(guidance.status.success());
    assert!(
        reply(&guidance)["result"]["text"]
            .as_str()
            .unwrap()
            .contains("query_resources")
    );

    let status = invoke(port, &[], r#"{"command":"query_resources"}"#);
    assert!(status.status.success());
    assert_eq!(reply(&status)["ok"], true);

    let batched = invoke(
        port,
        &["--batch"],
        r#"[{"command":"uv_project","mode":"box"},{"command":"vertex_color_gradient","start":[0,-1,0],"end":[0,1,0],"from":[1,0,0],"to":[0,0,1]},{"command":"inspect_uv"}]"#,
    );
    assert!(
        batched.status.success(),
        "{}",
        String::from_utf8_lossy(&batched.stderr)
    );
    let replies: Vec<Value> = String::from_utf8(batched.stdout)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(replies.len(), 3);
    assert_eq!(replies[2]["result"]["missing_uv_faces"], 0);
    let failed_batch = invoke(
        port,
        &["--batch"],
        r#"[{"command":"uv_clear"},{"command":"uv_project","mode":"invalid"},{"command":"uv_project","mode":"box"}]"#,
    );
    assert!(!failed_batch.status.success());
    let replies: Vec<Value> = String::from_utf8(failed_batch.stdout)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(replies.len(), 2);
    assert_eq!(replies[0]["ok"], true);
    assert_eq!(replies[1]["ok"], false);
    let queried = invoke(port, &[], r#"{"command":"inspect_uv"}"#);
    assert_eq!(reply(&queried)["result"]["missing_uv_faces"], 6);
    let invalid_batch = invoke(
        port,
        &["--batch"],
        r#"[{"command":"uv_project","mode":"box"},{}]"#,
    );
    assert!(!invalid_batch.status.success());
    assert_eq!(reply(&invalid_batch)["ok"], false);

    let input = r#"[{"command":"uv_project","mode":"box"},{}]"#;
    let mut connection = TcpStream::connect(("127.0.0.1", port)).unwrap();
    write!(
        connection,
        "POST /command HTTP/1.0\r\nContent-Length: {}\r\n\r\n{input}",
        input.len()
    )
    .unwrap();
    let mut response = String::new();
    connection.read_to_string(&mut response).unwrap();
    let (headers, body) = response.split_once("\r\n\r\n").unwrap();
    assert!(headers.starts_with("HTTP/1.0 400 "));
    let rejected: Value = serde_json::from_str(body).unwrap();
    assert_eq!(rejected["ok"], false);
    assert_eq!(rejected["failed_command"], 2);
    assert_eq!(rejected["replies"], serde_json::json!([]));

    let queried = invoke(port, &[], r#"{"command":"inspect_uv"}"#);
    assert_eq!(reply(&queried)["result"]["missing_uv_faces"], 6);

    let input = server.workspace.join("inspect.json");
    std::fs::write(
        &input,
        "\u{feff}{\"command\":\"query_mesh\",\"kind\":\"objects\"}",
    )
    .unwrap();
    let inspected = invoke(port, &["--input", input.to_str().unwrap()], "");
    assert!(inspected.status.success());
    assert_eq!(reply(&inspected)["ok"], true);

    let destination = server.workspace.join("saved.json");
    let saved = invoke(
        port,
        &[r#"{"command":"save"}"#, destination.to_str().unwrap()],
        "",
    );
    assert!(saved.status.success());
    assert!(reply(&saved)["written"]["bytes"].as_u64().unwrap() > 0);
    let project: Value = serde_json::from_slice(&std::fs::read(&destination).unwrap()).unwrap();
    assert!(project["mesh"].is_object());

    let capture = server.workspace.join("capture.png");
    let captured = invoke(
        port,
        &["-", "--output", capture.to_str().unwrap()],
        r#"{"command":"capture","width":160,"height":120}"#,
    );
    assert!(
        captured.status.success(),
        "{}",
        String::from_utf8_lossy(&captured.stderr)
    );
    assert!(
        std::fs::read(capture)
            .unwrap()
            .starts_with(b"\x89PNG\r\n\x1a\n")
    );
    let layout = server.workspace.join("uv.svg");
    let captured = invoke(
        port,
        &["--output", layout.to_str().unwrap()],
        r#"{"command":"capture_uv","size":64}"#,
    );
    assert!(captured.status.success());
    assert!(std::fs::read_to_string(layout).unwrap().starts_with("<svg"));
    let texture = invoke(
        port,
        &[],
        r#"{"command":"texture_define","name":"red","width":1,"height":1,"rgba_base64":"/wAA/w=="}"#,
    );
    assert!(texture.status.success());
    let output = server.workspace.join("texture.png");
    let exported = invoke(
        port,
        &["--output", output.to_str().unwrap()],
        r#"{"command":"texture_export","texture":"red"}"#,
    );
    assert!(exported.status.success());
    assert!(
        std::fs::read(output)
            .unwrap()
            .starts_with(b"\x89PNG\r\n\x1a\n")
    );

    let failed = invoke(
        port,
        &["--output", destination.to_str().unwrap()],
        r#"{"command":"export","format":"unknown"}"#,
    );
    assert!(!failed.status.success());
    assert_eq!(reply(&failed)["ok"], false);
    assert!(reply(&failed)["error"].is_string());
    let unchanged: Value = serde_json::from_slice(&std::fs::read(destination).unwrap()).unwrap();
    assert_eq!(unchanged, project);

    for input in ["", "[]", "null", r#"{"command":2}"#] {
        let invalid = invoke(port, &[], input);
        assert!(!invalid.status.success());
        assert_eq!(reply(&invalid)["ok"], false);
    }

    let edited = invoke(port, &[], r#"{"command":"select","vertices":[1]}"#);
    assert!(edited.status.success());
    let moved = invoke(port, &[], r#"{"command":"move","value":[0,0.1,0]}"#);
    assert!(moved.status.success());
    let persisted: Value =
        serde_json::from_slice(&atk_mesh::mesh_tree::storage::source(&server.workspace).unwrap().into_bytes())
            .unwrap();
    assert_ne!(persisted["mesh"], project["mesh"]);
}

#[test]
fn project_viewer_reads_current_revisions_from_independent_editors() {
    let (viewer, viewer_port) = start_server(true);
    let (status, page) = get(viewer_port, "/");
    assert_eq!(status, 200);
    assert!(page.contains("workspace-picker"));
    assert_eq!(get(viewer_port, "/app.js").0, 200);
    let first = ".mesh/Left & Café";
    let second = "models/right";
    let first_query = "?workspace=.mesh%2FLeft+%26+Caf%C3%A9";
    let second_query = "?workspace=models%2Fright";

    let source = atk_mesh::Document::default()
        .execute(serde_json::json!({"command":"save"}))
        .unwrap();
    let first_path = viewer.workspace.join(first);
    std::fs::create_dir_all(&first_path).unwrap();
    let source = serde_json::to_vec(&source).unwrap();
    std::fs::write(first_path.join("project.json"), &source).unwrap();
    std::fs::create_dir(viewer.workspace.join("other")).unwrap();
    std::fs::write(viewer.workspace.join("other/project.json"), "{}").unwrap();

    let list = invoke(viewer_port, &["--list-workspaces"], "");
    assert!(list.status.success());
    assert_eq!(
        reply(&list)["result"]["workspaces"],
        serde_json::json!([{"path":first}])
    );
    let first_state_path = format!("/state{first_query}");
    let (status, headers, saved) = get_with_headers(viewer_port, &first_state_path, "");
    assert_eq!(status, 200);
    let etag = headers
        .lines()
        .find_map(|line| line.strip_prefix("ETag: "))
        .unwrap();
    let (status, metadata) = get_json(viewer_port, &format!("/state/meta{first_query}"));
    assert_eq!(status, 200);
    assert_eq!(metadata, serde_json::json!({"ok":true,"result":{"tag":etag}}));
    let revalidate = format!("If-None-Match: {etag}\r\n");
    let (status, _, unchanged) = get_with_headers(viewer_port, &first_state_path, &revalidate);
    assert_eq!(status, 304);
    assert!(unchanged.is_empty());
    let saved: Value = serde_json::from_str(&saved).unwrap();
    assert!(saved["result"]["revision"].is_null());
    let (_, listing) = get_json(viewer_port, &format!("/sessions{first_query}"));
    assert_eq!(listing["sessions"], serde_json::json!([]));
    assert!(!first_path.join("sessions").exists());
    assert_eq!(
        std::fs::read(first_path.join("project.json")).unwrap(),
        source
    );

    let rejected = invoke(viewer_port, &[], r#"{"command":"move","value":[0,1,0]}"#);
    assert!(!rejected.status.success());
    assert!(
        reply(&rejected)["error"]
            .as_str()
            .unwrap()
            .contains("read-only")
    );
    assert_eq!(
        get_json(viewer_port, "/state?workspace=..%2Foutside").0,
        400
    );

    let (mut first_editor, first_port) =
        start_server_with_options(false, Some(first_path.clone()), false, &["--debug"]);
    let second_path = viewer.workspace.join(second);
    let (_second_editor, second_port) = start_server_at(false, Some(second_path.clone()), true);
    let lock = std::fs::File::options()
        .read(true)
        .write(true)
        .open(first_path.join(".mesh-editor.lock"))
        .unwrap();
    assert!(lock.try_lock().is_err());

    let (edited, other) = std::thread::scope(|thread| {
        let other = thread.spawn(|| {
            invoke(
                second_port,
                &["--batch"],
                r#"[{"command":"select","vertices":[1]},{"command":"move","value":[0,-1,0]}]"#,
            )
        });
        let edited = invoke(
            first_port,
            &["--batch"],
            r#"[{"command":"select","vertices":[1]},{"command":"move","value":[0,1,0]}]"#,
        );
        (edited, other.join().unwrap())
    });
    assert!(
        edited.status.success(),
        "{}",
        String::from_utf8_lossy(&edited.stderr)
    );
    assert!(other.status.success());
    assert!(!second_path.join("sessions").exists());
    let lines = String::from_utf8(edited.stdout).unwrap();
    let last: Value = serde_json::from_str(lines.lines().last().unwrap()).unwrap();
    let record = last["trace"]["record"].as_str().unwrap();
    let (status, event) = get_json(viewer_port, &format!("{record}{first_query}"));
    assert_eq!(status, 200);
    assert_eq!(event["input"]["command"], "move");
    assert_eq!(
        get_json(viewer_port, &format!("{record}{second_query}")).0,
        404
    );

    let (status, headers, first_state) =
        get_with_headers(viewer_port, &first_state_path, &revalidate);
    assert_eq!(status, 200);
    assert!(
        headers
            .lines()
            .all(|line| line.strip_prefix("ETag: ") != Some(etag))
    );
    let first_state: Value = serde_json::from_str(&first_state).unwrap();
    let (_, second_state) = get_json(viewer_port, &format!("/state{second_query}"));
    assert_eq!(
        first_state["result"]["revision"],
        last["result"]["revision"]
    );
    let original_y = saved["result"]["mesh"]["vertices"]["1"][1]
        .as_f64()
        .unwrap();
    assert_eq!(
        first_state["result"]["mesh"]["vertices"]["1"][1],
        original_y + 1.0
    );
    assert_eq!(
        second_state["result"]["mesh"]["vertices"]["1"][1],
        original_y - 1.0
    );

    first_editor.child.kill().unwrap();
    first_editor.child.wait().unwrap();
    assert_eq!(
        get_json(viewer_port, &format!("/state{first_query}")).1,
        first_state
    );
    assert_eq!(
        get_json(viewer_port, &format!("{record}{first_query}")).1,
        event
    );
}

#[test]
fn help_version_and_invalid_options_do_not_need_a_server() {
    for binary in [
        env!("CARGO_BIN_EXE_atk-mesh-cli"),
        env!("CARGO_BIN_EXE_atk-mesh"),
    ] {
        for flag in ["--help", "--version"] {
            let output = Command::new(binary)
                .env("MESH_PORT", "invalid")
                .arg(flag)
                .output()
                .unwrap();
            assert!(output.status.success());
            assert!(!output.stdout.is_empty());
            if flag == "--help" {
                let help = String::from_utf8(output.stdout).unwrap();
                assert!(help.contains("command\":\"help"));
                assert!(help.contains("workflow"));
                if binary == env!("CARGO_BIN_EXE_atk-mesh") {
                    assert!(help.contains("--headless"));
                }
            }
        }

        for arguments in [
            vec!["--unknown"],
            vec!["--port"],
            vec!["--port", "0"],
            vec!["--port", "70000"],
            vec!["--port", "7878", "--port", "7879"],
        ] {
            if binary == env!("CARGO_BIN_EXE_atk-mesh") && arguments == ["--port", "0"] {
                continue;
            }
            let output = Command::new(binary)
                .args(arguments)
                .stdin(Stdio::null())
                .output()
                .unwrap();
            assert!(!output.status.success());
            assert!(!output.stderr.is_empty());
        }
    }

    let extra = invoke(1, &["{}", "one", "two"], "");
    assert!(!extra.status.success());
    let duplicate = invoke(1, &["{}", "one", "--output", "two"], "");
    assert!(!duplicate.status.success());
}

#[test]
fn summary_accepts_polygon_placement_and_bulk_uv() {
    let (_server, port) = start_server_at(false, None, false);
    let batch = r#"{"command":"batch","summary":true,"save_once":true,"commands":[
        {"command":"extrude_polygon","name":"Panel","points":[[0,0],[2,0],[2,1],[0,1]],"depth":1},
        {"command":"object_move","object":1,"value":[3,0,0]},
        {"command":"uv_project","objects":[1],"mode":"box"}
    ]}"#;
    let result = reply(&invoke(port, &[], batch));
    assert_eq!(result["completed"], 3, "{result}");
    assert_eq!(result["result"]["revision"], 3);
    assert!(result.get("replies").is_none());
}

#[test]
fn compact_mesh_discovery_and_automatic_preview_summary() {
    use serde_json::json;
    let (_server, port) = start_server_at(false, None, false);
    let call = |name: &str, arguments: Value| {
        let request = json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":name,"arguments":arguments}});
        let out = invoke(port, &["--mcp", "--compact"], &request.to_string());
        let response: Value = serde_json::from_slice(&out.stdout).unwrap();
        response["result"].clone()
    };
    for (search, command) in [("import GLB with vertex colors", "import_glb"), ("import native workspace panel", "import_mesh")] {
        let response = call("mesh_schema", json!({"search":search}));
        let signature = &response["structuredContent"]["result"][command];
        assert!(signature["parameters"].is_array(), "{response}");
    }
    let cut = call("mesh_schema", json!({"command":"object_separate_faces"}));
    let panel = &cut["structuredContent"]["result"]["inputSchema"]["properties"]["panel"]["properties"];
    for key in ["thickness", "inset", "returns", "floor", "trim", "attach"] {
        assert!(panel["fit"]["properties"][key].is_object(), "{key}");
    }
    let extrusion = call("mesh_schema", json!({"command":"extrude_polygon"}));
    let variants = &extrusion["structuredContent"]["result"]["inputSchema"]["properties"]["pressing"]["oneOf"];
    assert_eq!(variants[0]["properties"]["side"]["default"], "both");
    assert_eq!(variants[1]["items"], variants[0]);
    let instances = call("mesh_schema", json!({"command":"object_instance"}));
    let array = &instances["structuredContent"]["result"]["inputSchema"]["properties"]["array"];
    for key in ["count", "step", "axis", "pivot", "members"] {
        assert!(array["properties"][key].is_object(), "{key}");
    }
    let revolve = call("mesh_schema", json!({"command":"revolve"}));
    let props = &revolve["structuredContent"]["result"]["inputSchema"]["properties"];
    assert_eq!(props["mode"]["enum"], json!(["append", "replace_region"]));
    assert_eq!(props["region"]["type"], "string");
    let intent = "rounded box cylinder primitives";
    let help = call("help", json!({"intent":intent}));
    let search = call("mesh_schema", json!({"search":intent}));
    let signatures = &help["structuredContent"]["result"]["signatures"];
    assert_eq!(signatures, &search["structuredContent"]["result"]);
    for key in ["mold_panel", "extrude_polygon", "revolve", "object_create_box", "sweep"] {
        assert!(signatures[key]["usage"].is_string(), "{help}");
    }
    let exact = call("mesh_schema", json!({"search":"select box"}));
    assert_eq!(exact["structuredContent"]["result"].as_object().unwrap().len(), 1);
    assert!(exact["structuredContent"]["result"]["select_box"]["parameters"].is_array());

    let mut edit = json!({"commands":[
        {"command":"mold_panel","name":"Body","depth":1,"size":[4,3],"radius":0.5},
        {"command":"object_move","object":1,"value":[0,1,0]}
    ],"view":{"width":128,"height":128}});
    for save_once in [false, true] {
        edit["save_once"] = json!(save_once);
        let response = call("mesh_edit", edit.clone());
        let reply = &response["structuredContent"];
        assert_eq!(reply["completed"], 2, "{reply}");
        assert!(reply.get("replies").is_none());
        assert_eq!(reply["preview"]["image_content_index"], 1);
        assert_eq!(response["content"][1]["mimeType"], "image/png");
        assert_eq!(reply["result"]["validation"]["boundary_edges"], 0);
        edit["commands"][0] = edit["commands"][1].clone();
    }
    edit["view"]["response"] = json!("full");
    let full = call("mesh_edit", edit.clone());
    assert_eq!(full["structuredContent"]["replies"].as_array().unwrap().len(), 4);
    edit["view"] = json!({"mode":"invalid_mode"});
    let failed = call("mesh_edit", edit);
    assert_eq!(failed["structuredContent"]["failed_stage"], "capture");
    assert_eq!(failed["structuredContent"]["edits_applied"], true);
    assert_eq!(failed["structuredContent"]["result"]["revision"], 8);
}

#[test]
fn compact_revolve_paints_native_targets_and_frames_visible_geometry() {
    use serde_json::json;
    let (_server, port) = start_server_at(false, None, false);
    let call = |name: &str, arguments: Value| {
        let request = json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":name,"arguments":arguments}});
        let out = invoke(port, &["--mcp", "--compact"], &request.to_string());
        let response: Value = serde_json::from_slice(&out.stdout).unwrap();
        response["result"].clone()
    };
    let help = call("help", json!({"intent":"revolve a profile and paint colors"}));
    let guide = &help["structuredContent"]["result"];
    assert!(guide["signatures"]["vertex_color_set"]["usage"].is_string());
    assert_eq!(guide["example"]["commands"][0]["command"], "revolve");
    let malformed = call("mesh_edit", json!({"commands":[{"command":"revolve {}"}]}));
    assert!(malformed["structuredContent"]["error"].as_str().unwrap().contains("name only"));
    let schema = call("mesh_schema", json!({"names":["revolve","vertex_color_set"]}));
    let signatures = &schema["structuredContent"]["result"];
    assert!(signatures["revolve"]["usage"].as_str().unwrap().contains("counterclockwise"));
    assert!(signatures["vertex_color_set"]["usage"].as_str().unwrap().contains("rings.1"));
    let edit = call("mesh_edit", json!({"commands":[
        {"command":"revolve","as":"body","name":"OffsetBody","center":[25,0,0],"segments":8,"profile":[[0,0],[1,0],[1,2],[0,2]]},
        {"command":"vertex_color_set","object":{"ref":"body.object"},"color":[1,0,0]},
        {"command":"vertex_color_set","ranges":[{"ref":"body.rings.1"}],"color":[0,1,0]}
    ],"view":{"width":160,"height":160,"yaw":0,"pitch":0,"response":"full"}}));
    let reply = &edit["structuredContent"];
    assert_eq!(reply["ok"], true, "{reply}");
    let steps = &reply["replies"];
    assert_eq!(reply["spatial"]["complete"], true, "{reply}");
    assert_eq!(reply["spatial"]["finding_count"], 0);
    assert_eq!(reply["spatial"]["status"], "clear");
    assert_eq!(reply["spatial"]["revision"], steps[4]["result"]["revision"]);
    assert_eq!(steps[1]["result"]["operation"]["painted_vertices"], 18);
    assert_eq!(steps[2]["result"]["operation"]["painted_vertices"], 8);
    let preview = &steps[4]["result"];
    assert_eq!(preview["mode"], "vertex_colors");
    assert_eq!(preview["camera"]["center"][0].as_f64(), Some(25.0));
    assert_eq!(edit["content"][1]["mimeType"], "image/png");
    let capture = call("capture", json!({"response":"compact","width":160,"height":160,"zoom":55,"center":[25,1,0]}));
    assert_eq!(capture["content"][1]["mimeType"], "image/png");
    assert_eq!(capture["structuredContent"]["result"]["camera"]["zoom"].as_f64(), Some(55.0));
    let selected = call("mesh_edit", json!({"commands":[
        {"command":"select","vertices":[1,2]},
        {"command":"vertex_color_set","selection":true,"color":[0,0,1]}
    ],"view":{"response":"full","mode":"shaded","fit":false,"width":160,"height":160}}));
    let steps = &selected["structuredContent"]["replies"];
    assert_eq!(steps[1]["result"]["operation"]["painted_vertices"], 2);
    assert_eq!(steps[3]["result"]["mode"], "shaded");
    assert_eq!(steps[3]["result"]["camera"]["center"][0].as_f64(), Some(0.0));
    let example = call("mesh_edit", guide["example"].clone());
    assert_eq!(example["structuredContent"]["ok"], true, "{example}");
    assert_eq!(example["structuredContent"]["spatial"]["finding_count"], 0);
    let overlap = call("mesh_edit", json!({"save_once":true,"commands":[
        {"command":"object_create_box","name":"A","min":[5,0,0],"max":[7,2,2]},
        {"command":"object_create_box","name":"B","min":[6,1,1],"max":[8,3,3]}
    ]}));
    let summary = &overlap["structuredContent"];
    assert_eq!(summary["spatial"]["complete"], true, "{summary}");
    assert!(summary["spatial"]["finding_count"].as_u64().unwrap() > 0);
    assert_eq!(summary["spatial"]["revision"], summary["result"]["revision"]);
    assert!(summary["spatial"]["advice"].is_string());
    assert_eq!(summary["spatial"]["status"], "needs_repair");
    let large = call("mesh_edit", json!({"commands":[
        {"command":"revolve","name":"Large","segments":512,"profile":[[0,0],[1,0],[1,1],[0.9,2],[0.8,3],[0,3]]}
    ],"view":{"width":128,"height":128}}));
    let spatial = &large["structuredContent"]["spatial"];
    assert_eq!(spatial["complete"], false, "{large}");
    assert!(spatial["skipped"].is_string());
    assert_eq!(spatial["status"], "unchecked");
    for ranges in [json!([]), json!([{"first_vertex":1,"count":4097}]), json!([{"first_vertex":u64::MAX,"count":2}]), json!([{"first_vertex":1,"count":2},{"first_vertex":2,"count":1}])] {
        let failed = call("batch", json!({"commands":[{"command":"vertex_color_set","ranges":ranges,"color":[0,0,1]}]}));
        assert_eq!(failed["structuredContent"]["ok"], false);
    }
}
#[test]
fn viewer_and_editor_share_authoritative_patch_files() {
    use atk_mesh::{mesh_tree::storage, session::Session};
    use std::fs;

    let (server, port) = start_server(true);
    let path = server.workspace.join("native");
    Session::create_tree(&path, &atk_mesh::Document::default()).unwrap();
    let legacy = server.workspace.join("legacy");
    common::write_cube_project(&legacy);
    let list = reply(&invoke(port, &["--list-workspaces"], ""));
    assert_eq!(
        list["result"]["workspaces"],
        serde_json::json!([{"path":"legacy"},{"path":"native"}])
    );
    assert!(!path.join("project.json").exists());
    let url = "/viewer-project.json?workspace=native";
    let (status, initial) = get_json(port, url);
    assert_eq!(status, 200, "{initial}");
    let mesh = &initial["mesh"];
    let obj = mesh["objects"].as_object().unwrap().keys().next().unwrap();
    let manifest: toml::Table =
        toml::from_str(&fs::read_to_string(path.join("mesh.toml")).unwrap()).unwrap();
    let dir = path.join(format!("tree-{}", manifest["generation"].as_str().unwrap()));
    let verts = dir.join(format!("objects/{obj}/patches/000000/vertices.tsv"));
    let original = fs::read_to_string(&verts).unwrap();
    let row = original.lines().nth(1).unwrap();
    let mut fields: Vec<_> = row.split('\t').collect();
    fields[1] = "0.375";
    let tag = storage::tag(&path).unwrap();
    fs::write(&verts, original.replacen(row, &fields.join("\t"), 1)).unwrap();
    assert_ne!(tag, storage::tag(&path).unwrap());
    assert_eq!(
        get_json(port, url).1["mesh"]["vertices"][fields[0]][0],
        0.375
    );
    fs::write(&verts, &original).unwrap();
    let mut session = Session::open_editor(path.clone(), false, false).unwrap();
    let response=session.execute(serde_json::json!({"command":"object_rename","object":obj.parse::<u64>().unwrap(),"name":"Updated"}));
    assert_eq!(response["ok"], true, "{response}");
    assert_eq!(
        get_json(port, "/state?workspace=native").1["result"]["mesh"]["objects"][obj]["name"],
        "Updated"
    );
    assert!(!path.join("project.json").exists());
    fs::write(path.join("project.json"), "invalid fallback").unwrap();
    assert_eq!(get_json(port, url).0, 200);
    fs::write(path.join("mesh.toml"), "invalid manifest").unwrap();
    assert_eq!(get_json(port, url).0, 400);
    assert!(storage::open(&path).is_err());
    assert_eq!(
        get_json(port, "/viewer-project.json?workspace=legacy").0,
        200
    );
    assert!(!legacy.join("mesh.toml").exists());
}
