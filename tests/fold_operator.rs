//! Score an operator delivery against the fixed host, independently of the construction script.
use atk_mesh::Document;
use serde_json::{Value, json};
use std::{collections::BTreeSet, env, fs};

fn open(project: Value) -> Document {
    let mut doc = Document::empty();
    doc.execute(json!({"command":"load","project":project}))
        .unwrap();
    doc.execute(json!({"command":"query_mesh","kind":"objects"}))
        .unwrap();
    doc
}

fn defects(doc: &mut Document, object: u64) -> Value {
    let report=doc.execute(json!({"command":"inspect_defects","object":object,"response":"full","max_pairs":2000000})).unwrap();
    json!({"complete":report["complete"],"total":report["total"]})
}

#[test]
#[ignore = "Set ATK_FOLD_INPUTS to the benchmark directory and ATK_FOLD_RESULT to the operator project.json"]
fn score_delivery() {
    let inputs = std::path::PathBuf::from(env::var("ATK_FOLD_INPUTS").expect("ATK_FOLD_INPUTS"));
    let read = |name| serde_json::from_slice(&fs::read(inputs.join(name)).unwrap()).unwrap();
    let host: Value = read("host.json");
    let selection: Value = read("selection.json");
    let mut original = open(host.clone());
    let disk = original
        .execute(json!({"command":"inspect_patch","object":1,"faces":selection["faces"]}))
        .unwrap();
    let path = env::var("ATK_FOLD_RESULT").expect("ATK_FOLD_RESULT");
    let project: Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    let mut doc = open(project.clone());
    let old = &host["mesh"];
    let new = &project["mesh"];
    let removed: BTreeSet<u64> = serde_json::from_value(selection["faces"].clone()).unwrap();
    let mut exterior = BTreeSet::new();
    for (id, face) in old["faces"].as_object().unwrap() {
        let key = id.parse::<u64>().unwrap();
        if removed.contains(&key) {
            continue;
        }
        assert_eq!(&new["faces"][id], face, "outside face {id}");
        for vertex in face.as_array().unwrap() {
            let v = vertex.to_string();
            assert_eq!(
                old["vertices"][&v], new["vertices"][&v],
                "outside vertex {v}"
            );
        }
        exterior.insert(key);
    }
    let faces: Vec<_> = new["faces"]
        .as_object()
        .unwrap()
        .keys()
        .map(|id| id.parse::<u64>().unwrap())
        .filter(|id| !exterior.contains(id))
        .collect();
    let patch = doc
        .execute(json!({"command":"inspect_patch","object":1,"faces":faces}))
        .unwrap();
    assert_eq!(disk["boundary"], patch["boundary"]);
    let quality = doc
        .execute(json!({"command":"inspect_topology","object":1,"faces":faces}))
        .unwrap();
    let library = doc.execute(json!({"command":"query_surfaces"})).unwrap();
    let base = defects(&mut doc, 1);
    doc.execute(json!({"command":"subdivision_surface","source":1,"name":"Check","levels":1}))
        .unwrap();
    let subdivided = defects(&mut doc, 2);
    let report = json!({"quality":quality,"base":base,"subdivision":subdivided,"boundary":disk["boundary"],"features":library["features"].as_array().unwrap().len()});
    println!("{report}");
    for d in [base, subdivided] {
        assert_eq!(d["complete"], true);
        assert_eq!(d["total"], 0);
    }
}
