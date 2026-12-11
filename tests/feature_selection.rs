use atk_mesh::Document;
use serde_json::{Value, json};

#[test]
fn lasso_returns_visible_face_coverage_and_exact_camera_without_mutating() {
    let mut doc = Document::default();
    let before = doc.execute(json!({"command":"save"})).unwrap();
    let view = doc.execute(json!({"command":"capture","projection":"perspective","position":[0,0,6],"target":[0,0,0],"fov":35,"width":320,"height":240})).unwrap();
    let entire = json!([[0, 0], [320, 0], [320, 240], [0, 240]]);
    let read = |doc: &mut Document, polygon: Value| {
        doc.execute(json!({"command":"inspect_lasso","view_id":view["view_id"],"polygon":polygon,"min_coverage":0.9})).unwrap()
    };
    let whole = read(&mut doc, entire.clone());
    let ids = whole["lasso"]["faces"].as_array().unwrap();
    assert_eq!(ids.len(), 1);
    assert_eq!(whole["lasso"]["coverage"][0]["fraction"], 1.0);
    assert_eq!(whole["camera"], view["camera"]);
    assert!(whole["png_base64"].as_str().unwrap().len() > 100);
    let half = read(&mut doc, json!([[0, 0], [160, 0], [160, 240], [0, 240]]));
    assert_eq!(half["lasso"]["coverage"][0]["fraction"], 0.5);
    assert_eq!(half["lasso"]["faces"], json!([]));
    assert_eq!(doc.execute(json!({"command":"save"})).unwrap(), before);
    doc.execute(
        json!({"command":"object_create_box","name":"Occluder","min":[-2,-2,2],"max":[2,2,3]}),
    )
    .unwrap();
    assert!(
        doc.execute(json!({"command":"inspect_lasso","view_id":view["view_id"],"polygon":entire}))
            .unwrap_err()
            .contains("stale view")
    );
    let after = doc.execute(json!({"command":"capture","projection":"perspective","position":[0,0,6],"target":[0,0,0],"fov":35,"width":320,"height":240})).unwrap();
    let occluded = doc.execute(json!({"command":"inspect_lasso","view_id":after["view_id"],"polygon":[[0,0],[320,0],[320,240],[0,240]],"object":1})).unwrap();
    assert_eq!(occluded["lasso"]["faces"], json!([]));
    assert_eq!(occluded["lasso"]["coverage"], json!([]));
}

#[test]
fn opening_role_preview_and_rake_reuse_the_same_connected_boundary() {
    let mut doc = Document::empty();
    doc.execute(json!({
        "command":"surface_add","name":"Cutout panel",
        "points":[[-2,-2,0],[2,-2,0],[2,2,0],[-2,2,0],[-1,-1,0],[1,-1,0],[1,1,0],[-1,1,0]],
        "polygons":[[0,1,5],[0,5,4],[1,2,6],[1,6,5],[2,3,7],[2,7,6],[3,0,4],[3,4,7]]
    }))
    .unwrap();
    let view = doc
        .execute(json!({
            "command":"capture","yaw":0,"pitch":0,"width":800,"height":600,"zoom":100
        }))
        .unwrap();
    let roles = doc
        .execute(json!({
            "command":"inspect_opening","object":1,"view_id":view["view_id"],
            "anchors":[[300,400],[500,400],[500,200],[300,200]],"blend_radius":0.3
        }))
        .unwrap();
    assert_eq!(roles["rails"]["hold"].as_array().unwrap().len(), 2);
    assert_eq!(roles["rails"]["move"].as_array().unwrap().len(), 2);
    assert_eq!(roles["weights"].as_object().unwrap().len(), 2);
    assert!(roles["affected_faces"].as_array().unwrap().len() > 2);
    assert_eq!(roles["camera"], view["camera"]);
    let r = roles["revision"].clone();
    let edit = json!({"command":"rake_opening","object":1,"revision":r,"corners":roles["corners"],"blend_radius":0.3,"degrees":5});
    let mut conflict = edit.clone();
    conflict["pinned"] = json!([roles["corners"][2]]);
    assert!(doc.execute(conflict).unwrap_err().contains("conflicts"));
    let before = doc.execute(json!({"command":"save"})).unwrap();
    let preview = doc
        .execute(json!({"command":"transaction","revision":r,"commit":false,"commands":[edit]}))
        .unwrap();
    assert_eq!(
        preview["diff"]["moved_vertices"].as_array().unwrap().len(),
        2
    );
    assert_eq!(doc.execute(json!({"command":"save"})).unwrap(), before);
    doc.execute(json!({"command":"transaction","commit":true,"preview_id":preview["preview_id"],"revision":r})).unwrap();
    let after = doc.execute(json!({"command":"save"})).unwrap();
    assert_eq!(before["mesh"]["faces"], after["mesh"]["faces"]);
    for id in roles["held"].as_array().unwrap() {
        let key = id.as_u64().unwrap().to_string();
        assert_eq!(
            before["mesh"]["vertices"][&key],
            after["mesh"]["vertices"][&key]
        );
    }
}
