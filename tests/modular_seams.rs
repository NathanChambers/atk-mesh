use atk_mesh::Document;
use serde_json::json;

#[test]
fn only_declared_contact_is_excluded_and_skinning_is_checked_per_pair() {
    let mut doc = Document::empty();
    doc.execute(json!({"command":"surface_add","name":"base","points":[[-1,-1,0],[1,-1,0],[1,0,0],[-1,0,0]],"polygons":[[0,1,2,3]]})).unwrap();
    doc.execute(json!({"command":"surface_add","name":"cap","points":[[-1,0,0],[1,0,0],[1,1,1],[-1,1,1]],"polygons":[[0,1,2,3]]})).unwrap();
    let plain = json!({"command":"inspect_defects","response":"full"});
    let mut query = plain.clone();
    query["mating"] = json!({"paths":[[4,3],[5,6]]});
    assert_eq!(doc.execute(plain.clone()).unwrap()["total"], 1);
    let check = doc.execute(query.clone()).unwrap();
    assert_eq!(check["total"], 0);
    assert!(check["mating"]["excluded_triangle_contacts"].as_u64().unwrap() > 0);
    let first = &check["mating"]["samples"][0];
    assert_eq!(first["gap"], 0.);
    assert!(first["weights_match"].is_null());
    assert!((first["normal_gap_degrees"].as_f64().unwrap() - 45.).abs() < 1e-8);
    assert_eq!(doc.execute(plain).unwrap()["total"], 1);
    doc.execute(json!({"command":"rig_set","rig":{"bones":[{"name":"base","position":[0,0,0]},{"name":"tip","parent":"base","position":[0,1,0]}],
        "weights":{"4":[{"bone":"base","weight":1}],"5":[{"bone":"base","weight":1}],"3":[{"bone":"base","weight":1}],"6":[{"bone":"tip","weight":1}]}}})).unwrap();
    let rigged = doc.execute(query.clone()).unwrap();
    assert_eq!(rigged["mating"]["samples"][0]["weights_match"], true);
    assert_eq!(rigged["mating"]["samples"][1]["weights_match"], false);

    doc.execute(json!({"command":"object_move","object":2,"value":[0,-0.4,-0.1]})).unwrap();
    let shifted = doc.execute(query.clone()).unwrap();
    assert_eq!(shifted["total"], 1);
    assert_eq!(shifted["mating"]["excluded_triangle_contacts"], 0);
    assert_eq!(shifted["mating"]["samples"][0]["matched"], false);
    query["mating"]["paths"][0] = json!([1,3]);
    assert!(doc.execute(query).is_err());
}

#[test]
fn matching_closed_rings_do_not_exempt_an_unrelated_crossing_on_the_same_objects() {
    let mut doc = Document::empty();
    for (name, low, high) in [("socket", -1, 0), ("plug", 0, 1)] {
        let base = json!([[-1,-1,low],[1,-1,low],[1,1,low],[-1,1,low]]);
        let rim = json!([[-1,-1,high],[1,-1,high],[1,1,high],[-1,1,high]]);
        doc.execute(json!({"command":"quad_strip","name":name,"closed":true,"sections":[base,rim]})).unwrap();
    }
    let check = json!({"command":"inspect_defects","response":"full","mating":{"paths":[[5,6,7,8],[9,10,11,12]],"closed":true}});
    let clean = doc.execute(check.clone()).unwrap();
    assert_eq!(clean["total"], 0);
    assert_eq!(clean["mating"]["samples"].as_array().unwrap().len(), 4);
    assert!(clean["mating"]["excluded_triangle_contacts"].as_u64().unwrap() > 0);
    doc.execute(json!({"command":"surface_add","object":2,"mode":"append",
        "points":[[0.8,0,-0.6],[1.2,0,-0.6],[1.2,0,-0.2],[0.8,0,-0.2]],"polygons":[[0,1,2,3]]})).unwrap();
    let crossed = doc.execute(check).unwrap();
    assert_eq!(crossed["total"], 1);
    assert_eq!(crossed["items"][0]["intentional"], false);
    assert_eq!(crossed["items"][0]["objects"], json!([1,2]));
}

#[test]
fn density_uses_pixel_aspect_world_area_and_repeated_tiles() {
    let mut doc = Document::empty();
    doc.execute(json!({"command":"surface_add","name":"sheet","points":[[0,0,0],[2,0,0],[2,1,0],[0,1,0]],"polygons":[[0,1,2],[0,2,3]]})).unwrap();
    doc.execute(json!({"command":"uv_set","values":[{"vertex":1,"uv":[0,0]},{"vertex":2,"uv":[1,0]},{"vertex":3,"uv":[1,1]},{"vertex":4,"uv":[0,1]}]})).unwrap();
    let query = json!({"command":"inspect_uv","resolution":[2048,1024]});
    let unique = doc.execute(query.clone()).unwrap();
    assert_eq!(unique["density"]["texels_per_unit"], 1024.);
    assert_eq!(unique["density"]["worst_stretch"]["ratio"], 1.);
    assert_eq!(unique["density"]["complete"], true);
    let unknown = doc.execute(json!({"command":"inspect_uv"})).unwrap();
    assert_eq!(unknown["density"]["unscaled_faces"], 2);
    assert!(unknown["density"]["texels_per_unit"].is_null());
    doc.execute(json!({"command":"uv_set","values":[{"face":1,"vertex":2,"uv":[2,0]}]})).unwrap();
    let tiled = doc.execute(query.clone()).unwrap();
    assert_eq!(tiled["outside_unit_square_faces"], 1);
    let density = &tiled["density"];
    assert!((density["texels_per_unit"].as_f64().unwrap() - 1024. * 1.5_f64.sqrt()).abs() < 1e-8);
    assert_eq!(density["worst_stretch"]["face"], 1);
    assert!(density["worst_stretch"]["ratio"].as_f64().unwrap() > 2.);
    doc.execute(json!({"command":"uv_set","values":[{"face":1,"vertex":2,"uv":[0,0]}]})).unwrap();
    let collapsed = doc.execute(query).unwrap();
    assert_eq!(collapsed["density"]["complete"], false);
    assert_eq!(collapsed["density"]["singular_triangles"], 1);
}
