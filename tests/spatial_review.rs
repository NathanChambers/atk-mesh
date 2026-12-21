use atk_mesh::Document;
use serde_json::json;

#[test]
fn ranked_pairs_count_all_faces_and_preserve_incomplete_checks() {
    let mut doc = Document::empty();
    for z in [0, 1] {
        doc.execute(json!({"command":"surface_add","name":format!("skin {z}"),
            "points":[[-1,-1,z],[0,-1,z],[1,-1,z],[-1,1,z],[0,1,z],[1,1,z]],
            "polygons":[[0,1,4,3],[1,2,5,4]]})).unwrap();
    }
    doc.execute(json!({"command":"surface_add","name":"rail",
        "points":[[-2,0,-1],[2,0,-1],[2,0,2],[-2,0,2]],"polygons":[[0,1,2,3]]})).unwrap();
    let mut query = json!({"command":"inspect_defects","objects":[3],"include_neighbors":true,
        "group_by":"object_pair","limit":1,"response":"compact"});
    let result = doc.execute(query.clone()).unwrap();
    assert_eq!(result["total"], 2);
    assert_eq!(result["finding_count"], 4);
    assert_eq!(result["items"][0]["objects"], json!([1,3]));
    assert_eq!(result["items"][0]["kinds"]["surface_intersection"], 2);
    query["offset"] = result["next_offset"].clone();
    let second = doc.execute(query.clone()).unwrap();
    assert_eq!(second["items"][0]["names"], json!(["skin 1","rail"]));
    query["offset"] = json!(0);
    query["max_pairs"] = json!(1);
    let partial = doc.execute(query.clone()).unwrap();
    assert_eq!(partial["complete"], false);
    assert_eq!(partial["coverage"]["stopped_by"], "max_pairs");
    query["group_by"] = json!("unknown");
    assert!(doc.execute(query).is_err());
}

#[test]
fn curvature_capture_preserves_paint_and_revision() {
    let mut doc = Document::default();
    let start = doc.execute(json!({"command":"save"})).unwrap();
    let revision = doc.revision();
    let frame = doc.execute(json!({"command":"capture","mode":"curvature","clean":true,"width":128,"height":128})).unwrap();
    assert_eq!(frame["mode"],"curvature");
    assert!(frame["png_base64"].is_string());
    assert_eq!(revision,doc.revision());
    assert_eq!(start,doc.execute(json!({"command":"save"})).unwrap());
}

#[test]
fn crossing_is_counted_once_from_either_partition_and_never_cleared_on_timeout() {
    let mut doc = Document::empty();
    for i in -16..=16 {
        let x = i * 5;
        doc.execute(json!({"command":"surface_add","name":format!("panel {i}"),"points":[[x-1,-1,0],[x+1,-1,0],[x+1,1,0],[x-1,1,0]],"polygons":[[0,1,2,3]]})).unwrap();
    }
    doc.execute(json!({"command":"surface_add","name":"crossing","points":[[0,-2,-1],[0,2,-1],[0,2,1],[0,-2,1]],"polygons":[[0,1,2,3]]})).unwrap();
    let original = doc
        .execute(json!({"command":"inspect_defects","response":"full"}))
        .unwrap();
    assert_eq!(original["total"], 1);
    let query = json!({"command":"inspect_defects","spatial":true,"response":"full"});
    let result = doc.execute(query.clone()).unwrap();
    assert_eq!(result["complete"], true);
    assert_eq!(result["total"], 1);
    assert_eq!(result["items"][0]["faces"], original["items"][0]["faces"]);
    for face in original["items"][0]["faces"].as_array().unwrap() {
        let local = doc
            .execute(json!({"command":"inspect_defects","faces":[face],"include_neighbors":true}))
            .unwrap();
        assert_eq!(local["total"], 1);
        assert_eq!(local["coverage"]["selected_faces"], 1);
    }
    let mut limited = query;
    limited["max_pairs"] = json!(1);
    let result = doc.execute(limited).unwrap();
    assert_eq!(result["complete"], false);
    assert_eq!(result["coverage"]["stopped_by"], "max_pairs");
    assert_eq!(result["geometry"]["duplicate_surfaces"], "incomplete");
}

#[test]
fn batch_matches_single_captures_and_keeps_view_ids_in_input_order() {
    let mut doc = Document::default();
    let view = json!({"width":200,"height":150,"yaw":132,"pitch":12,"zoom":90});
    let result = doc
        .execute(json!({"command":"capture_views","views":[
        {"name":"paint","view":view,"lighting":{"light_yaw":24,"exposure":0.16}},
        {"name":"stripe","view":view,"mode":"reflection_stripes"}]}))
        .unwrap();
    let mut single = view;
    single["command"] = json!("capture");
    single["mode"] = json!("reflection_stripes");
    single["clean"] = json!(true);
    assert_eq!(
        doc.execute(single).unwrap()["png_base64"],
        result["views"]["view_2"]["png_base64"]
    );
    assert_eq!(
        result["views"]["view_2"]["view_id"].as_u64().unwrap(),
        result["views"]["view_1"]["view_id"].as_u64().unwrap() + 1
    );
}
