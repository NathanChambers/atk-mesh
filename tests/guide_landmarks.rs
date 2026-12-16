use atk_mesh::Document;
use serde_json::json;

#[test]
fn inferred_strips_pair_reversed_rows_without_joining_a_projected_crossing() {
    let mut doc = Document::empty();
    for (name, points) in [
        ("near", json!([[0,0,0],[4,0,0]])),
        ("far", json!([[4,1,0],[3,1,0],[0,1,0]])),
        ("section", json!([[2,-1,1],[2,2,1]])),
        ("next", json!([[0,2,0],[4,2,0]])),
    ] {
        doc.execute(json!({"command":"form_guide_set","name":name,"points":points})).unwrap();
    }
    let build = json!({"command":"quad_strip","name":"panel","guides":["near","far"]});
    let preview = doc.execute(json!({"command":"transaction","commit":false,"commands":[build]})).unwrap();
    let op = &preview["operations"][0];
    assert_eq!(op["correspondence"]["segments"], json!([4,4]));
    assert_eq!(op["correspondence"]["pairing"]["reversed"], true);
    assert_eq!(op["endpoint_pairs"], json!([[1,6],[5,10]]));
    doc.execute(json!({"command":"transaction","commit":true,"preview_id":preview["preview_id"],"revision":preview["revision"]})).unwrap();
    let row = &op["rings"][1];
    let extend = doc.execute(json!({"command":"quad_strip","mode":"append","object":1,"guides":[row,"next"]})).unwrap();
    assert_eq!(extend["operation"]["rings"][0], *row);
    let saved = doc.execute(json!({"command":"save"})).unwrap();
    assert_eq!(saved["mesh"]["vertices"].as_object().unwrap().len(), 15);
    assert_eq!(saved["mesh"]["faces"].as_object().unwrap().len(), 8);
    assert_eq!(saved["mesh"]["form_guides"]["section"]["points"][0][2], 1.0);
}

#[test]
fn coincident_contacts_remain_independent_and_ambiguous_joins_fail() {
    let mut doc = Document::empty();
    for (name, y) in [("upper",1),("a",0),("b",0),("lower",-1)] {
        doc.execute(json!({"command":"form_guide_set","name":name,"points":[[-1,y,0],[1,y,0]]})).unwrap();
    }
    let top = doc.execute(json!({"command":"quad_strip","name":"top","guides":["upper","a"]})).unwrap();
    let bottom = doc.execute(json!({"command":"quad_strip","name":"bottom","guides":["b","lower"]})).unwrap();
    let a = &top["operation"]["rings"][1];
    let b = &bottom["operation"]["rings"][0];
    let saved = doc.execute(json!({"command":"save"})).unwrap();
    for i in 0..3 {
        assert_ne!(a[i], b[i]);
        assert_eq!(saved["mesh"]["vertices"][a[i].to_string()], saved["mesh"]["vertices"][b[i].to_string()]);
    }
    assert!(doc.execute(json!({"command":"quad_strip","name":"contact","guides":["a","b"]})).is_err());
    assert_eq!(doc.execute(json!({"command":"save"})).unwrap(), saved);
}

#[test]
fn a_cuff_uses_the_same_seam_after_reversing_and_resampling_the_outer_guide() {
    let build = |name: &str, points: serde_json::Value| {
        let mut doc = Document::empty();
        doc.execute(json!({"command":"form_guide_set","closed":true,"name":"base","points":[[-1,-1,0],[1,-1,0],[1,1,0],[-1,1,0]]})).unwrap();
        doc.execute(json!({"command":"form_guide_set","closed":true,"name":name,"points":points})).unwrap();
        let result = doc.execute(json!({"command":"quad_strip","name":"cuff","guides":["base",name]})).unwrap();
        let saved = doc.execute(json!({"command":"save"})).unwrap();
        (result["operation"].clone(), saved["mesh"]["vertices"].clone())
    };
    let (first, points) = build("end", json!([[-1,-1,1],[1,-1,1],[1,1,1],[-1,1,1]]));
    let (second, other) = build("return", json!([[1,1,1],[1,0,1],[1,-1,1],[-1,-1,1],[-1,1,1]]));
    assert_eq!(first["rings"], second["rings"]);
    assert_eq!(second["correspondence"]["pairing"]["reversed"], true);
    assert_eq!(points, other);
}

#[test]
fn uneven_landmarks_are_opt_in() {
    for (mode, expected) in [("uniform", 2.), ("landmarks", 1.)] {
        let mut doc = Document::empty();
        for (name, y) in [("a", 0), ("b", 1)] {
            doc.execute(json!({"command":"form_guide_set","name":name,"closed":false,"points":[[0,y,0],[1,y,0],[4,y,0]]})).unwrap();
        }
        let mut request = json!({"command":"quad_strip","name":"edge","guides":["a","b"],"segments":2});
        if mode == "landmarks" {
            request["guide_sampling"] = json!(mode);
            request["segments"] = json!(3);
            assert!(doc.execute(request.clone()).is_err());
            request["segments"] = json!(2);
        }
        doc.execute(request).unwrap();
        let saved = doc.execute(json!({"command":"save"})).unwrap();
        assert_eq!(saved["mesh"]["vertices"]["2"][0], expected);
    }
}
