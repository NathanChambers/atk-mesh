use atk_mesh::Document;
use serde_json::json;

#[test]
fn preview_audits_four_losses_and_preserves_the_control() {
    let mut doc = Document::default();
    doc.execute(json!({"command":"object_create_box","name":"control","min":[3,0,0],"max":[4,1,1]})).unwrap();
    doc.execute(json!({"command":"landmark_set","name":"target","position":[0,0,0]})).unwrap();
    let mut pairs = Vec::new();
    for id in [1,2,3,4,9] {
        let name = format!("point{id}");
        doc.execute(json!({"command":"landmark_set","name":name,"vertices":[id]})).unwrap();
        pairs.push(json!({"target":"target","actual":name}));
    }
    let view = json!({"width":128,"height":128,"landmark_pairs":pairs});
    let mut hidden = view.clone();
    hidden["command"] = json!("capture");
    hidden["hide_objects"] = json!([1]);
    assert_eq!(doc.execute(hidden).unwrap()["landmark_pairs"][0]["status"], "hidden");
    let mut request = json!({"command":"transaction","commit":false,"commands":[{"command":"object_delete","object":1}],"preview":view});
    let preview = doc.execute(request.clone()).unwrap();
    assert_eq!(preview["unresolved_bindings"], json!(["point1","point2","point3","point4"]));
    for i in 0..4 {
        assert_eq!(preview["preview_views"]["before"]["landmark_pairs"][i]["status"], "resolved");
        assert_eq!(preview["preview_views"]["after"]["landmark_pairs"][i]["status"], "missing");
        assert_eq!(preview["binding_audit"][i]["missing"][0]["vertex"], i + 1);
    }
    assert_eq!(preview["binding_audit"][4]["status"], "retained");
    let commit = json!({"command":"transaction","commit":true,"preview_id":preview["preview_id"],"revision":preview["revision"]});
    doc.execute(commit.clone()).unwrap();
    let saved = doc.execute(json!({"command":"save"})).unwrap();
    let mut reopened = Document::empty();
    reopened.execute(json!({"command":"load","project":saved})).unwrap();
    let query = json!({"command":"query_landmarks","names":["point1"]});
    assert_eq!(reopened.execute(query.clone()).unwrap()["landmarks"][0]["missing_vertices"], json!([1]));
    doc.execute(json!({"command":"undo"})).unwrap();
    assert_eq!(doc.execute(query).unwrap()["landmarks"][0]["missing_vertices"], json!([]));
    assert!(doc.execute(commit).is_err());
    request["guards"] = json!({"preserve_bindings":true});
    assert!(doc.execute(request.clone()).unwrap_err().contains("point4"));
    for id in 1..=4 {
        request["commands"].as_array_mut().unwrap().push(json!({"command":"landmark_set","name":format!("point{id}"),"vertices":[id+8]}));
    }
    let rebound = doc.execute(request).unwrap();
    assert_eq!(rebound["binding_audit"][0]["status"], "rebound");
    assert_eq!(rebound["unresolved_bindings"], json!([]));
}

#[test]
fn coincident_replacements_are_suggestions_only() {
    let mut doc = Document::empty();
    let create = json!({"command":"object_create_box","name":"panel","min":[0,0,0],"max":[1,1,1]});
    doc.execute(create.clone()).unwrap();
    doc.execute(json!({"command":"landmark_set","name":"corner","vertices":[1]})).unwrap();
    let mut request = json!({"command":"transaction","commit":false,"commands":[{"command":"object_delete","object":1},create]});
    let one = doc.execute(request.clone()).unwrap();
    assert_eq!(one["binding_audit"][0]["missing"][0]["coincident_candidates"], json!([9]));
    let mut other = create;
    other["name"] = json!("other");
    request["commands"].as_array_mut().unwrap().push(other);
    let two = doc.execute(request).unwrap();
    assert_eq!(two["binding_audit"][0]["status"], "ambiguous");
    assert_eq!(two["unresolved_bindings"], json!(["corner"]));
}

#[test]
#[ignore = "requires a disposable native study via ATK_BINDING_STUDY"]
fn audit_external_study() {
    let source = std::fs::read(std::env::var("ATK_BINDING_STUDY").unwrap()).unwrap();
    let project: serde_json::Value = serde_json::from_slice(&source).unwrap();
    let mut doc = Document::empty();
    doc.execute(json!({"command":"load","project":project})).unwrap();
    doc.execute(json!({"command":"query_mesh","kind":"objects"})).unwrap();
    let report = doc.execute(json!({"command":"query_landmarks"})).unwrap();
    let mut missing = Vec::new();
    for row in report["landmarks"].as_array().unwrap() {
        if let Some(ids) = row["missing_vertices"].as_array() {
            missing.extend(ids.iter().map(|id| id.as_u64().unwrap()));
        }
    }
    missing.sort_unstable();
    println!("revision {} missing {missing:?}", project["revision"]);
    let expected: Vec<u64> = serde_json::from_str(&std::env::var("ATK_EXPECTED_MISSING").unwrap()).unwrap();
    assert_eq!(missing, expected);
}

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
