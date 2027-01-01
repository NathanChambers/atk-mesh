mod common;

use atk_mesh::{base64, session::Session};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        let sequence = NEXT.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("mesh-import-{}-{sequence}", std::process::id()));
        std::fs::create_dir(&path).unwrap();
        let fixture = Self(path);
        common::write_cube_project(&fixture.0.join("assembly"));
        common::write_cube_project(&fixture.0.join("assembly/parts/pack"));
        fixture
    }

    fn destination(&self) -> Session {
        Session::open_workspace(self.0.join("assembly")).unwrap()
    }

    fn source(&self) -> Session {
        Session::open_workspace(self.0.join("assembly/parts/pack")).unwrap()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn execute(session: &mut Session, request: Value) -> Value {
    let reply = session.execute(request);
    assert_eq!(reply["ok"], true, "{reply}");
    assert!(reply["recording_error"].is_null(), "{reply}");
    reply
}

#[test]
fn selected_parts_keep_materials_and_editable_links_after_reopen() {
    let fixture = Fixture::new();
    let mut source = fixture.source();
    let pixels = base64::encode(&[172, 119, 68, 255]);
    let roughness = base64::encode(&[190, 190, 190, 255]);
    for request in [
        json!({"command":"object_rename","object":1,"name":"Pad"}),
        json!({"command":"uv_set","faces":[2],"values":[
            {"vertex":5,"uv":[0.25,0.5]},{"vertex":6,"uv":[1,0]},
            {"vertex":7,"uv":[1,1]},{"vertex":8,"uv":[0,1]}
        ]}),
        json!({"command":"texture_define","name":"Sand","width":1,"height":1,
            "rgba_base64":pixels,"maps":{"roughness":roughness}}),
        json!({"command":"texture_assign","faces":[2],"texture":"Sand"}),
        json!({"command":"vertex_color_set","vertices":[5],"color":[0.5,1,1]}),
        json!({"command":"vertex_color_space","objects":[1],"space":"linear"}),
        json!({"command":"object_instance","object":1,"name":"Spare","value":[4,0,0]}),
        json!({"command":"object_create_box","name":"Omitted","min":[8,0,0],"max":[9,1,1]}),
    ] {
        execute(&mut source, request);
    }
    let source_revision = source.revision();
    let source_state = source.state();
    drop(source);

    let mut destination = fixture.destination();
    let before = destination.state();
    let reply = execute(
        &mut destination,
        json!({
            "command":"import_mesh","path":"parts/pack","name":"Gear",
            "source_revision":source_revision,"objects":[1,2],"scale":0.5,"value":[1,0,0],"response":"full"
        }),
    );
    let operation = &reply["result"]["operation"];
    assert_eq!(operation["source_revision"], source_revision);
    let ids = operation["objects"].as_array().unwrap();
    assert_eq!(ids.len(), 2);
    let collection = operation["collection"].as_u64().unwrap().to_string();
    let imported = destination.state();
    let mesh = &imported["mesh"];
    assert_eq!(mesh["collections"][&collection]["name"], "Gear");
    assert_eq!(
        mesh["collections"][&collection]["objects"],
        operation["objects"]
    );
    assert_eq!(mesh["objects"].as_object().unwrap().len(), 3);
    assert_eq!(mesh["objects"]["1"], before["mesh"]["objects"]["1"]);

    let master = ids[0].as_u64().unwrap();
    let follower = ids[1].as_u64().unwrap();
    let pad = &mesh["objects"][master.to_string()];
    let spare = &mesh["objects"][follower.to_string()];
    assert_eq!(pad["name"], "Gear Pad");
    assert_eq!(spare["name"], "Gear Spare");
    assert_eq!(pad["vertex_color_space"], "linear");
    assert_eq!(spare["vertex_color_space"], "linear");
    assert_eq!(pad["origin"], json!([1.0, 0.0, 0.0]));
    assert_eq!(spare["origin"], json!([3.0, 0.0, 0.0]));
    let link = &spare["instance"];
    assert_eq!(link["master"], master);

    let vertex_map = link["vertices"].as_object().unwrap();
    let face_map = link["faces"].as_object().unwrap();
    let (vertex, copy_vertex) = vertex_map
        .iter()
        .find(|(id, _)| !mesh["vertex_colors"][*id].is_null())
        .unwrap();
    let (face, copy_face) = face_map
        .iter()
        .find(|(id, _)| !mesh["face_textures"][*id].is_null())
        .unwrap();
    let source_x = source_state["mesh"]["vertices"]["5"][0].as_f64().unwrap();
    assert_eq!(mesh["vertices"][vertex][0], source_x * 0.5 + 1.0);
    assert_eq!(
        mesh["vertices"][copy_vertex.to_string()][0],
        source_x * 0.5 + 3.0
    );

    let texture = mesh["face_textures"][face].as_str().unwrap();
    assert_eq!(mesh["textures"][texture]["rgba_base64"], pixels);
    assert_eq!(mesh["textures"][texture]["maps"]["roughness"], roughness);
    assert_eq!(mesh["face_textures"][copy_face.to_string()], texture);
    assert_eq!(mesh["vertex_colors"][vertex], json!([0.5, 1.0, 1.0]));
    assert_eq!(
        mesh["vertex_colors"][copy_vertex.to_string()],
        json!([0.5, 1.0, 1.0])
    );
    assert_eq!(mesh["uvs"][face][vertex], json!([0.25, 0.5]));
    assert_eq!(
        mesh["uvs"][copy_face.to_string()][copy_vertex.to_string()],
        json!([0.25, 0.5])
    );
    drop(destination);

    let mut reopened = fixture.destination();
    assert_eq!(reopened.state()["mesh"], *mesh);
    let vertex_id = vertex.parse::<u64>().unwrap();
    let edit = json!({"command":"move_vertices","object":master,"offsets":[{"vertex":vertex_id,"delta":[0,0.25,0]}]});
    execute(&mut reopened, edit);
    let edited = reopened.state();
    for id in [vertex.to_string(), copy_vertex.to_string()] {
        let y = mesh["vertices"][&id][1].as_f64().unwrap();
        assert_eq!(edited["mesh"]["vertices"][&id][1], y + 0.25);
    }
    let original = fixture.source();
    assert_eq!(original.revision(), source_revision);
    assert_eq!(original.state()["mesh"], source_state["mesh"]);
}

#[test]
fn invalid_sources_and_incomplete_links_leave_the_destination_unchanged() {
    let fixture = Fixture::new();
    let mut source = fixture.source();
    execute(
        &mut source,
        json!({"command":"object_rename","object":1,"name":"Pad"}),
    );
    let stale = source.revision();
    execute(
        &mut source,
        json!({"command":"object_instance","object":1,"name":"Spare","value":[4,0,0]}),
    );
    drop(source);

    let outside = fixture.0.join("outside");
    common::write_cube_project(&outside);
    drop(Session::open_workspace(outside).unwrap());
    let mut destination = fixture.destination();
    let before = destination.state();
    for request in [
        json!({"command":"import_mesh","path":".","name":"Gear"}),
        json!({"command":"import_mesh","path":"parts/pack","name":"Gear","objects":[]}),
        json!({"command":"import_mesh","path":"parts/pack","name":"Gear","objects":[999]}),
        json!({"command":"import_mesh","path":"../outside","name":"Gear"}),
        json!({"command":"import_mesh","path":"parts/pack","name":"Gear","source_revision":stale}),
        json!({"command":"import_mesh","path":"parts/pack","name":"Gear","objects":[2]}),
        json!({"command":"import_mesh","path":"parts/pack","name":"Gear","scale":0}),
    ] {
        let reply = destination.execute(request);
        assert_eq!(reply["ok"], false, "{reply}");
        assert_eq!(destination.state(), before);
    }

    let import = json!({"command":"import_mesh","path":"parts/pack","name":"Gear"});
    execute(&mut destination, import.clone());
    let appended = destination.state();
    assert_eq!(appended["mesh"]["objects"].as_object().unwrap().len(), 3);
    let collision = destination.execute(import);
    assert_eq!(collision["ok"], false, "{collision}");
    assert_eq!(destination.state(), appended);
    execute(&mut destination, json!({"command":"undo"}));
    assert_eq!(destination.state()["mesh"], before["mesh"]);
}
#[test]
fn managed_import_attaches_to_the_destination_rig_without_replacing_it() {
    let fixture = Fixture::new();
    let siblings = fixture.0.join(".mesh/workspaces");
    let gear = siblings.join("pack");
    let actor = siblings.join("actor");
    common::write_cube_project(&gear);
    common::write_cube_project(&actor);
    let mut source = Session::open_workspace(gear).unwrap();
    execute(
        &mut source,
        json!({"command":"collection_create","name":"Pockets","objects":[1]}),
    );
    execute(
        &mut source,
        json!({"command":"rig_set","rig":{"bones":[{"name":"Source","position":[0,0,0]}]}}),
    );
    let revision = source.revision();
    drop(source);

    let mut destination = Session::open_workspace(actor.clone()).unwrap();
    execute(
        &mut destination,
        json!({"command":"rig_set","rig":{"bones":[{"name":"Chest","position":[0,1,0]}]}}),
    );
    let before = destination.state();
    for request in [
        json!({"command":"import_mesh","name":"Kit","session":"pack"}),
        json!({"command":"import_mesh","name":"Kit","session":"pack","bone":"Missing"}),
        json!({"command":"import_mesh","name":"Kit","session":"actor","bone":"Chest"}),
        json!({"command":"import_mesh","name":"Kit","session":"../pack","bone":"Chest"}),
        json!({"command":"import_mesh","name":"Kit","session":"pack","path":"copy","bone":"Chest"}),
        json!({"command":"import_mesh","name":"Kit","session":"pack","revision":destination.revision()+1,"bone":"Chest"}),
    ] {
        let reply = destination.execute(request);
        assert_eq!(reply["ok"], false, "{reply}");
        assert_eq!(destination.state(), before);
    }
    let reply = execute(
        &mut destination,
        json!({
            "command":"import_mesh","name":"Kit","session":"pack","source_revision":revision,"bone":"Chest","response":"full"
        }),
    );
    let result = &reply["result"]["operation"];
    assert_eq!(result["source_revision"], revision);
    assert_eq!(result["object_map"]["1"], 2);
    let state = destination.state();
    let mesh = &state["mesh"];
    assert_eq!(mesh["rig"]["bones"], before["mesh"]["rig"]["bones"]);
    let pocket = result["collection_map"]["1"].as_u64().unwrap().to_string();
    assert_eq!(mesh["collections"][&pocket]["objects"], json!([2]));
    assert_eq!(mesh["primary_collections"]["2"].to_string(), pocket);
    assert_eq!(mesh["rig"]["weights"].as_object().unwrap().len(), 8);
    for vertex in 9..=16 {
        assert_eq!(
            mesh["rig"]["weights"][vertex.to_string()],
            json!([{"bone":"Chest","weight":1.0}])
        );
    }
    drop(destination);
    let reopened = Session::open_workspace(actor).unwrap();
    assert_eq!(reopened.state()["mesh"], *mesh);
}

#[test]
fn managed_session_with_spaces_can_bind_multiple_objects() {
    let fixture = Fixture::new();
    let siblings = fixture.0.join(".mesh/workspaces");
    let gear = siblings.join("Pack v1.2");
    let actor = siblings.join("actor");
    common::write_cube_project(&gear);
    common::write_cube_project(&actor);
    let mut source = Session::open_workspace(gear).unwrap();
    execute(
        &mut source,
        json!({"command":"object_instance","object":1,"name":"Spare","value":[4,0,0]}),
    );
    drop(source);
    let mut destination = Session::open_workspace(actor).unwrap();
    execute(
        &mut destination,
        json!({"command":"rig_set","rig":{"bones":[{"name":"Chest","position":[0,1,0]}]}}),
    );
    execute(
        &mut destination,
        json!({"command":"import_mesh","session":"Pack v1.2","name":"Kit","bone":"Chest"}),
    );
    let state = destination.state();
    let weights = state["mesh"]["rig"]["weights"].as_object().unwrap();
    assert_eq!(weights.len(), 16);
    assert!(!weights.contains_key("1"));
    assert_eq!(weights["24"], json!([{"bone":"Chest","weight":1.0}]));
}

#[test]
fn conflicting_texture_names_remain_local_and_independent() {
    let fixture = Fixture::new();
    let mut source = fixture.source();
    let mut destination = fixture.destination();
    let new_pixels = base64::encode(&[30, 90, 10, 255]);
    let old_pixels = base64::encode(&[90, 10, 10, 255]);
    for (session, color) in [(&mut source, &new_pixels), (&mut destination, &old_pixels)] {
        execute(
            session,
            json!({"command":"texture_define","name":"Canvas","width":1,"height":1,"rgba_base64":color}),
        );
        execute(
            session,
            json!({"command":"uv_project","object":1,"mode":"box"}),
        );
        execute(
            session,
            json!({"command":"texture_assign","object":1,"texture":"Canvas"}),
        );
    }
    drop(source);
    let reply = execute(
        &mut destination,
        json!({"command":"import_mesh","name":"Pack","path":"parts/pack","response":"full"}),
    );
    assert_eq!(
        reply["result"]["operation"]["texture_map"]["Canvas"],
        "Pack Canvas"
    );
    let saved = destination.state();
    let mesh = &saved["mesh"];
    assert_eq!(mesh["textures"]["Canvas"]["rgba_base64"], old_pixels);
    assert_eq!(mesh["textures"]["Pack Canvas"]["rgba_base64"], new_pixels);
    assert_eq!(mesh["face_textures"]["1"], "Canvas");
    assert_eq!(mesh["face_textures"]["7"], "Pack Canvas");
}
