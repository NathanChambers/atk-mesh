use atk_mesh::Document;
use serde_json::{Value, json};

fn add(doc: &mut Document, flow: Value) -> Result<Value, String> {
    doc.execute(json!({"command":"surface_add","name":"Study","flow":flow}))
        .map(|v| v["operation"].clone())
}

#[test]
fn failed_quad_identifies_the_control_samples() {
    let mut doc = Document::empty();
    let flow = json!({"paths":{"base":[[0,0,0],[2,0,0]],"top":[[2,1,0],[0,1,0]]},"bands":[{"id":"crossed","rows":["base","top"]}]});
    let error = add(&mut doc, flow).unwrap_err();
    assert!(
        error.contains("base[0]") && error.contains("top[1]"),
        "{error}"
    );
}

#[test]
fn appends_to_existing_ids_without_duplicating_the_join() {
    let mut doc = Document::empty();
    let initial = add(&mut doc, json!({"paths":{"low":[[0,0,0],[1,0,0]],"top":[[0,1,0],[1,1,0]]},"bands":[{"id":"panel","rows":["low","top"]}]})).unwrap();
    let top = &initial["flow"]["paths"]["top"];
    let request = json!({"command":"surface_add","object":initial["object"],"mode":"append","flow":{"existing":{"rail":top},"paths":{"end":[[0,2,0],[1,2,0]]},"bands":[{"id":"extension","rows":["rail","end"]}]}});
    let result = doc.execute(request).unwrap();
    assert_eq!(result["operation"]["flow"]["paths"]["rail"], *top);
    assert_eq!(
        result["operation"]["created_vertices"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
}

#[test]
fn native_example_reuses_partial_loop_and_returns_real_ids() {
    let mut doc = Document::empty();
    let topic = doc
        .execute(json!({"command":"help","topic":"edge-networks"}))
        .unwrap();
    let line = topic["text"]
        .as_str()
        .unwrap()
        .lines()
        .find(|line| line.trim().starts_with('{'))
        .unwrap();
    let request: Value = serde_json::from_str(line).unwrap();
    let result = doc.execute(request).unwrap();
    let flow = &result["operation"]["flow"];
    assert_eq!(flow["components"], 1);
    assert_eq!(flow["paths"]["outer"][0], flow["paths"]["lower.start"][0]);
    assert_eq!(flow["paths"]["outer"][2], flow["paths"]["lower.end"][0]);
    assert_eq!(
        result["operation"]["created_faces"]
            .as_array()
            .unwrap()
            .len(),
        14
    );
    assert_eq!(flow["poles"].as_array().unwrap().len(), 0);
    doc.execute(json!({"command":"inspect_loop","path":flow["paths"]["outer"]}))
        .unwrap();
}

#[test]
fn fill_welds_to_generated_side_and_mirrors_on_axis() {
    let mut doc = Document::empty();
    let flow = json!({"paths":{"a":[[0,0,0],[1,0,0]],"b":[[0,2,0],[1,2,0]],"base":[[1,0,0],[2,0,0],[3,0,0]],"top":[[1,2,0],[2,2,0],[3,2,0]],"side":[[3,0,0],[3,1,0],[3,2,0]]},
    "bands":[{"id":"center","rows":["a","b"],"steps":2}],
    "fills":[["base","side","-top","-center.end"]],"mirror_x":true,"relax":2,"face_budget":12});
    let result = add(&mut doc, flow).unwrap();
    assert_eq!(result["vertices"].as_array().unwrap().len(), 21);
    assert_eq!(
        result["flow"]["paths"]["a"][0],
        result["flow"]["paths"]["mirror.a"][0]
    );
    assert_eq!(result["flow"]["open_edges"].as_array().unwrap().len(), 16);
    assert_eq!(result["flow"]["components"], 1);
}

#[test]
fn local_reduction_redirects_and_invalid_counts_roll_back() {
    let mut doc = Document::empty();
    let mut flow = json!({"paths":{"fine":[[0,0,0],[6,0,0]],"coarse":[[0,2,0],[6,2,0]]},"counts":{"fine":7,"coarse":4},
        "bands":[{"id":"transition","rows":["fine","coarse"],"reduce_at":1}]});
    let initial = doc.execute(json!({"command":"save"})).unwrap();
    assert!(add(&mut doc, flow.clone()).unwrap_err().contains("samples"));
    flow["counts"]["coarse"] = json!(5);
    flow["face_budget"] = json!(10);
    assert!(
        add(&mut doc, flow.clone())
            .unwrap_err()
            .contains("11 faces")
    );
    assert_eq!(initial, doc.execute(json!({"command":"save"})).unwrap());
    flow["paths"]["finish"] = json!([[0, 3, 0], [6, 3, 0]]);
    flow["counts"]["finish"] = json!(5);
    flow["bands"]
        .as_array_mut()
        .unwrap()
        .push(json!({"id":"after","rows":["coarse","finish"]}));
    flow["face_budget"] = json!(15);
    let result = add(&mut doc, flow).unwrap();
    let poles = result["flow"]["poles"].as_array().unwrap();
    assert!(poles.iter().any(|p| p["valence"] == 3));
    assert!(poles.iter().any(|p| p["valence"] == 5));
    assert_eq!(result["created_faces"].as_array().unwrap().len(), 15);
}

#[test]
fn structure_tracks_guide_changes_and_preserves_shared_indices() {
    let mut doc = Document::empty();
    doc.execute(json!({"command":"define_structure","name":"body","recipe":{"bounds":[[-2,-2,-2],[2,2,2]],"parts":[{"kind":"box","id":"target","radii":[1,1,0.1]}]}})).unwrap();
    let guide = |y: f64| json!({"command":"form_guide_set","name":"rim","role":"flow","closed":false,"points":[[-0.7,y,0.1],[0.7,y,0.1]]});
    doc.execute(guide(0.6)).unwrap();
    let flow = json!({"guides":{"top":"rim"},"paths":{"base":[[-0.7,-0.6,0.1],[0.7,-0.6,0.1]]},"counts":{"top":6,"base":6},"bands":[{"id":"sheet","rows":["base","top"],"steps":4}]});
    let preview=doc.execute(json!({"command":"preview_structure","name":"body","options":{"spacing":0.3,"fit":2,"network":{"flow":flow}}})).unwrap();
    let applied = doc.execute(preview["apply"].clone()).unwrap();
    assert_eq!(applied["operation"]["quality"]["quads"], 20);
    let before = doc.execute(json!({"command":"save"})).unwrap();
    let mut next = Document::empty();
    next.execute(json!({"command":"load","project":before}))
        .unwrap();
    next.execute(guide(0.7)).unwrap();
    let info = next
        .execute(json!({"command":"inspect_structure","name":"body"}))
        .unwrap();
    assert_eq!(info["output"]["guides_changed"], true);
    let updated = next
        .execute(json!({"command":"regenerate_structure","name":"body"}))
        .unwrap();
    assert_eq!(
        applied["operation"]["layout"]["paths"],
        updated["operation"]["layout"]["paths"]
    );
    let after = next.execute(json!({"command":"save"})).unwrap();
    assert_eq!(before["mesh"]["faces"], after["mesh"]["faces"]);
    assert_ne!(before["mesh"]["vertices"], after["mesh"]["vertices"]);
}
