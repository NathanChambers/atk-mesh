use atk_mesh::Document;
use serde_json::{Value, json};

fn sheet() -> Document {
    let mut d = Document::empty();
    d.execute(json!({"command":"connect","action":"strip","name":"shell","sections":[[[-2,-2,0],[2,-2,0]],[[-2,2,0],[2,2,0]]]})).unwrap();
    d
}

fn panel(fit: Value) -> Value {
    json!({"command":"object_separate_faces","object":1,"panel":{"name":"insert","guide":"edge","gap":0.04,"normal":[0,0,1],"fit":fit}})
}

fn clean(d: &mut Document) {
    let report = d
        .execute(json!({"command":"inspect_defects","spatial":true,"response":"full"}))
        .unwrap();
    assert_eq!(report["complete"], true);
    assert_eq!(report["total"], 0, "{}", report["items"]);
}

#[test]
fn door_returns_stop_at_beltline_and_glass_follows() {
    let mut d = sheet();
    d.execute(json!({"command":"object_create_box","name":"quarter glass","min":[-0.9,2.02,-0.06],"max":[-0.4,2.8,-0.04]})).unwrap();
    d.execute(json!({"command":"form_guide_set","name":"edge","points":[[-1,2.2,0],[-1,-1,0],[1,-1,0],[1,2.2,0]]})).unwrap();
    let mut cut =
        panel(json!({"thickness":0.08,"returns":[[0.13,1],[0.13,0.95],[0.18,0.95]],"attach":[2]}));
    cut["panel"]["to_boundary"] = json!(true);
    cut["panel"]["origin"] = json!([-1, 0, 0]);
    let reply = d.execute(cut).unwrap();
    let info = &reply["operation"];
    assert_eq!(info["panel"]["closed"], false);
    assert_eq!(info["fit"]["insert"], 3);
    assert_eq!(
        reply["mesh"]["objects"]["3"]["origin"],
        json!([-1., 0., 0.])
    );
    clean(&mut d);
    let group = &info["fit"]["group"]["collection"];
    let moved = d
        .execute(json!({"command":"object_move","collection":group,"value":[0,0,0.2]}))
        .unwrap();
    for key in ["2", "3"] {
        let vertex = reply["mesh"]["objects"][key]["vertices"][0].to_string();
        let z = |v: &Value| v["mesh"]["vertices"][&vertex][2].as_f64().unwrap();
        assert!((z(&moved) - z(&reply) - 0.2).abs() < 1e-8);
    }
}

#[test]
fn closed_flap_preserves_gap_and_rejects_invalid_returns() {
    let mut d = sheet();
    d.execute(json!({"command":"form_guide_set","name":"edge","closed":true,"points":[[-1,-1,0],[1,-1,0],[1,1,0],[-1,1,0]]})).unwrap();
    let before = d.execute(json!({"command":"save"})).unwrap();
    assert!(d.execute(panel(json!({"returns":[[0.1,-1]]}))).is_err());
    assert_eq!(before, d.execute(json!({"command":"save"})).unwrap());
    let reply = d
        .execute(panel(
            json!({"thickness":0.05,"returns":[[0.15,1]],"floor":true}),
        ))
        .unwrap();
    let p = &reply["operation"]["panel"];
    assert_eq!(p["closed"], true);
    assert!((p["measured"]["minimum"].as_f64().unwrap() - 0.04).abs() < 1e-8);
    clean(&mut d);
}

#[test]
fn offset_projects_all_layers_and_keeps_visible_rim_front_facing() {
    let mut d = sheet();
    d.execute(json!({"command":"shade_smooth","object":1,"angle":60}))
        .unwrap();
    d.execute(json!({"command":"form_guide_set","name":"edge","closed":true,"points":[[-0.4,-0.3,0],[0.4,-0.3,0],[0.4,0.3,0],[-0.4,0.3,0]]})).unwrap();
    let mut cut = panel(
        json!({"thickness":0.02,"inset":0.01,"returns":[[0.12,1]],"floor":true,
        "trim":[{"name":"seal","profile":[[0.001,0.98],[0.025,0.98]]}]}),
    );
    cut["panel"]["offset"] = json!([0, 1, 0]);
    let reply = d.execute(cut).unwrap();
    let mesh = &reply["mesh"];
    for id in reply["operation"]["panel"]["inner"].as_array().unwrap() {
        let v = &mesh["vertices"][id.to_string()];
        assert!(v[1].as_f64().unwrap() > 0.6);
        assert!((v[2].as_f64().unwrap() + 0.01).abs() < 1e-9);
    }
    for id in mesh["objects"]["3"]["vertices"].as_array().unwrap() {
        assert!(mesh["vertices"][id.to_string()][1].as_f64().unwrap() > 0.6);
    }
    let normals = mesh["panel_normals"].as_object().unwrap();
    assert!(!normals.is_empty());
    for n in normals.values().flat_map(|row| row.as_array().unwrap()) {
        assert_eq!(n[2], 1.);
    }
    clean(&mut d);
}
