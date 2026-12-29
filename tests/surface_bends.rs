use atk_mesh::Document;
use serde_json::{Value, json};

fn patch() -> Document {
    let mut doc = Document::empty();
    let mut points = Vec::new();
    let mut polygons = Vec::new();
    for i in 0..49 {
        points.push(json!([i % 7, i / 7, if i == 24 { 0.8 } else { 0.0 }]));
        if i % 7 < 6 && i < 42 {
            polygons.push(json!([i, i + 1, i + 8, i + 7]));
        }
    }
    doc.execute(
        json!({"command":"surface_add","name":"Patch","points":points,"polygons":polygons}),
    )
    .unwrap();
    doc
}

fn state(doc: &mut Document) -> Value {
    doc.execute(json!({"command":"inspect"})).unwrap()["mesh"].clone()
}

#[test]
fn fair_patch_is_bounded_pinned_and_previewable() {
    let mut doc = patch();
    let before = state(&mut doc);
    let inspect = json!({"command":"inspect_surface_bends","object":1,"levels":2});
    let bends = doc.execute(inspect.clone()).unwrap();
    assert_eq!(bends["candidates"][0]["vertex"], 25, "{bends}");
    let preview=doc.execute(json!({"command":"refine","action":"fair","object":1,"vertices":[1,24,25,26],"pinned":[24,26],"max_move":0.2,"preview":true})).unwrap();
    assert_eq!(state(&mut doc), before);
    assert_eq!(preview["apply"]["revision"], bends["revision"]);
    let result = doc.execute(preview["apply"].clone()).unwrap();
    let op = &result["operation"];
    assert_eq!(op["moved_vertices"], 1, "{op}");
    assert!(op["max_displacement"].as_f64().unwrap() <= 0.2 + 1e-10);
    let mut after = state(&mut doc);
    assert!(after["vertices"]["25"][2].as_f64().unwrap() < 0.8);
    after["vertices"]["25"] = before["vertices"]["25"].clone();
    assert_eq!(before, after);
    let fixed = doc.execute(inspect).unwrap();
    assert!(
        fixed["candidates"][0]["turn_degrees"].as_f64().unwrap()
            < bends["candidates"][0]["turn_degrees"].as_f64().unwrap()
    );
    assert!(doc.execute(preview["apply"].clone()).is_err());
}

#[test]
fn fair_requires_an_explicit_patch_and_budget() {
    let mut doc = patch();
    let before = state(&mut doc);
    for (vertices, limit) in [(vec![], 1.), (vec![1], 1.), (vec![25], 0.), (vec![99], 1.)] {
        assert!(doc.execute(json!({"command":"refine","action":"fair","object":1,"vertices":vertices,"max_move":limit})).is_err());
    }
    assert_eq!(before, state(&mut doc));
}

#[test]
fn surface_refinement_help_exposes_the_public_commands() {
    let mut doc = Document::empty();
    let help = doc
        .execute(json!({"command":"help","intent":"surface refinement"}))
        .unwrap();
    let card = &help["techniques"][0];
    assert!(
        card["commands"]
            .to_string()
            .contains("inspect_surface_bends"),
        "{card}"
    );
    assert!(card["actions"].to_string().contains("fair"), "{card}");
    let topic = doc.execute(card["read"].clone()).unwrap();
    assert!(topic["text"].as_str().unwrap().contains("max_move"));
}

#[test]
fn current_surface_and_flat_patches_need_no_subdivision() {
    let mut doc = patch();
    let inspect = json!({"command":"inspect_surface_bends","object":1,"levels":0});
    let report = doc.execute(inspect.clone()).unwrap();
    assert_eq!(report["candidates"][0]["vertex"], 25);
    doc.execute(
        json!({"command":"move_vertices","object":1,"offsets":[{"vertex":25,"delta":[0,0,-0.8]}]}),
    )
    .unwrap();
    let report = doc.execute(inspect).unwrap();
    assert_eq!(report["candidates"], json!([]));
    assert!(
        doc.execute(
            json!({"command":"refine","action":"fair","object":1,"vertices":[25],"max_move":0.1})
        )
        .is_err()
    );
}
