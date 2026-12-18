use atk_mesh::Document;
use serde_json::json;

#[test]
fn opening_is_independent_of_polyline_sampling_and_winding() {
    let build = |name: &str, points: serde_json::Value| {
        let mut doc = Document::empty();
        doc.execute(json!({"command":"surface_add","name":"panel","points":[[-3,-3,0],[3,-3,0],[3,3,0],[-3,3,0]],"polygons":[[0,1,2,3]]})).unwrap();
        doc.execute(json!({"command":"form_guide_set","closed":true,"name":name,"points":points})).unwrap();
        doc.execute(json!({"command":"replace_patch","object":1,"faces":[1],"boundary":[1,2,3,4],"opening_guides":[name]})).unwrap();
        doc.execute(json!({"command":"save"})).unwrap()["mesh"].clone()
    };

    let original = build("rim", json!([[-1,-1,0],[-1,1,1],[1,1,1],[1,-1,0]]));
    let renamed = build("port", json!([[-1,-1,0],[-1,1,1],[1,1,1],[1,-1,0]]));
    assert_eq!(original["vertices"], renamed["vertices"]);
    let changed = build("rim", json!([[-1,-1,0],[-1,1,1],[1,1,2],[1,-1,0]]));
    assert_ne!(original["vertices"], changed["vertices"]);
    assert_eq!(original["faces"], changed["faces"]);
    let refined = build("edge", json!([[1,-1,0],[1,1,1],[-1,1,1],[-1,0,0.5],[-1,-1,0]]));
    assert_eq!(original["faces"], refined["faces"]);
    for (id, point) in original["vertices"].as_object().unwrap() {
        for axis in 0..3 {
            let delta = point[axis].as_f64().unwrap() - refined["vertices"][id][axis].as_f64().unwrap();
            assert!(delta.abs() < 1e-10, "vertex {id}, axis {axis}, delta {delta}");
        }
    }
}

#[test]
fn sparse_panel_preview_warns_and_aligned_landmarks_recover_the_aperture() {
    let mut doc = Document::empty();
    doc.execute(json!({"command":"object_create_box","name":"Panel","min":[-3,-2,-0.3],"max":[3,2,0]})).unwrap();
    let bezel = json!([[-2,-1,0.1],[1.8,-1,0.1],[2,1,0.1],[-1.9,1,0.1]]);
    let mouth = json!([[-1.5,-0.6,0],[1.3,-0.6,0],[1.5,0.5,0],[-1.4,0.5,0]]);
    for (name, points) in [("bezel", bezel), ("mouth", mouth)] {
        doc.execute(json!({"command":"form_guide_set","name":name,"points":points,"closed":true})).unwrap();
    }
    let mut request = json!({"command":"preview_patch","object":1,"faces":[2],"opening_guides":["bezel","mouth"]});
    let radial = doc.execute(request.clone()).unwrap();
    let row = &radial["correspondence"]["rows"][1];
    assert!(row["warning"].is_string());
    assert!(row["max_sample_deviation"].as_f64().unwrap() > 0.6);
    request["guide_sampling"] = json!("landmarks");
    let exact = doc.execute(request).unwrap();
    let spacing = &exact["correspondence"]["rows"][1]["spacing"];
    assert!((spacing["max"].as_f64().unwrap() - 2.9).abs() < 1e-9);
    assert_eq!(spacing["longest_edge_start"], 2);
    assert_eq!(exact["correspondence"]["rows"][1]["max_sample_deviation"], 0.);
    let committed = doc.execute(exact["apply"].clone()).unwrap();
    assert_eq!(committed["operation"]["opening_boundary"], exact["opening_boundary"]);
    let saved = doc.execute(json!({"command":"save"})).unwrap();
    for (i, id) in exact["opening_boundary"].as_array().unwrap().iter().enumerate() {
        assert_eq!(saved["mesh"]["vertices"][id.to_string()], saved["mesh"]["form_guides"]["mouth"]["points"][i]);
    }
}

#[test]
fn nested_guides_leave_a_shared_rim_and_preserve_the_outer_patch() {
    let mut doc = Document::empty();
    doc.execute(json!({"command":"surface_add","name":"skin","points":[[-3,-3,0],[3,-3,0],[3,3,0],[-3,3,0],[4,-3,0],[4,3,0]],"polygons":[[0,1,2,3],[1,4,5,2]]})).unwrap();
    for (name, r) in [("fold", 2), ("rim", 1)] {
        doc.execute(json!({"command":"form_guide_set","closed":true,"name":name,"points":[[-r,-r,1],[-r,r,1],[r,r,1],[r,-r,1]]})).unwrap();
    }
    let before = doc.execute(json!({"command":"save"})).unwrap();
    let mut request = json!({"command":"replace_patch","object":1,"faces":[1],"boundary":[1,2,3,4],"opening_guides":["rim","fold"]});
    assert!(doc.execute(request.clone()).is_err());
    assert_eq!(doc.execute(json!({"command":"save"})).unwrap(), before);
    request["opening_guides"] = json!(["fold", "rim"]);
    let preview = doc.execute(json!({"command":"preview_patch","object":1,"faces":[1],"opening_guides":["fold","rim"]})).unwrap();
    assert_eq!(preview["correspondence"]["segments"], 4);
    assert_eq!(preview["correspondence"]["rows"][0]["reversed"], true);
    assert_eq!(preview["polygons"].as_array().unwrap().len(), 8);
    assert_eq!(preview["apply"]["boundary"], request["boundary"]);
    assert_eq!(doc.execute(json!({"command":"save"})).unwrap(), before);
    let guarded = json!({"command":"transaction","commit":false,"guards":{"preserve_openings":true},"commands":[request]});
    assert!(doc.execute(guarded).unwrap_err().contains("opening edge"));
    let result = doc.execute(preview["apply"].clone()).unwrap();
    let op = &result["operation"];
    assert_eq!(op["rings"], preview["rings"]);
    assert!(doc.execute(preview["apply"].clone()).is_err());
    assert_eq!(op["created_faces"].as_array().unwrap().len(), 8);
    assert_eq!(op["rings"][0], json!([1, 2, 3, 4]));
    assert_eq!(op["rings"][2], op["opening_boundary"]);
    let saved = doc.execute(json!({"command":"save"})).unwrap();
    assert_eq!(saved["mesh"]["faces"]["2"], before["mesh"]["faces"]["2"]);
    assert_eq!(saved["mesh"]["faces"].as_object().unwrap().len(), 9);
    doc.execute(json!({"command":"undo"})).unwrap();
    assert_eq!(
        doc.execute(json!({"command":"save"})).unwrap()["mesh"],
        before["mesh"]
    );
}
