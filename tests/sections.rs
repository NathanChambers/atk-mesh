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
