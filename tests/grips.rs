use atk_mesh::Document;
use serde_json::{Value, json};

fn rig() -> Document {
    let mut d = Document::default();
    d.execute(json!({"command":"rig_set","rig":{"bones":[
 {"name":"A","position":[-1,0,0]},{"name":"B","position":[-1,-1,0],"parent":"A"},{"name":"C","position":[-1,-2,0],"parent":"B"},
 {"name":"D","position":[1,0,0]},{"name":"E","position":[1,-1,0],"parent":"D"},{"name":"F","position":[1,-2,0],"parent":"E"},
 {"name":"Bar","parent":"C","position":[0,-2,0]}]}})).unwrap();
    d.execute(json!({"command":"rig_rotation_limits_set","preferences":{"C":{"pole":[-2,-1,0],"twist_share":0.8}}})).unwrap();
    d
}

fn action() -> Value {
    json!({"command":"animation_set","name":"Lift","clip":{"duration":1,"looping":true,"motion":{"fps":120,"prop":{"bone":"Bar",
 "keys":[{"phase":0,"position":[0,-1,0],"rotation":[0,0,0]},{"phase":0.5,"position":[0,-1.4,0.2],"rotation":[0,15,0]}],
 "grips":{"left":{"chain":["A","B","C"],"palm":[0,-0.1,0],"anchor":[-0.25,0,0]},"right":{"chain":["D","E","F"],"palm":[0,-0.1,0],"anchor":[0.25,0,0],"pole":[2,-1,0]}}}}}})
}

#[test]
fn parented_prop_and_different_spacing() {
    let mut d = rig();
    for width in [0.25, 0.5] {
        let mut edit = action();
        edit["clip"]["motion"]["prop"]["grips"]["right"]["anchor"][0] = json!(width);
        d.execute(edit).unwrap();
        let q = d
            .execute(json!({"command":"query_animation","clip":"Lift","kind":"quality"}))
            .unwrap();
        for side in ["left", "right"] {
            let g = &q["grips"][side];
            assert!(g["gap"]["value"].as_f64().unwrap() < 0.001, "{g}");
            assert!(g["bend"]["value"].as_f64().unwrap() < 0.1, "{g}");
        }
    }
}

#[test]
fn conflicts_and_unreachable() {
    let mut d = rig();
    let mut edit = action();
    edit["clip"]["motion"]["prop"]["relative_to"] = json!("C");
    assert!(d.execute(edit).is_err());
    let mut edit = action();
    edit["clip"]["motion"]["prop"]["keys"][0]["position"] = json!([0, 100, 0]);
    d.execute(edit).unwrap();
    let q = d
        .execute(json!({"command":"query_animation","clip":"Lift","kind":"quality"}))
        .unwrap();
    assert!(q["grips"]["right"]["gap"]["value"].as_f64().unwrap() > 90.);
}

#[test]
fn masked_inertial_transition_and_cycle() {
    let mut d = rig();
    d.execute(action()).unwrap();
    let mut edit = json!({"command":"animation_set","name":"Enter","clip":{"duration":1,"motion":{"mixes":[{"clip":"Lift","mask":{"A":1},"inertial":true,"transition":0.25,"phase":0.1}]}}});
    d.execute(edit.clone()).unwrap();
    let q = d
        .execute(json!({"command":"query_animation","clip":"Enter","kind":"quality"}))
        .unwrap();
    assert!(q["bones"]["B"]["speed"]["value"].as_f64().unwrap() > 0.);
    assert_eq!(q["bones"]["E"]["speed"]["value"], 0.);
    edit["name"] = json!("Lift");
    edit["clip"]["motion"]["mixes"][0]["clip"] = json!("Enter");
    assert!(d.execute(edit).is_err());
}

#[test]
fn a_folded_wrist_is_visible_even_with_perfect_contact() {
    let mut d = rig();
    let mut edit = action();
    let prop = &mut edit["clip"]["motion"]["prop"];
    prop["keys"] = json!([{"phase":0,"position":[0,-1,0],"rotation":[0,0,0]}]);
    prop["grips"]["left"]["rotation"] = json!([0, 0, 180]);
    d.execute(edit).unwrap();
    let q = d
        .execute(json!({"command":"query_animation","clip":"Lift","kind":"quality"}))
        .unwrap();
    let g = &q["grips"]["left"];
    assert!(g["gap"]["value"].as_f64().unwrap() < 1e-6, "{g}");
    assert!(g["bend"]["value"].as_f64().unwrap() > 90., "{g}");
}

#[test]
fn mix_follows_edits_and_protects_its_source() {
    let mut d = rig();
    d.execute(action()).unwrap();
    d.execute(json!({"command":"animation_set","name":"Copy","clip":{"duration":1,"motion":{"mixes":[{"clip":"Lift"}]}}})).unwrap();
    let sample = json!({"command":"animation_sample","clip":"Copy","bones":["Bar"],"time":0});
    let before = d.execute(sample.clone()).unwrap();
    let mut edit = action();
    edit["clip"]["motion"]["prop"]["keys"][0]["position"] = json!([0, -1.3, 0]);
    d.execute(edit).unwrap();
    let after = d.execute(sample).unwrap();
    assert_ne!(before["items"], after["items"]);
    assert!(
        d.execute(json!({"command":"animation_remove","name":"Lift"}))
            .is_err()
    );
}

#[test]
fn relative_ik_inherits_pole_and_tracks_an_independent_bone() {
    let mut d = rig();
    d.execute(json!({"command":"animation_set","name":"Reach","clip":{"duration":1,"motion":{
 "poses":[{"phase":0,"translations":{"D":[0,0,0]}},{"phase":1,"translations":{"D":[0,0,0.5]}}],
 "ik":[{"chain":["A","B","C"],"relative_to":"D","targets":[{"phase":0,"position":[-2,-1,0]}]}]
 }}})).unwrap();
    let q = d
        .execute(json!({"command":"animation_sample","clip":"Reach","bones":["C"],"time":1}))
        .unwrap();
    assert!((q["items"][0]["position"][2].as_f64().unwrap() - 0.5).abs() < 1e-6);
}
