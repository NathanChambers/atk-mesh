use atk_mesh::Document;
use serde_json::json;
use std::collections::BTreeMap;

#[test]
fn rounded_slot_and_blind_counterbore_are_closed_and_undoable() {
    let mut doc = Document::empty();
    let mut cmd = json!({"command":"mold_panel","name":"Radio","axis":"Z","size":[60,38],"depth":6,"radius":5,"bevel":[0.6,1.2],"support":0.3,"subdivisions":1,"taper":0.5,"groove":[2,0.7,0.4],"features":[{"center":[0,5],"size":[40,5],"radius":2.5,"sink":[0.4,0.4]},{"center":[0,-7],"size":[6,6],"radius":3,"depth":3,"clearance":0.15,"sink":[1,1]}]});
    doc.execute(cmd.clone()).unwrap();
    let project = doc.execute(json!({"command":"save"})).unwrap();
    let mesh = &project["mesh"];
    assert_eq!(mesh["objects"]["1"]["area_weighted"], true);
    assert!(!mesh["flat_faces"].as_array().unwrap().is_empty());
    let mut edges = BTreeMap::new();
    for f in mesh["faces"].as_object().unwrap().values() {
        let ids = f.as_array().unwrap();
        for i in 0..ids.len() {
            let a = ids[i].as_u64().unwrap();
            let b = ids[(i + 1) % ids.len()].as_u64().unwrap();
            *edges.entry((a, b)).or_insert(0) += 1;
        }
    }
    assert!(!edges.is_empty());
    for (&(a, b), &count) in &edges {
        assert_eq!(count, 1);
        assert_eq!(edges.get(&(b, a)), Some(&1));
    }
    let rev = doc.revision();
    cmd["features"][0]["center"] = json!([0, -7]);
    assert!(doc.execute(cmd).is_err());
    assert_eq!(doc.revision(), rev);
    doc.execute(json!({"command":"undo"})).unwrap();
    assert_eq!(
        doc.execute(json!({"command":"query_mesh","kind":"objects"}))
            .unwrap()["total"],
        0
    );
}

#[test]
fn weighted_shading_is_opt_in() {
    let mut doc = Document::default();
    doc.execute(json!({"command":"shade_smooth","object":1,"area_weighted":true}))
        .unwrap();
    let saved = doc.execute(json!({"command":"save"})).unwrap();
    assert_eq!(saved["mesh"]["objects"]["1"]["area_weighted"], true);
    doc.execute(json!({"command":"shade_smooth","object":1,"area_weighted":false}))
        .unwrap();
    let saved = doc.execute(json!({"command":"save"})).unwrap();
    assert!(saved["mesh"]["objects"]["1"].get("area_weighted").is_none());
}
