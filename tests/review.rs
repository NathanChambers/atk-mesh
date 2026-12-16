mod common;

use atk_mesh::session::Session;
use serde_json::{Value, json};

fn send(session: &mut Session, request: Value) -> Value {
    let reply = session.execute(request);
    assert_eq!(reply["ok"], true, "{reply}");
    reply
}

#[test]
fn saved_shading_checks_distinguish_intentional_and_unexpected_splits() {
    let root = std::env::temp_dir().join(format!("mesh-shading-review-{}", std::process::id()));
    common::write_cube_project(&root);
    let mut session = Session::open_workspace(root.clone()).unwrap();
    let shading = json!({"object":1,"edge_checks":[{"edge":[1,2]},{"edge":[2,3],"expected":"split"}]});
    let views = json!([
        {"name":"Clay","mode":"shaded","view":{"yaw":30,"pitch":15,"width":128,"height":128}},
        {"name":"Wire","mode":"topology","view":{"yaw":30,"pitch":15,"width":128,"height":128}},
        {"name":"Colour","mode":"textured","view":{"yaw":30,"pitch":15,"width":128,"height":128}}
    ]);
    send(&mut session, json!({"command":"review_define","name":"fold","views":views,"shading":shading}));
    let run = |session: &mut Session| {
        let reply = send(session, json!({"command":"review_run","name":"fold"}));
        let path = reply["result"]["artifacts"]["report"]["path"].as_str().unwrap();
        serde_json::from_slice::<Value>(&std::fs::read(path).unwrap()).unwrap()
    };
    let before = run(&mut session);
    let checks = &before["shading"]["edge_checks"];
    assert_eq!(checks[0]["actual"], "split");
    assert_eq!(checks[0]["normal_gap_degrees"], json!([90.0,90.0]));
    assert_eq!(checks[0]["passes"], false);
    assert_eq!(checks[1]["passes"], true);
    send(&mut session, json!({"command":"shade_smooth","object":1,"angle":120}));
    let stale = session.execute(json!({"command":"review_run","name":"fold","revision":before["revision"]}));
    assert_eq!(stale["ok"], false);
    let after = run(&mut session);
    assert_eq!(after["shading"]["edge_checks"][0]["actual"], "smooth");
    assert_eq!(after["views"]["view_1"]["camera"], before["views"]["view_1"]["camera"]);
    drop(session);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn named_perspective_views_repeat_at_the_same_cameras() {
    let root = std::env::temp_dir().join(format!("mesh-named-views-{}", std::process::id()));
    common::write_cube_project(&root);
    let mut session = Session::open_workspace(root.clone()).unwrap();
    let mut views = Vec::new();
    for (name, position) in [("Outer side",[4,0,0]),("Front quarter",[3,1,4]),("Rear quarter",[3,1,-4])] {
        views.push(json!({"name":name,"view":{"projection":"perspective","position":position,"target":[0,0,0],"width":160,"height":120}}));
    }
    views[2]["mode"] = json!("lit_vertex_colors");
    views[1]["mode"] = json!("reflection_stripes");
    views[1]["visibility"] = json!({"solo_objects":[1]});
    send(&mut session, json!({"command":"review_define","name":"boot","views":views}));
    let found = send(&mut session, json!({"command":"query_reviews","object":1,"name":"boot"}));
    assert_eq!(found["result"]["total"], 1);
    assert!(found["result"]["items"]["boot"].is_object());
    let run = json!({"command":"review_run","name":"boot"});
    let before = send(&mut session, run.clone())["result"].clone();
    let artifacts = &before["artifacts"];
    for key in ["view_1","view_2","view_3","contact_sheet"] {
        let bytes = std::fs::read(artifacts[key]["path"].as_str().unwrap()).unwrap();
        assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
    }
    let report = |run: &Value| -> Value {
        let path = run["artifacts"]["report"]["path"].as_str().unwrap();
        serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
    };
    let first_report = report(&before);
    assert_eq!(first_report["views"]["contact_sheet"]["tiles"][1]["name"], "Front quarter");
    assert_eq!(first_report["views"]["contact_sheet"]["tiles"][0]["mode"], "material");
    assert_eq!(first_report["views"]["contact_sheet"]["tiles"][1]["mode"], "reflection_stripes");
    let sheet = std::fs::read(artifacts["contact_sheet"]["path"].as_str().unwrap()).unwrap();
    let invalid = json!({"command":"review_update","name":"boot","views":[views[0],views[0]]});
    assert_eq!(session.execute(invalid)["ok"], false);
    drop(session);
    let mut session = Session::open_workspace(root.clone()).unwrap();
    send(&mut session, json!({"command":"object_move","object":1,"value":[0.5,0,0]}));
    let after = send(&mut session, run)["result"].clone();
    assert_eq!(after["preset_version"], 1);
    assert_ne!(before["revision"], after["revision"]);
    let after_report = report(&after);
    for key in ["view_1","view_2","view_3"] {
        assert!(first_report["views"][key]["camera"].is_object());
        assert_eq!(first_report["views"][key]["camera"], after_report["views"][key]["camera"]);
    }
    let new_sheet = std::fs::read(after["artifacts"]["contact_sheet"]["path"].as_str().unwrap()).unwrap();
    assert_ne!(sheet, new_sheet);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn named_anatomy_views_share_fixed_targets_and_report_depth_changes() {
    let root = std::env::temp_dir().join(format!("mesh-anatomy-views-{}", std::process::id()));
    common::write_cube_project(&root);
    let mut session = Session::open_workspace(root.clone()).unwrap();
    send(&mut session, json!({"command":"landmark_set","name":"nose target","position":[0,0,0]}));
    send(&mut session, json!({"command":"form_guide_set","name":"profile","points":[[0,0,0],[0,0.4,0.2]]}));
    let views = json!([
        {"name":"Front","mode":"shaded","view":{"yaw":0,"pitch":0,"width":128,"height":128}},
        {"name":"Profile","mode":"topology","form_guides":["profile"],"view":{"yaw":90,"pitch":0,"width":128,"height":128}}
    ]);
    let pairs = json!([{"target":"nose target","actual":"nose mesh"}]);
    send(&mut session, json!({"command":"review_define","name":"anatomy","views":views,"landmark_pairs":pairs}));
    let read_report = |session: &mut Session| {
        let run = send(session, json!({"command":"review_run","name":"anatomy"}));
        let path = run["result"]["artifacts"]["report"]["path"].as_str().unwrap();
        serde_json::from_slice::<Value>(&std::fs::read(path).unwrap()).unwrap()
    };
    let initial = read_report(&mut session);
    assert!(initial["views"]["view_1"]["landmark_pairs"][0]["actual_pixel"].is_null());
    assert_eq!(initial["views"]["view_1"]["landmark_pairs"][0]["status"], "unbound");
    assert_eq!(initial["views"]["view_2"]["form_guides"][0]["name"], "profile");

    send(&mut session, json!({"command":"landmark_set","name":"nose mesh","vertices":[1,2,3,4,5,6,7,8]}));
    let before = read_report(&mut session);
    send(&mut session, json!({"command":"object_move","object":1,"value":[0,0,0.25]}));
    drop(session);
    let mut session = Session::open_workspace(root.clone()).unwrap();
    let after = read_report(&mut session);
    let before_front = &before["views"]["view_1"]["landmark_pairs"][0];
    let after_front = &after["views"]["view_1"]["landmark_pairs"][0];
    assert_eq!(after_front["status"], "resolved");
    let before_profile = &before["views"]["view_2"]["landmark_pairs"][0];
    let after_profile = &after["views"]["view_2"]["landmark_pairs"][0];
    assert_eq!(after_front["pixel_delta"], before_front["pixel_delta"]);
    assert_eq!(after_profile["target_pixel"], before_profile["target_pixel"]);
    assert_ne!(after_profile["pixel_delta"], before_profile["pixel_delta"]);
    assert_eq!(after_profile["world_delta"][2].as_f64().unwrap() - before_profile["world_delta"][2].as_f64().unwrap(), 0.25);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn saved_reviews_freeze_camera_emit_evidence_and_survive_reopening() {
    let root = std::env::temp_dir().join(format!("mesh-review-{}", std::process::id()));
    common::write_cube_project(&root);
    let mut session = Session::open_workspace(root.clone()).unwrap();

    let capture = send(
        &mut session,
        json!({"command":"capture","width":200,"height":200,"yaw":0,"pitch":0,"zoom":60}),
    );
    std::fs::copy(
        capture["result"]["artifacts"]["png"]["path"]
            .as_str()
            .unwrap(),
        root.join("reference.png"),
    )
    .unwrap();
    let registered = send(
        &mut session,
        json!({"command":"resource_add","kind":"reference","path":"reference.png","description":"Synthetic camera calibration","view":{"width":200,"height":200,"yaw":0,"pitch":0,"zoom":60}}),
    );
    let reference = registered["result"]["id"].clone();
    send(
        &mut session,
        json!({"command":"review_define","name":"cab-side","reference":reference,"view":{"width":200,"height":200,"yaw":0,"pitch":0,"zoom":60},"dimensions":[{"name":"panel","object":1}],"sections":[{"name":"midsection","object":1,"origin":[0,0,0],"normal":[0,-1,0],"width_axis":[1,0,0]}],"tessellation":true,"standard_views":true}),
    );
    let project_before = std::fs::read(root.join("project.json")).unwrap();
    let first = send(
        &mut session,
        json!({"command":"review_run","name":"cab-side"}),
    );
    assert_eq!(
        first["result"]["dimensions"][0]["size_xyz"],
        json!([2.0, 2.0, 2.0])
    );
    let report_path = first["result"]["artifacts"]["report"]["path"].as_str().unwrap();
    let report: Value = serde_json::from_slice(&std::fs::read(report_path).unwrap()).unwrap();
    assert_eq!(report["sections"][0]["name"], "midsection");
    assert_eq!(report["sections"][0]["depth"], 2.0);
    assert_eq!(report["sections"][0]["revision"], report["revision"]);
    assert!(first["result"]["artifacts"]["rear"]["path"].is_string());
    let mut images = vec![];
    for part in ["neutral", "wireframe", "silhouette_overlay", "tessellation"] {
        let path = first["result"]["artifacts"][part]["path"].as_str().unwrap();
        images.push((part, std::fs::read(path).unwrap()));
        assert!(!images.last().unwrap().1.is_empty());
    }
    let evidence = send(
        &mut session,
        json!({"command":"resource_add","kind":"capture","session":first["trace"]["session"],"event":first["trace"]["event"],"capture":"neutral","description":"Inspected saved review neutral view"}),
    );
    assert!(evidence["result"]["id"].is_string());
    assert_eq!(
        std::fs::read(root.join("project.json")).unwrap(),
        project_before
    );
    assert_eq!(
        session.execute(json!({"command":"review_run","name":"cab-side","yaw":45}))["ok"],
        false
    );
    drop(session);
    let mut session = Session::open_workspace(root.clone()).unwrap();
    let reopened = send(
        &mut session,
        json!({"command":"review_run","name":"cab-side"}),
    );
    assert_eq!(
        first["result"]["fixed_view"],
        reopened["result"]["fixed_view"]
    );
    for (part, bytes) in images {
        assert_eq!(
            std::fs::read(
                reopened["result"]["artifacts"][part]["path"]
                    .as_str()
                    .unwrap()
            )
            .unwrap(),
            bytes
        );
    }
    send(
        &mut session,
        json!({"command":"review_update","name":"cab-side","view":{"width":200,"height":200,"yaw":20,"pitch":0,"zoom":60}}),
    );
    let updated = send(
        &mut session,
        json!({"command":"review_run","name":"cab-side"}),
    );
    assert_eq!(updated["result"]["preset_version"], 2);
    assert_ne!(
        updated["result"]["fixed_view"],
        first["result"]["fixed_view"]
    );
    assert_eq!(session.execute(json!({"command":"review_run","name":"cab-side","preset_version":1}))["ok"], false);
    let obstacle = send(&mut session, json!({"command":"object_create_box","name":"Obstacle","min":[8,0,0],"max":[9,1,1]}));
    let obstacle_id = &obstacle["result"]["operation"]["object"];
    send(&mut session, json!({"command":"review_define","name":"clearance","view":{"width":200,"height":200,"yaw":0,"pitch":0,"zoom":60},"clearances":[{"name":"panel gap","a":{"object":1},"b":{"object":obstacle_id},"minimum":0.25}]}));
    let review = send(&mut session, json!({"command":"review_run","name":"clearance"}));
    assert_eq!(review["result"]["clearances"][0]["passes"], true);
    std::fs::remove_dir_all(root).unwrap();
}
