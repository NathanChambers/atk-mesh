use atk_mesh::Document;
use serde_json::{Value, json};

fn ring() -> Value {
    json!({"id":"base","shape":{"ellipse":{"center":[0,0,0],"u":[1,0,0],"v":[0,1,0],"count":12}}})
}

#[test]
fn discover_and_execute_sparse_sections() {
    let mut doc = Document::empty();
    let topic = doc
        .execute(json!({"command":"help","topic":"edge-networks"}))
        .unwrap();
    let line = topic["text"]
        .as_str()
        .unwrap()
        .lines()
        .find(|l| l.contains("\"name\":\"Shell\""))
        .unwrap();
    let out = doc.execute(serde_json::from_str(line).unwrap()).unwrap();
    assert_eq!(
        out["operation"]["created_faces"].as_array().unwrap().len(),
        48
    );
}

#[test]
fn derives_aligned_rims_and_checks_inputs() {
    let mut doc = Document::empty();
    let mut r = json!({"command":"surface_add","name":"panel","flow":{"curves":[ring(),{"id":"rim","shape":{"offset":{"source":"-base","radius":1}},"profile":[[0,[0,0,0]],[1,[0,0,0.2]]]}],"bands":[{"id":"shell","rows":["base","rim"],"closed":true,"align":true}]}});
    let op = doc.execute(r.clone()).unwrap();
    assert_eq!(
        op["operation"]["created_faces"].as_array().unwrap().len(),
        12
    );
    r["flow"]["curves"][1]["profile"][1][0] = json!(0);
    assert!(doc.execute(r.clone()).unwrap_err().contains("profile"));
    r["flow"]["curves"][0]["shape"]["ellipse"]["count"] = json!(1000000000);
    assert!(doc.execute(r).unwrap_err().contains("samples"));
}

#[test]
fn opening_uses_existing_boundary() {
    let mut doc = Document::empty();
    doc.execute(json!({"command":"surface_add","name":"panel","points":[[-3,-3,0],[3,-3,0],[3,3,0],[-3,3,0]],"polygons":[[0,1,2,3]]})).unwrap();
    let r = json!({"command":"replace_patch","object":1,"faces":[1],"boundary":[1,2,3,4],"opening_guides":[{"id":"outer","shape":{"offset":{"source":"boundary","scale":[0.7,0.7,1]}}},ring()]});
    doc.execute(r).unwrap();
    let m = doc.execute(json!({"command":"save"})).unwrap();
    assert_eq!(m["mesh"]["faces"].as_object().unwrap().len(), 8);
    assert_eq!(m["mesh"]["vertices"]["1"], json!([-3.0, -3.0, 0.0]));
}

#[test]
fn regenerates_parameter_edits_without_reindexing() {
    let mut doc = Document::empty();
    doc.execute(json!({"command":"define_structure","name":"body","recipe":{"bounds":[[-3,-3,-3],[3,3,3]],"parts":[{"kind":"box","id":"target","radii":[1,1,1]}]}})).unwrap();
    let mut r = json!({"command":"build_structure","name":"body","options":{"spacing":0.3,"fit":0,"network":{"flow":{"curves":[ring(),{"id":"top","shape":{"offset":{"source":"base"}},"shift":[0,0,1]},{"id":"middle","shape":{"blend":{"a":"base","b":"top","t":0.5}},"shift":[0.1,0,0]}],"bands":[{"id":"wall","rows":["base","middle","top"],"closed":true,"smooth":true,"steps":3}]}}}});
    let first = doc.execute(r.clone()).unwrap();
    let before = doc.execute(json!({"command":"save"})).unwrap();
    r["command"] = json!("regenerate_structure");
    r["options"]["network"]["flow"]["curves"][1]["shift"][2] = json!(1.5);
    let second = doc.execute(r.clone()).unwrap();
    let after = doc.execute(json!({"command":"save"})).unwrap();
    assert_eq!(
        first["operation"]["layout"]["paths"],
        second["operation"]["layout"]["paths"]
    );
    assert_eq!(before["mesh"]["faces"], after["mesh"]["faces"]);
    assert_ne!(before["mesh"]["vertices"], after["mesh"]["vertices"]);
    r["options"]["network"]["flow"]["bands"][0]["steps"] = json!(4);
    assert!(doc.execute(r).unwrap_err().contains("retopology"));
}

#[test]
fn spline_matches_arc_and_projects() {
    let mut doc = Document::empty();
    let out=doc.execute(json!({"command":"surface_add","name":"strip","flow":{"curves":[{"id":"arc","shape":{"ellipse":{"center":[0,0,0],"u":[1,0,0],"v":[0,1,0],"degrees":[0,90],"count":5}},"sphere":[[0,0,0],1.1]},{"id":"edge","shape":{"spline":{"points":[[2,0,0],[1.5,1.5,0],[0,2,0]],"steps":2}}}],"bands":[{"id":"bend","rows":["arc","edge"]}]}})).unwrap();
    assert_eq!(
        out["operation"]["created_faces"].as_array().unwrap().len(),
        4
    );
    let m = doc.execute(json!({"command":"save"})).unwrap();
    assert_eq!(m["mesh"]["vertices"]["5"], json!([0.0, 1.1, 0.0]));
}
