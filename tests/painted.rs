use atk_mesh::Document;
use serde_json::json;

#[test]
fn convex_highlights_are_optional_and_bounded() {
    let mut doc = Document::default();
    let mut paint = json!({"command":"vertex_color_shade","direction":[0,1,0],
        "ambient":0.5,"strength":0,"cavity":0.6});
    let query = json!({"command":"query_vertex_colors","ids":[5]});
    doc.execute(paint.clone()).unwrap();
    assert_eq!(
        doc.execute(query.clone()).unwrap()["items"][0]["color"],
        json!([0.5, 0.5, 0.5])
    );
    paint["edge_light"] = json!(1);
    doc.execute(paint.clone()).unwrap();
    let color = &doc.execute(query).unwrap()["items"][0]["color"];
    assert!(color[0].as_f64().unwrap() > color[2].as_f64().unwrap());
    paint["cavity"] = json!(1.1);
    assert!(doc.execute(paint).is_err());
}
