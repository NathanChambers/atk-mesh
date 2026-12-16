use atk_mesh::Document;
use serde_json::json;

#[test]
fn half_cage_keeps_the_seam_open_until_mirrored() {
    let mut d = Document::empty();
    d.execute(json!({"command":"surface_add","name":"half","points":[[0,0,0],[2,0,0],[2,2,1],[0,2,0]],"polygons":[[0,1,2,3]]})).unwrap();
    let cut = d
        .execute(json!({"command":"insert_edge_loop","object":1,"edge":[1,2],"factor":0.25}))
        .unwrap();
    assert_eq!(cut["operation"]["splits"].as_array().unwrap().len(), 2);
    let a=d.execute(json!({"command":"extrude_cage","object":1,"faces":[1,2],"seam_x":true,"delta":[0,0,1],"scale":[0.8,0.7,1]})).unwrap();
    assert_eq!(a["operation"]["walls"].as_array().unwrap().len(), 5);
    let half = d.execute(json!({"command":"save"})).unwrap();
    let full = d
        .execute(json!({"command":"mirror_weld","object":1}))
        .unwrap();
    assert_eq!(full["operation"]["shared_vertices"], 4);
    assert_eq!(full["mesh"]["faces"].as_object().unwrap().len(), 14);
    assert!(
        d.execute(json!({"command":"mirror_weld","object":1}))
            .is_err()
    );
    d.execute(json!({"command":"undo"})).unwrap();
    assert_eq!(
        d.execute(json!({"command":"save"})).unwrap()["mesh"],
        half["mesh"]
    );
}

#[test]
fn cube_cut_shares_four_new_vertices() {
    let mut d = Document::empty();
    d.execute(json!({"command":"object_create_box","name":"block","min":[0,0,0],"max":[1,1,1]}))
        .unwrap();
    let r = d
        .execute(json!({"command":"insert_edge_loop","object":1,"edge":[1,2]}))
        .unwrap();
    assert_eq!(r["operation"]["splits"].as_array().unwrap().len(), 4);
    assert_eq!(r["mesh"]["faces"].as_object().unwrap().len(), 10);
    let rev = d.revision();
    assert!(
        d.execute(json!({"command":"insert_edge_loop","object":1,"edge":[1,2]}))
            .is_err()
    );
    assert_eq!(d.revision(), rev);
}
