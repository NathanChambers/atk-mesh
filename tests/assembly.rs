use atk_mesh::Document;
use serde_json::{Value, json};
fn build() -> Value {
    json!({"command":"assembly","action":"build","name":"Right","parent":"hinge","parts":[
        {"role":"arm","slot":"metal","create":{"command":"object_create_box","min":[1.9,-0.1,0],"max":[2.1,0.1,0.2]}},
        {"role":"hinge","create":{"command":"object_create_box","min":[0.9,-0.1,0],"max":[1.1,0.1,0.2]}}
    ]})
}
fn save(d: &mut Document) -> Value {
    d.execute(json!({"command":"save"})).unwrap()
}
#[test]
fn mirror_override_rotation_and_reload() {
    let mut d = Document::empty();
    d.execute(build()).unwrap();
    let saved = save(&mut d);
    let mut d = Document::empty();
    d.execute(json!({"command":"load","project":saved}))
        .unwrap();
    let mirrored=d.execute(json!({"command":"assembly","action":"build","name":"Left","from":1,"mirror_x":true,
        "overrides":{"arm":{"command":"object_create_box","min":[-3.1,-0.1,0],"max":[-2.9,0.1,0.2]}}})).unwrap();
    let obj = &mirrored["mesh"]["objects"];
    assert_eq!(obj["3"]["origin"][0], -3.);
    assert_eq!(obj["4"]["origin"][0], -1.);
    d.execute(json!({"command":"assembly","action":"rotate","group":2,"value":[0,0,90]}))
        .unwrap();
    let after = save(&mut d);
    let p = &after["mesh"]["objects"]["3"]["origin"];
    assert!((p[0].as_f64().unwrap() + 1.).abs() < 1e-9);
    assert_eq!(p[1], -2.);
    assert_eq!(after["mesh"]["objects"]["1"], obj["1"]);
    d.execute(json!({"command":"undo"})).unwrap();
    assert_eq!(save(&mut d)["mesh"], mirrored["mesh"]);
}
#[test]
fn bad_finish_and_stale_recipes_are_atomic() {
    let mut d = Document::empty();
    d.execute(build()).unwrap();
    let before = save(&mut d);
    let edit = json!({"command":"assembly","action":"finish","groups":[1],"finish":{"smooth":45,"uv":"box","slots":{"metal":"missing"}}});
    assert!(d.execute(edit).is_err());
    assert_eq!(save(&mut d), before);
    d.execute(json!({"command":"collection_update","collection":1,"objects":[1]}))
        .unwrap();
    let result = d.execute(json!({"command":"assembly","action":"build","from":1,"name":"Copy"}));
    assert!(result.unwrap_err().contains("membership"));
}
#[test]
fn discover_assembly() {
    let mut d = Document::empty();
    let found = d
        .execute(json!({"command":"help","intent":"fitted assemblies"}))
        .unwrap();
    assert_eq!(found["techniques"][0]["read"]["topic"], "fitted-assemblies");
    d.execute(json!({"command":"help","topic":"fitted-assemblies"}))
        .unwrap();
}

#[test]
fn opposite_side_assembly_reloads_and_places_at_a_measured_offset() {
    let mut d = Document::empty();
    d.execute(build()).unwrap();
    let before = save(&mut d);
    let mut other = json!({"command":"assembly","action":"build","name":"Opposite",
                            "from":1,"mirror_axis":"Z"});
    other["mirror_x"] = json!(true);
    assert!(d.execute(other.clone()).is_err());
    assert_eq!(before, save(&mut d));
    other.as_object_mut().unwrap().remove("mirror_x");
    let result = d.execute(other).unwrap();
    for id in ["3", "4"] {
        assert_eq!(result["mesh"]["objects"][id]["origin"][2], -0.1);
    }
    let saved = save(&mut d);
    let mut d = Document::empty();
    d.execute(json!({"command":"load","project":saved})).unwrap();
    let reverted = d.execute(json!({"command":"assembly","action":"build",
        "name":"Reversed","from":2,"mirror_axis":"Z"})).unwrap();
    assert_eq!(reverted["mesh"]["objects"]["5"]["origin"][2], 0.1);
    d.execute(json!({"command":"undo"})).unwrap();
    d.execute(json!({"command":"object_move","object":3,
        "align":{"target":1,"axis":"Z","from":"max","to":"min","offset":-0.004}})).unwrap();
    let gap = d.execute(json!({"command":"measure_clearance","a":{"object":1},"b":{"object":3}})).unwrap();
    assert!((gap["distance"].as_f64().unwrap() - 0.004).abs() < 1e-9);
}

#[test]
fn a_second_reflection_preserves_winding_and_handed_overrides() {
    let mut d = Document::empty();
    d.execute(build()).unwrap();
    d.execute(json!({"command":"assembly","action":"build","name":"First","from":1,"mirror_x":true})).unwrap();
    let result = d.execute(json!({"command":"assembly","action":"build","name":"Second",
        "from":2,"mirror_axis":"Y","overrides":{"arm":{"command":"object_create_box",
        "min":[2,3,4],"max":[4,5,6]}}})).unwrap();
    assert_eq!(result["mesh"]["objects"]["5"]["origin"], json!([3.,4.,5.]));
    assert_eq!(result["mesh"]["objects"]["6"]["origin"][0], -1.);
    assert_eq!(result["validation"]["non_manifold_edges"], 0);
}
