use atk_mesh::Document;
use serde_json::json;

#[test]
fn elliptical_stations_build_one_skin_and_reject_bad_inputs_atomically() {
    let mut doc = Document::empty();
    let help = doc.execute(json!({"command":"help","intent":"continuous helicopter fuselage"})).unwrap();
    let topic = &help["techniques"][0]["read"];
    assert_eq!(topic["topic"], "vehicle-body-surfacing");
    let page = doc.execute(topic.clone()).unwrap();
    assert!(page["text"].as_str().unwrap().contains("object_pair"));
    let loft = json!({"command":"connect","action":"loft","name":"Hull","region":"skin",
        "ellipses":{"axis":"Z","sides":12,"stations":[[0,0,-2,0.25,0.3],[0,0,0,1,0.8],[0,0.1,1,0.5,0.6]]},
        "cap_start":true,"cap_end":true});
    for (key, value) in [
        ("axis", json!("invalid")),
        ("sides", json!(1000)),
        ("stations", json!([[0,0,0,1,1],[0,0,0,1,1]])),
        ("stations", json!([[0,0,0,-1,1],[0,0,1,1,1]])),
    ] {
        let mut invalid = loft.clone();
        invalid["ellipses"][key] = value;
        assert!(doc.execute(invalid).is_err());
    }
    let mut mixed = loft.clone();
    mixed["loops"] = json!([]);
    assert!(doc.execute(mixed).is_err());
    doc.execute(loft).unwrap();
    let saved = doc.execute(json!({"command":"save"})).unwrap();
    assert_eq!(saved["mesh"]["objects"].as_object().unwrap().len(), 1);
    assert_eq!(saved["mesh"]["vertices"].as_object().unwrap().len(), 36);
    assert_eq!(saved["mesh"]["faces"].as_object().unwrap().len(), 68);
    doc.execute(json!({"command":"load","project":saved})).unwrap();
    doc.execute(json!({"command":"regenerate_component","object":1,"region":"skin"})).unwrap();
    let check = doc.execute(json!({"command":"inspect_defects","group_by":"object_pair"})).unwrap();
    assert_eq!(check["complete"], true);
    assert_eq!(check["finding_count"], 0);
}

#[test]
fn mirrored_sections_regenerate_from_saved_guides() {
    let mut doc = Document::empty();
    let help = doc.execute(json!({"command":"help","intent":"automotive car bodywork"})).unwrap();
    assert_eq!(help["techniques"][0]["read"]["topic"], "vehicle-body-surfacing");
    doc.execute(json!({"command":"help","topic":"vehicle-body-surfacing"})).unwrap();

    let front = json!({"command":"form_guide_set","name":"front","points":[[0,1,1],[1,0.9,1],[1.2,0,1]]});
    let back = json!({"command":"form_guide_set","name":"back","points":[[0,1.2,0],[1,1,0],[1.2,0,0]]});
    doc.execute(front.clone()).unwrap();
    doc.execute(back).unwrap();
    let strip = json!({"command":"connect","action":"strip","name":"body","region":"skin","section_guides":["front","back"],"mirror_axis":"x"});
    let mut invalid = strip.clone();
    invalid["mirror_axis"] = json!("y");
    assert!(doc.execute(invalid).is_err());
    doc.execute(strip).unwrap();
    let saved = doc.execute(json!({"command":"save"})).unwrap();
    assert_eq!(saved["mesh"]["vertices"].as_object().unwrap().len(), 10);
    assert_eq!(saved["mesh"]["faces"].as_object().unwrap().len(), 4);
    doc.execute(json!({"command":"load","project":saved})).unwrap();
    doc.execute(json!({"command":"refine","action":"subdivide","source":1,"levels":2,"name":"review","region":"smooth"})).unwrap();

    let mut edited = front;
    edited["points"][1][0] = json!(0.95);
    doc.execute(edited).unwrap();
    let cage = doc.execute(json!({"command":"regenerate_component","object":1,"region":"skin"})).unwrap();
    for x in [-0.95, 0.95] {
        assert!(cage["mesh"]["vertices"].as_object().unwrap().values().any(|v| v == &json!([x,0.9,1.0])));
    }
    let smooth = doc.execute(json!({"command":"regenerate_component","object":2,"region":"smooth"})).unwrap();
    assert_eq!(smooth["operation"]["quads"], 64);
}
