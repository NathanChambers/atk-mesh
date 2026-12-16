use atk_mesh::Document;
use serde_json::json;

#[test]
fn object_context_links_to_existing_data_and_separates_world_targets() {
    let mut doc = Document::empty();
    for x in [0, 3] {
        doc.execute(json!({"command":"object_create_box","name":format!("part {x}"),"min":[x,0,0],"max":[x+1,1,1]})).unwrap();
    }
    doc.execute(json!({"command":"region_define","object":1,"name":"rim","faces":[1]}))
        .unwrap();
    doc.execute(json!({"command":"landmark_set","name":"tip","vertices":[1]}))
        .unwrap();
    doc.execute(json!({"command":"landmark_set","name":"goal","position":[1,2,3]}))
        .unwrap();
    doc.execute(json!({"command":"form_guide_set","name":"section","points":[[0,0,0],[0,1,0]]}))
        .unwrap();
    let revision = doc.revision();
    let result = doc
        .execute(json!({"command":"query_mesh","kind":"objects"}))
        .unwrap();
    let context = &result["items"][0]["available_context"];
    assert_eq!(context["landmarks"]["names"], json!(["tip"]));
    assert_eq!(context["regions"]["names"], json!(["component-1", "rim"]));
    let other = &result["items"][1]["available_context"];
    assert!(other.get("landmarks").is_none());
    assert_eq!(other["regions"]["names"], json!(["component-2"]));
    let world = &result["workspace_context"];
    assert_eq!(world["fixed_landmarks"]["names"], json!(["goal"]));
    assert_eq!(world["form_guides"]["names"], json!(["section"]));
    for group in [
        &context["landmarks"],
        &context["regions"],
        &world["fixed_landmarks"],
        &world["form_guides"],
    ] {
        doc.execute(group["query"].clone()).unwrap();
    }
    assert_eq!(doc.revision(), revision);
}
