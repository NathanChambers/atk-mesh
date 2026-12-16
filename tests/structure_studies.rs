use atk_mesh::Document;
use serde_json::{Value, json};
use std::{fs, path::Path};

fn commands(label: &str) -> Vec<Value> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/structures")
        .join(format!("{label}.json"));
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

fn play(d: &mut Document, commands: Vec<Value>) -> Value {
    let mut result = Value::Null;
    for command in commands {
        result = d.execute(command).unwrap();
    }
    result["operation"].clone()
}

#[test]
fn surface_guides_make_low_pole_cages() {
    for label in ["ear", "face"] {
        let mut doc = Document::empty();
        doc.execute(commands(label)[0].clone()).unwrap();
        let result = play(&mut doc, commands(&format!("{label}-flow")));
        let q = &result["quality"];
        assert!(q["poles"].as_u64().unwrap() <= 12);
        assert_eq!(q["faces"], q["quads"]);
        assert!(result["layout"]["regions"].as_array().unwrap().len() > 30);
        assert!(q["aspect_p95"].as_f64().unwrap() < 5.);
    }
}

#[test]
fn structural_studies_survive_reload() {
    for label in ["chair", "housing", "face", "hand", "ear", "boot"] {
        let mut doc = Document::empty();
        let result = play(&mut doc, commands(label));
        let quality = &result["quality"];
        assert_eq!(quality["faces"], quality["quads"]);
        assert!(quality["aspect_p95"].as_f64().unwrap() < 2.1);
        let fit = &result["fit"];
        assert!(
            fit["subdivision_after"]["rms"].as_f64().unwrap()
                <= fit["subdivision_before"]["rms"].as_f64().unwrap()
        );
        let saved = doc.execute(json!({"command":"save"})).unwrap();
        let mut copy = Document::empty();
        copy.execute(json!({"command":"load","project":saved}))
            .unwrap();
        copy.execute(json!({"command":"query_mesh","kind":"objects"}))
            .unwrap();
        let inspection = copy
            .execute(json!({"command":"inspect_structure","name":label}))
            .unwrap();
        assert_eq!(inspection["output"]["externally_edited"], false);
        assert_eq!(inspection["dirty"], false);
        assert_eq!(inspection["solution"]["feasible"], true);
    }
}
