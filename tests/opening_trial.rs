use atk_mesh::Document;
use serde_json::{Value, json};

fn run(doc: &mut Document, request: Value) -> Value {
    doc.execute(request.clone()).unwrap_or_else(|why| panic!("{request}: {why}"))
}

fn study(shell: bool) {
    let mut doc = Document::empty();
    let names = if shell { ["cutout","roll","wall","skirt"] } else { ["lid","fold","cheek","brow"] };
    let mut contours = Vec::new();
    for (row, radius) in [1., 1.15, 1.5, 1.95].into_iter().enumerate() {
        let mut points = Vec::new();
        for i in 0..12 {
            let t = std::f64::consts::TAU * i as f64 / 12.;
            let x = radius * t.cos();
            let y = radius * t.sin();
            let mut point = if shell {
                [x, y * 0.87, [0.,0.18,0.09,0.03][row] - 0.09 * x * x]
            } else {
                [x, y * (0.38 + row as f64 * 0.07) + x * 0.06, [0.12,0.22,0.14,0.06][row] - 0.08 * x * x]
            };
            if row == 2 && i == 9 {
                point[0] += 0.12;
            }
            points.push(point);
        }
        run(&mut doc, json!({"command":"form_guide_set","name":names[row],"closed":true,"points":points}));
        contours.push(points);
    }
    run(&mut doc, json!({"command":"form_guide_set","name":"measure","points":[[0.1,-2,0.6],[0.1,2,0.5]]}));
    let mut bands = Vec::new();
    let mut rings = Vec::new();
    for i in 0..3 {
        let command = if i == 0 {
            json!({"command":"quad_strip","name":"study","guides":[names[0],names[1]],"guide_sampling":"landmarks"})
        } else {
            json!({"command":"quad_strip","mode":"append","object":1,"guides":[rings[i],names[i+1]],"guide_sampling":"landmarks"})
        };
        let preview = run(&mut doc, json!({"command":"transaction","commit":false,"commands":[command]}));
        let op = &preview["operations"][0];
        if i == 0 {
            rings.push(op["rings"][0].clone());
        }
        assert_eq!(op["rings"][0], rings[i]);
        rings.push(op["rings"][1].clone());
        bands.push(op["created_faces"].clone());
        run(&mut doc, json!({"command":"transaction","commit":true,"revision":preview["revision"],"preview_id":preview["preview_id"]}));
    }
    let check = run(&mut doc, json!({"command":"inspect_defects","object":1}));
    assert_eq!(check["topology"]["boundary_edges"], 24);
    assert_eq!(check["total"], 0);
    assert_eq!(run(&mut doc, json!({"command":"save"}))["mesh"]["vertices"].as_object().unwrap().len(), 48);

    let clearance_target = if shell {
        json!({"command":"object_create_box","name":"insert","min":[-0.4,-0.4,-0.3],"max":[0.4,0.4,0.15]})
    } else {
        json!({"command":"revolve","name":"globe","segments":24,"center":[0,0,-0.72],
            "profile":[[0,-0.8],[0.4,-0.693],[0.693,-0.4],[0.8,0],[0.693,0.4],[0.4,0.693],[0,0.8]]})
    };
    run(&mut doc, clearance_target);
    let clearance = json!({"command":"measure_clearance","a":{"object":1},"b":{"object":2}});
    let gap = run(&mut doc, clearance.clone())["distance"].as_f64().unwrap();
    assert!(gap > 0.);
    run(&mut doc, json!({"command":"landmark_set","name":"corner","vertices":[rings[0][0]]}));
    run(&mut doc, json!({"command":"move_vertices","object":1,"offsets":[{"vertex":rings[2][3],"delta":[0,0,0.03]}]}));
    run(&mut doc, json!({"command":"uv_unwrap","object":1,"resolution":256}));
    let mut correction = contours[2][8..=10].to_vec();
    correction[1][0] -= 0.12;
    run(&mut doc, json!({"command":"form_guide_set","name":"steer","marking":"edge_flow","points":correction}));
    let before = run(&mut doc, json!({"command":"save"}));
    let mut route = json!({"command":"preview_patch","object":1,"guide":"steer",
        "faces":[bands[1][8],bands[1][9],bands[2][8],bands[2][9]]});
    let proposed = run(&mut doc, route.clone());
    assert_eq!(proposed["anchors"], json!([rings[2][8],rings[2][10]]));
    assert_eq!(proposed["needs_uv_remap"], true);
    route["command"] = json!("reroute_edge_flow");
    let view = json!({"yaw":22,"pitch":12,"width":480,"height":360,"zoom":84,"mode":"topology","clean":true});
    let preview = run(&mut doc, json!({"command":"transaction","commit":false,"commands":[route],"preview":view,
        "guards":{"preserve_openings":true,"preserve_bindings":true,"no_new_components":true,"no_new_defects":true}}));
    assert_eq!(preview["operations"][0]["created_faces"], proposed["created_faces"]);
    assert_eq!(preview["binding_audit"][0]["status"], "retained");
    assert_eq!(run(&mut doc, json!({"command":"save"})), before);
    run(&mut doc, json!({"command":"transaction","commit":true,"revision":preview["revision"],"preview_id":preview["preview_id"]}));
    let after = run(&mut doc, json!({"command":"save"}));
    let replacement = proposed["created_vertices"][0].to_string();
    assert_eq!(after["mesh"]["vertices"][&replacement], proposed["interior"][0]);
    assert!(after["mesh"]["vertices"][&replacement][0].as_f64().unwrap().abs() < 0.02);
    for (id, point) in before["mesh"]["vertices"].as_object().unwrap() {
        if id != &rings[2][9].to_string() {
            assert_eq!(&after["mesh"]["vertices"][id], point);
        }
    }
    for (id, uv) in before["mesh"]["uvs"].as_object().unwrap() {
        if after["mesh"]["faces"].get(id).is_some() {
            assert_eq!(&after["mesh"]["uvs"][id], uv);
        }
    }
    assert_eq!(run(&mut doc, clearance)["distance"], gap);
    let mut restored = Document::empty();
    run(&mut restored, json!({"command":"load","project":after}));
    let landmark = run(&mut restored, json!({"command":"query_landmarks","names":["corner"]}));
    assert_eq!(landmark["landmarks"][0]["missing_vertices"], json!([]));
    assert_eq!(run(&mut restored, json!({"command":"save"}))["mesh"], after["mesh"]);
    let profile = json!({"command":"capture","yaw":65,"pitch":-22,"width":480,"height":360,"zoom":105,"mode":"shaded","clean":true});
    let profile_after = run(&mut restored, profile.clone());
    let accepted_revision = doc.revision();
    run(&mut doc, json!({"command":"undo"}));
    assert_eq!(run(&mut doc, json!({"command":"save"}))["mesh"], before["mesh"]);
    let profile_before = run(&mut doc, profile.clone());
    assert_eq!(profile_after["camera"], profile_before["camera"]);
    let changed = run(&mut restored, json!({"command":"inspect_defects","object":1}));
    assert_eq!(changed["total"], 0);
    assert_eq!(changed["topology"]["boundary_edges"], 24);

    if let Some(directory) = std::env::var_os("ATK_OPENING_EVIDENCE") {
        let case = if shell { "shell" } else { "eye" };
        let path = std::path::Path::new(&directory).join(format!("{case}.json"));
        let evidence = json!({"gap":gap,"views":preview["preview_views"],"project":after,
            "source_revision":preview["revision"],"accepted_revision":accepted_revision,
            "profile_before":profile_before["png_base64"],"profile_after":profile_after["png_base64"]});
        std::fs::write(path, evidence.to_string()).unwrap();
    }
}

#[test]
fn steer_lower_orbital_row() {
    study(false);
}

#[test]
fn steer_rolled_shell_transition() {
    study(true);
}
