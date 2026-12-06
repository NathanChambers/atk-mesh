use atk_mesh::Document;
use serde_json::json;

#[test]
fn landmarks_follow_bound_vertices_and_survive_save_load() {
    let mut document = Document::empty();
    let created = document
        .execute(json!({
            "command":"object_create_box","name":"Fixture","min":[-1,-1,-1],"max":[1,1,1]
        }))
        .unwrap();
    let vertices = created["operation"]["vertices"].clone();
    let id = vertices[0].as_u64().unwrap();
    let object = created["operation"]["object"].clone();
    document
        .execute(json!({
            "command":"landmark_set","name":"chest target","position":[0,0,0]
        }))
        .unwrap();
    document
        .execute(json!({
            "command":"landmark_set","name":"chest mesh","vertices":[id]
        }))
        .unwrap();
    let query = json!({"command":"query_landmarks","names":["chest mesh"]});
    let initial = document.execute(query.clone()).unwrap();
    let depth = initial["landmarks"][0]["position"][2].as_f64().unwrap();
    document
        .execute(json!({
            "command":"move_vertices","object":object,"offsets":[{"vertex":id,"delta":[0,0,0.25]}]
        }))
        .unwrap();
    let moved = document.execute(query.clone()).unwrap();
    assert_eq!(moved["landmarks"][0]["position"][2], depth + 0.25);

    document
        .execute(json!({"command":"object_delete","object":object}))
        .unwrap();
    let detached = document.execute(query.clone()).unwrap();
    assert!(detached["landmarks"][0]["position"].is_null());
    assert_eq!(detached["landmarks"][0]["missing_vertices"], json!([id]));
    document.execute(json!({"command":"undo"})).unwrap();

    let section = document
        .execute(json!({
            "command":"inspect_section","object":object,"landmark":"chest target",
            "normal":[0,1,0],"width_axis":[1,0,0]
        }))
        .unwrap();
    assert_eq!(section["origin"], json!([0.0, 0.0, 0.0]));

    let saved = document.execute(json!({"command":"save"})).unwrap();
    let mut reopened = Document::empty();
    reopened
        .execute(json!({"command":"load","project":saved}))
        .unwrap();
    assert_eq!(
        reopened.execute(query.clone()).unwrap()["landmarks"],
        moved["landmarks"]
    );
    reopened
        .execute(json!({"command":"landmark_remove","name":"chest mesh"}))
        .unwrap();
    assert!(reopened.execute(query.clone()).is_err());
    reopened.execute(json!({"command":"undo"})).unwrap();
    assert_eq!(
        reopened.execute(query).unwrap()["landmarks"],
        moved["landmarks"]
    );
}

#[test]
fn selects_an_ordered_path_and_rejects_disconnected_pairs() {
    let mut document = Document::empty();
    document.execute(json!({"command":"cube"})).unwrap();
    let request = json!({"command":"select_loop","path":[1,2,3],"closed":false});
    let selected = document.execute(request).unwrap();
    assert_eq!(selected["operation"]["edges"], json!([[1, 2], [2, 3]]));
    assert_eq!(selected["operation"]["closed"], false);
    let saved = document.execute(json!({"command":"save"})).unwrap();
    assert_eq!(saved["mesh"]["selection"], json!([1, 2, 3]));
    assert!(
        document
            .execute(json!({"command":"select_loop","path":[1,3],"closed":false}))
            .is_err()
    );
    let after = document.execute(json!({"command":"save"})).unwrap();
    assert_eq!(after["mesh"]["selection"], saved["mesh"]["selection"]);
}
