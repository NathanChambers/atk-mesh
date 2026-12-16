use atk_mesh::Document;
use serde_json::{Value, json};

fn case() -> (Document, Value) {
    let mut data: Value = serde_json::from_str(include_str!("fixtures/fold-fit.json")).unwrap();
    let mut doc = Document::empty();
    let disk=doc.execute(json!({"command":"surface_add","name":"disk","points":data["points"],"polygons":data["polygons"]})).unwrap();
    data["guide"]["command"] = json!("form_guide_set");
    data["guide"]["name"] = json!("Contour");
    doc.execute(data["guide"].clone()).unwrap();
    let plan = json!({"command":"preview_patch","object":1,"faces":disk["operation"]["created_faces"],"feature":"fold","ridge_patch":data["ridge_patch"]});
    (doc, plan)
}

#[test]
fn failed_outline_recovers_and_replays() {
    let (mut doc, mut plan) = case();
    let before = doc.execute(json!({"command":"save"})).unwrap();
    assert!(doc.execute(plan.clone()).is_err());
    plan["fit_sheet"] = json!(true);
    let p = doc.execute(plan).unwrap();
    assert_eq!(before, doc.execute(json!({"command":"save"})).unwrap());
    let trials = p["fit"]["trials"].as_array().unwrap();
    assert!(trials[0]["error"].is_string());
    let scores: Vec<_> = trials.iter().filter_map(|v| v["score"].as_f64()).collect();
    assert!(scores.len() > 1);
    assert_eq!(
        p["fit"]["score"],
        json!(scores.into_iter().reduce(f64::min).unwrap())
    );
    assert!(p["apply"].get("fit_sheet").is_none());
    assert!(
        p["apply"]["ridge_patch"]["fields"][0]["depth"]
            .as_f64()
            .unwrap()
            > 0.
    );
    doc.execute(p["apply"].clone()).unwrap();
    let after = doc.execute(json!({"command":"save"})).unwrap();
    for (i, v) in p["created_vertices"].as_array().unwrap().iter().enumerate() {
        assert_eq!(after["mesh"]["vertices"][v.to_string()], p["interior"][i]);
    }
    for v in p["boundary"].as_array().unwrap() {
        assert_eq!(
            before["mesh"]["vertices"][v.to_string()],
            after["mesh"]["vertices"][v.to_string()]
        );
    }
    assert!(doc.execute(p["apply"].clone()).is_err());
}

#[test]
fn invalid_input_cannot_trigger_repair() {
    let (mut doc, mut plan) = case();
    plan["fit_sheet"] = json!(true);
    plan["ridge_patch"]["sheet"]["columns"] = json!(0);
    assert!(doc.execute(plan).unwrap_err().contains("grid side"));
}

#[test]
fn thick_return_adapts_without_editing_the_guide() {
    let (mut doc, mut plan) = case();
    let mut data: Value = serde_json::from_str(include_str!("fixtures/fold-fit.json")).unwrap();
    let guide = &mut data["guide"];
    guide["command"] = json!("form_guide_set");
    guide["name"] = json!("Contour");
    for width in guide["thickness"]["widths"].as_array_mut().unwrap() {
        *width = json!(width.as_f64().unwrap() * 3.8);
    }
    doc.execute(guide.clone()).unwrap();
    let before = doc.execute(json!({"command":"save"})).unwrap();
    plan["fit_sheet"] = json!(true);
    let p = doc.execute(plan).unwrap();
    let scale = p["apply"]["ridge_patch"]["sheet"]["thickness_scale"]
        .as_f64()
        .unwrap();
    assert!((0.7..1.).contains(&scale));
    doc.execute(p["apply"].clone()).unwrap();
    let after = doc.execute(json!({"command":"save"})).unwrap();
    assert_eq!(before["mesh"]["form_guides"], after["mesh"]["form_guides"]);
}
