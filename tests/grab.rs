use atk_mesh::Document;
use serde_json::json;

#[test]
fn mirrored_grab_on_quads_is_atomic_and_undoable() {
    let mut doc = Document::empty();
    doc.execute(json!({"command":"object_create_box","name":"test","min":[-1,0,0],"max":[1,1,1]}))
        .unwrap();
    let mut grab = json!({"command":"sculpt_grab","object":1,"dabs":[{"center":[1,1,1],"radii":[0.4,0.3,0.5],"delta":[0.1,0,0],"mirror_x":true}]});
    let result = doc.execute(grab.clone()).unwrap();
    assert_eq!(result["operation"]["moved_vertices"], 2);
    let revision = doc.revision();
    grab["dabs"][0]["radii"][1] = json!(0);
    assert!(doc.execute(grab).is_err());
    assert_eq!(doc.revision(), revision);
    doc.execute(json!({"command":"undo"})).unwrap();
}
