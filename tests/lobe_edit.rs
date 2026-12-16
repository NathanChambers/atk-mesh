use atk_mesh::Document;
use serde_json::{Value, json};

fn geometry_tip(doc: &mut Document) -> Value {
    let rows = doc
        .execute(json!({"command":"query_mesh","kind":"vertices","object":1}))
        .unwrap();
    let vertices = rows["items"].as_array().unwrap();
    let front = vertices
        .iter()
        .filter(|v| v["position"][2].as_f64().unwrap() >= 0.0);
    let tip = front
        .min_by(|a, b| {
            let y = |v: &Value| v["position"][1].as_f64().unwrap();
            y(a).total_cmp(&y(b))
        })
        .unwrap();
    tip["id"].clone()
}

fn replay(annotated: bool) -> Value {
    let mesh: Value = serde_json::from_str(include_str!("fixtures/lobe-geometry.json")).unwrap();
    let mut doc = Document::empty();
    doc.execute(json!({"command":"load","project":{"version":1,"mesh":mesh}}))
        .unwrap();
    doc.execute(json!({"command":"query_mesh","kind":"objects"}))
        .unwrap();
    let tip = if annotated {
        doc.execute(json!({"command":"landmark_set","name":"lobule tip","vertices":[11]}))
            .unwrap();
        let saved = doc.execute(json!({"command":"save"})).unwrap();
        doc = Document::empty();
        doc.execute(json!({"command":"load","project":saved}))
            .unwrap();
        let result = doc
            .execute(json!({"command":"query_landmarks","names":["lobule tip"]}))
            .unwrap();
        result["landmarks"][0]["vertices"][0].clone()
    } else {
        geometry_tip(&mut doc)
    };

    let before = doc.execute(json!({"command":"save"})).unwrap();
    let revision = doc.revision();
    doc.execute(
        json!({"command":"shape_region","object":1,"vertices":[tip],"revision":revision,
        "radius":0.012,"delta":[0,-0.003,0],"validate_faces":true}),
    )
    .unwrap();
    let after = doc.execute(json!({"command":"save"})).unwrap();
    let original = &before["mesh"]["vertices"];
    let edited = &after["mesh"]["vertices"];
    assert_eq!(before["mesh"]["faces"], after["mesh"]["faces"]);
    assert_eq!(
        original.as_object().unwrap().len(),
        edited.as_object().unwrap().len()
    );
    let drop_mm = |id: &str| {
        let a = &original[id];
        let b = &edited[id];
        assert_eq!(a[0], b[0]);
        assert_eq!(a[2], b[2]);
        (a[1].as_f64().unwrap() - b[1].as_f64().unwrap()) * 1000.0
    };
    for id in ["1", "2", "3", "4", "5", "6", "13", "14", "15"] {
        assert_eq!(original[id], edited[id], "unexpected motion at {id}");
    }
    assert!((drop_mm("11") - 3.0).abs() < 1e-8);
    assert!(drop_mm("10") > drop_mm("7"));
    assert!(drop_mm("10") < 3.0);
    assert!(drop_mm("8") > 0.0 && drop_mm("8") < 3.0);
    assert_eq!(drop_mm("10"), drop_mm("12"));
    assert_eq!(drop_mm("7"), drop_mm("9"));
    println!(
        "annotated={annotated}, tip {:.2} mm, edge {:.2} mm, centre {:.2} mm",
        drop_mm("11"),
        drop_mm("10"),
        drop_mm("8")
    );
    doc.execute(json!({"command":"undo"})).unwrap();
    assert_eq!(
        doc.execute(json!({"command":"save"})).unwrap()["mesh"],
        before["mesh"]
    );
    edited.clone()
}

#[test]
fn extend_lobe_without_touching_adjacent_surface() {
    assert_eq!(replay(true), replay(false));
}
