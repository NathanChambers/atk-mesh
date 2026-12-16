use atk_mesh::Document;
use serde_json::json;

#[test]
fn closed_rows_wrap_without_duplicate_vertices() {
    let mut doc = Document::empty();
    let rows: Vec<_> = (0..6)
        .map(|z| [[0, 0, z], [1, 0, z], [1, 1, z], [0, 1, z]])
        .collect();
    doc.execute(json!({"command":"quad_strip","name":"rim","closed":true,"sections":rows}))
        .unwrap();
    let saved = doc.execute(json!({"command":"save"})).unwrap();
    let mesh = &saved["mesh"];
    assert_eq!(mesh["vertices"].as_object().unwrap().len(), 24);
    assert_eq!(mesh["faces"].as_object().unwrap().len(), 20);
    assert_eq!(mesh["faces"]["20"], json!([20, 17, 21, 24]));
}

#[test]
fn shared_middle_row_and_invalid_tail() {
    let mut doc = Document::empty();
    let mut strip = json!({"command":"quad_strip","name":"fold","sections":[[[0,0,0],[1,0,0]],[[0,1,0],[1,1,0]],[[0,2,0],[1,2,0]]]});
    let result = doc.execute(strip.clone()).unwrap();
    assert_eq!(
        result["operation"]["rings"],
        json!([[1, 2], [3, 4], [5, 6]])
    );
    let saved = doc.execute(json!({"command":"save"})).unwrap();
    assert_eq!(saved["mesh"]["faces"]["1"], json!([1, 2, 4, 3]));
    assert_eq!(saved["mesh"]["faces"]["2"], json!([3, 4, 6, 5]));
    let revision = doc.revision();
    strip["sections"][2] = json!([[0, 2, 0]]);
    assert!(doc.execute(strip).is_err());
    assert_eq!(doc.revision(), revision);
}
