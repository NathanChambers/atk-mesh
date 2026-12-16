use atk_mesh::Document;
use serde_json::{Value, json};

#[test]
fn measures_and_shapes_a_section_without_changing_topology() {
    let mut document = Document::empty();
    let created = document
        .execute(json!({
            "command":"object_create_box","name":"Section fixture","min":[-2,-3,-1],"max":[2,3,1]
        }))
        .unwrap();
    let object = created["operation"]["object"].clone();
    let mut request = json!({
        "command":"inspect_section","object":object,"origin":[0,0,0],
        "normal":[0,-1,0],"width_axis":[1,0,0],"svg":true
    });
    let initial = document.execute(request.clone()).unwrap();
    assert_eq!(initial["width"], 4.0);
    assert_eq!(initial["depth"], 2.0);
    assert_eq!(initial["contours"].as_array().unwrap().len(), 1);
    assert_eq!(initial["contours"][0]["closed"], true);
    assert!(initial["svg"].as_str().unwrap().contains("<polygon"));

    request["origin"] = json!([0, 3, 0]);
    let cap = document.execute(request.clone()).unwrap();
    assert_eq!(cap["contours"].as_array().unwrap().len(), 1);
    assert_eq!(cap["contours"][0]["points"].as_array().unwrap().len(), 4);
    request["origin"] = json!([0, 4, 0]);
    let outside = document.execute(request.clone()).unwrap();
    assert_eq!(outside["contours"], json!([]));
    assert!(outside["bounds"].is_null());

    let saved = document.execute(json!({"command":"save"})).unwrap();
    let vertices: Vec<_> = saved["mesh"]["vertices"]
        .as_object()
        .unwrap()
        .keys()
        .map(|key| key.parse::<u64>().unwrap())
        .collect();
    let edit = document
        .execute(json!({
            "command":"shape_section","object":object,"vertices":vertices,
            "origin":[0,0,0],"normal":[0,-1,0],"width_axis":[1,0,0],
            "depth_scale":2.0,"depth_offset":0.5
        }))
        .unwrap();
    assert_eq!(edit["operation"]["moved_vertices"], 8);
    request["origin"] = json!([0, 0, 0]);
    let shaped = document.execute(request.clone()).unwrap();
    assert_eq!(shaped["width"], 4.0);
    assert_eq!(shaped["depth"], 4.0);
    assert_eq!(shaped["bounds"], json!([[-2.0, -1.5], [2.0, 2.5]]));
    assert!(shaped["revision"].as_u64().unwrap() > initial["revision"].as_u64().unwrap());

    let after = document.execute(json!({"command":"save"})).unwrap();
    assert_eq!(after["mesh"]["faces"], saved["mesh"]["faces"]);
    assert_eq!(vertex_ids(&after), vertex_ids(&saved));
}

fn vertex_ids(project: &Value) -> Vec<&String> {
    project["mesh"]["vertices"]
        .as_object()
        .unwrap()
        .keys()
        .collect()
}

#[test]
fn layered_section_keeps_explosion_out_of_measurements() {
    let mut doc = Document::empty();
    for z in [0, 3] {
        doc.execute(json!({"command":"object_create_box","name":format!("layer {z}"),"min":[-1,-1,z],"max":[1,1,z+1]})).unwrap();
    }
    let revision = doc.revision();
    let mut cut = json!({"command":"inspect_section","object":1,"neighbors":[2],"normal":[0,-1,0],"width_axis":[1,0,0],"origin":[0,0,0],"probe":0,"svg":true});
    let assembled = doc.execute(cut.clone()).unwrap();
    let crossings = assembled["probe"]["crossings"].as_array().unwrap();
    assert_eq!(crossings.len(), 4);
    assert_eq!(crossings[2]["object"], 2);
    assert_eq!(crossings[2]["spacing"], 2.0);
    cut["explode"] = json!(2);
    let spread = doc.execute(cut.clone()).unwrap();
    assert_ne!(assembled["svg"], spread["svg"]);
    assert_eq!(assembled["contours"], spread["contours"]);
    assert_eq!(assembled["probe"], spread["probe"]);
    cut["neighbors"] = json!([1]);
    assert!(doc.execute(cut).is_err());
    assert_eq!(doc.revision(), revision);
}

#[test]
fn neighborhood_finds_face_interiors_and_reports_bends() {
    let mut doc = Document::default();
    let revision = doc.revision();
    let corner = doc.execute(json!({"command":"query_mesh","kind":"vertices","ids":[1]})).unwrap();
    let p = &corner["items"][0]["position"];
    let local = doc.execute(json!({"command":"query_neighborhood","center":p,"radius":0.001,"limit":1})).unwrap();
    assert_eq!(local["total"], 3);
    assert_eq!(local["next_offset"], 1);
    assert_eq!(local["vertices"].as_object().unwrap().len(), 4);
    assert_eq!(local["edges"][0]["bend_degrees"], 90.0);
    let front = doc.execute(json!({"command":"query_neighborhood","center":[0,0,p[2]],"radius":0.001})).unwrap();
    assert_eq!(front["total"], 1);
    assert_eq!(doc.revision(), revision);
}
