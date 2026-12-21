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
