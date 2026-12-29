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
    assert_eq!(info["fit"]["measured"], info["panel"]["measured"]);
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
    let operation = &reply["operation"];
    let before = operation["panel"]["measured"]["minimum"].as_f64().unwrap();
    let after = operation["fit"]["measured"]["minimum"].as_f64().unwrap();
    assert!((before - 0.04).abs() < 1e-9);
    assert!((after - 0.04_f64.hypot(0.01)).abs() < 1e-9);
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

#[test]
fn bonnet_inherits_the_arch_and_reports_the_fitted_gap() {
    let mut d = Document::empty();
    let sections: Vec<_> = [(-1., 0.52), (-0.62, 0.56), (-0.4, 0.92),
                            (0.4, 0.92), (0.62, 0.56), (1., 0.52)]
        .into_iter()
        .map(|(x, y)| [[x,1.2,0.], [x,1.2,0.85], [x,1.15,0.95], [x,1.06,1.], [x,y,1.]])
        .collect();
    d.execute(json!({"command":"connect","action":"strip","name":"Shoulder","sections":sections})).unwrap();
    d.execute(json!({"command":"form_guide_set","name":"shut","points":[
        [-0.32,0.68,1],[-0.32,0.99,1],[-0.52,1.04,1],[-0.52,1.2,0.23],
        [0.56,1.2,0.23],[0.56,1.02,1],[0.31,0.98,1],[0.31,0.67,1]
    ]})).unwrap();
    let help = d.execute(json!({"command":"help","intent":"extract bonnet at wheel arch"})).unwrap();
    let read = &help["techniques"][0]["read"];
    assert_eq!(read["topic"], "curved-panel-cuts");
    let page = d.execute(read.clone()).unwrap();
    let example = page["text"].as_str().unwrap().lines()
        .find(|line| line.contains("\"Bonnet\"")).unwrap();
    let cut: Value = serde_json::from_str(example).unwrap();
    let finish = d.execute(json!({"command":"help","intent":"rolled lip folded returns"})).unwrap();
    let guide = d.execute(finish["techniques"][0]["read"].clone()).unwrap();
    let mut profiles = 0;
    for line in guide["text"].as_str().unwrap().lines().filter(|line| line.starts_with("{\"returns\"")) {
        let fragment: Value = serde_json::from_str(line).unwrap();
        let mut variant = cut.clone();
        variant["panel"]["fit"]["returns"] = fragment["returns"].clone();
        let result = d.execute(variant).unwrap();
        let count = result["operation"]["panel"]["outer"].as_array().unwrap().len();
        let rows = fragment["returns"].as_array().unwrap().len();
        assert_eq!(result["operation"]["fit"]["return_edge"].as_array().unwrap().len(), count);
        let outer = &result["operation"]["panel"]["outer"][0];
        let last = &result["operation"]["fit"]["return_edge"][0];
        let point = |id: &Value| &result["mesh"]["vertices"][id.to_string()];
        let projection = |v: &Value| (v[1].as_f64().unwrap() + v[2].as_f64().unwrap()) / 2_f64.sqrt();
        let depth = projection(point(outer)) - projection(point(last));
        assert!((depth - fragment["returns"][rows - 1][0].as_f64().unwrap()).abs() < 1e-9);
        clean(&mut d);
        profiles += 1;
        d.execute(json!({"command":"undo"})).unwrap();
    }
    assert_eq!(profiles, 3);
    let result = d.execute(cut).unwrap();
    let op = &result["operation"];
    assert_eq!(op["panel"]["closed"], false);
    let before = op["panel"]["measured"]["minimum"].as_f64().unwrap();
    let after = op["fit"]["measured"]["minimum"].as_f64().unwrap();
    assert!((before - 0.008).abs() < 1e-9);
    assert!(after > 0.0069 && after < 0.0091);
    let rim = op["panel"]["inner"].as_array().unwrap();
    for id in [rim.first().unwrap(), rim.last().unwrap()] {
        let p = &result["mesh"]["vertices"][id.to_string()];
        assert!((p[1].as_f64().unwrap() - (0.92 - 0.001 / 2_f64.sqrt())).abs() < 1e-9);
    }
    assert_eq!(op["fit"]["return_edge"].as_array().unwrap().len(),
               op["panel"]["outer"].as_array().unwrap().len());
    assert_eq!(d.execute(json!({"command":"query_boundaries","object":2})).unwrap()["total"], 0);
    clean(&mut d);
}
