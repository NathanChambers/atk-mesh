use atk_mesh::Document;
use serde_json::json;

#[test]
fn pressing_is_closed_symmetric_and_rejects_collapsed_stages() {
    let mut doc = Document::empty();
    let mut req = json!({"command":"extrude_polygon","name":"Plate","axis":"Z","depth":1,
        "points":[[-2,-2],[2,-2],[2,2],[-2,2]],"bevel":0.1,
        "pressing":{"points":[[-1,-1],[-1,1],[1,1],[1,-1]],"profile":[[0.1,0.05],[0.2,0.1]]}});
    let result = doc.execute(req.clone()).unwrap();
    assert_eq!(result["validation"]["boundary_edges"], 0);
    assert_eq!(result["validation"]["non_manifold_edges"], 0);
    let snapshot = doc.execute(json!({"command":"save"})).unwrap();
    let points = snapshot["mesh"]["vertices"].as_object().unwrap();
    for height in [0.1_f64, 0.9] {
        assert_eq!(
            points
                .values()
                .filter(|v| (v[2].as_f64().unwrap() - height).abs() < 1e-8
                    && v[0].as_f64().unwrap().abs() < 1.0)
                .count(),
            4
        );
    }
    req["name"] = json!("Bad");
    for profile in [
        json!([[1.2, 0.1]]),
        json!([[0.1, 0.5]]),
        json!([[0.2, 0.1], [0.1, 0.1]]),
    ] {
        req["pressing"]["profile"] = profile;
        assert!(doc.execute(req.clone()).is_err());
        assert_eq!(snapshot, doc.execute(json!({"command":"save"})).unwrap());
    }
}
