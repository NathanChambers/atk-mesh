use atk_mesh::Document;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

#[test]
fn eyelid_to_cheek_redirects_two_pairs_of_loops() {
    let mut doc = Document::empty();
    for (name, radius) in [
        ("rim", 1.0),
        ("socket", 1.3),
        ("cheek", 2.4),
        ("outer", 2.7),
    ] {
        let points: Vec<_> = (0..64)
            .map(|i| {
                let t = std::f64::consts::TAU * i as f64 / 64.0;
                let x = radius * t.cos();
                let y = radius * 0.72 * t.sin();
                [x, y, 0.07 * x * x + 0.02 * y * y]
            })
            .collect();
        doc.execute(json!({"command":"form_guide_set","name":name,"closed":true,"points":points}))
            .unwrap();
    }
    let first = doc
        .execute(
            json!({"command":"quad_strip","name":"Orbit","guides":["rim","socket"],"segments":16}),
        )
        .unwrap();
    let target = &first["operation"]["object"];
    let socket = &first["operation"]["rings"][1];
    let transition = doc.execute(json!({"command":"quad_strip","object":target,"mode":"append","guides":[socket,"cheek"],"segments":[16,12],"reductions":[2,10]})).unwrap();
    let cheek = &transition["operation"]["rings"][1];
    doc.execute(json!({"command":"quad_strip","object":target,"mode":"append","guides":[cheek,"outer"],"segments":12})).unwrap();
    let saved = doc.execute(json!({"command":"save"})).unwrap();
    let faces = saved["mesh"]["faces"].as_object().unwrap();
    let mut neighbors = BTreeMap::<u64, BTreeSet<u64>>::new();
    for face in faces.values() {
        let ids: Vec<u64> = serde_json::from_value(face.clone()).unwrap();
        assert_eq!(ids.len(), 4);
        for i in 0..4 {
            neighbors
                .entry(ids[i])
                .or_default()
                .extend([ids[(i + 1) % 4], ids[(i + 3) % 4]]);
        }
    }
    assert_eq!(faces.len(), 58);
    assert_eq!(neighbors.values().filter(|v| v.len() == 5).count(), 2);
    assert_eq!(neighbors.values().map(BTreeSet::len).max(), Some(5));
    let report = doc
        .execute(json!({"command":"inspect_defects","object":target}))
        .unwrap();
    assert_eq!(report["complete"], true);
    assert_eq!(report["total"], 0);
    assert_eq!(report["topology"]["boundary_edges"], 28);
}

#[test]
fn open_guides_snap_and_warped_quad_round_trips() {
    let mut doc = Document::empty();
    let reference = doc.execute(json!({"command":"surface_add","name":"Blockout","points":[[-2,-2,0],[2,-2,0],[2,2,0],[-2,2,0]],"polygons":[[0,1,2,3]]})).unwrap();
    for (name, y) in [("upper", 0), ("lower", 1)] {
        doc.execute(
            json!({"command":"form_guide_set","name":name,"points":[[-1,y,0.2],[1,y,0.2]]}),
        )
        .unwrap();
    }
    let strip = doc.execute(json!({"command":"quad_strip","name":"Projected","guides":["upper","lower"],"segments":[2,4],"reductions":[0],"snap_object":reference["operation"]["object"]})).unwrap();
    let saved = doc.execute(json!({"command":"save"})).unwrap();
    for id in strip["operation"]["vertices"].as_array().unwrap() {
        assert_eq!(saved["mesh"]["vertices"][id.to_string()][2], 0.0);
    }
    let warped = doc.execute(json!({"command":"surface_add","name":"Warped","points":[[0,0,2],[1,0,2],[1,1,2.2],[0,1,2]],"polygons":[[0,1,2,3]]})).unwrap();
    let face = &warped["operation"]["created_faces"][0];
    let object = &warped["operation"]["object"];
    let patch = doc
        .execute(json!({"command":"inspect_patch","object":object,"face":face}))
        .unwrap();
    let result = doc.execute(json!({"command":"replace_patch","object":object,"face":face,"curved_quads":true,"boundary":patch["boundary"],"polygons":[[0,1,2,3]]})).unwrap();
    assert_eq!(result["operation"]["boundary_vertices_moved"], 0);
    assert_ne!(result["operation"]["created_faces"], Value::Null);
}
