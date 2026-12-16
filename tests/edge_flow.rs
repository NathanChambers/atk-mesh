use atk_mesh::Document;
use serde_json::json;
fn scene() -> Document {
    let mut d = Document::empty();
    d.execute(json!({"command":"surface_add","name":"test","points":[[0,0,0],[1,0,0],[2,0,0],[0,1,0],[1,1,0],[2,1,0],[0,2,0],[1,2,0],[2,2,0]],"polygons":[[0,1,4,3],[1,2,5,4],[3,4,7,6],[4,5,8,7]]})).unwrap();
    d.execute(json!({"command":"form_guide_set","name":"ridge","closed":false,"points":[[0,1,0],[1,1,0.2],[2,1,0]]})).unwrap();
    d
}
#[test]
fn band_angles_and_bounded_chain() {
    let mut d = scene();
    d.execute(json!({"command":"form_guide_set","name":"cross","closed":false,"points":[[0.5,0,0],[0.5,2,0]]})).unwrap();
    let crossing = d
        .execute(json!({"command":"inspect_edge_flow","object":1,"guide":"cross","radius":0.1}))
        .unwrap();
    assert_eq!(crossing["vertices"], json!([]));
    assert_eq!(crossing["edges"].as_array().unwrap().len(), 3);
    assert_eq!(crossing["edges"][0]["angle_deg"], 90.);
    for command in ["select_guide_band", "inspect_edge_flow"] {
        let report = d
            .execute(json!({"command":command,"object":1,"guide":"ridge","radius":0.3}))
            .unwrap();
        assert_eq!(report["vertices"], json!([4, 5, 6]));
        if command == "inspect_edge_flow" {
            assert_eq!(report["edges"].as_array().unwrap().len(), 2);
            assert_eq!(report["candidates"][0]["row_warnings"], json!([]));
        }
    }
    let mut edit = json!({"command":"align_to_guide","object":1,"guide":"ridge","vertices":[4,6],"max_move":0.05});
    assert!(d.execute(edit.clone()).is_err());
    edit["vertices"] = json!([4, 5, 6]);
    let result = d.execute(edit).unwrap();
    assert_eq!(result["operation"]["moved"], 1);
    let report = d
        .execute(json!({"command":"select_guide_band","object":1,"guide":"ridge","radius":0.3}))
        .unwrap();
    assert_eq!(report["positions"]["5"][2], 0.05);
}

#[test]
fn bent_row_reports_the_turn_and_short_span_without_changing_the_mesh() {
    let mut doc = Document::empty();
    doc.execute(json!({"command":"surface_add","name":"corner","points":[[0,0,0],[4,0,0],[3.5,0.5,0],[0,1,0]],"polygons":[[0,1,2,3]]})).unwrap();
    let row = doc.execute(json!({"command":"inspect_loop","path":[1,2,3],"closed":false})).unwrap();
    let warning = &row["row_warnings"][0];
    assert_eq!(warning["vertices"], json!([1,2,3]));
    assert_eq!(warning["double_back"], true);
    assert_eq!(warning["spacing_jump"], true);
    let shading = doc.execute(json!({"command":"inspect_shading","object":1,"edge_checks":[{"edge":[1,2]},{"edge":[1,3]}]})).unwrap();
    assert_eq!(shading["edge_checks"][0]["actual"], "open");
    assert_eq!(shading["edge_checks"][1]["actual"], "missing");
}
#[test]
fn tied_row_endpoints_require_an_explicit_opposite_pair() {
    let mut doc = scene();
    doc.execute(json!({"command":"form_guide_set","name":"bridge","points":[[0,0.5,0],[2,1.5,0]]})).unwrap();
    let mut preview = json!({"command":"preview_patch","object":1,"guide":"bridge","faces":[1,2,3,4]});
    assert!(doc.execute(preview.clone()).unwrap_err().contains("ambiguous guide endpoints"));
    preview["anchors"] = json!([4, 2]);
    assert!(doc.execute(preview.clone()).unwrap_err().contains("opposite"));
    preview["anchors"] = json!([4, 6]);
    let resolved = doc.execute(preview).unwrap();
    assert_eq!(resolved["anchors"], json!([4,6]));
    assert_eq!(resolved["anchor_distances"], json!([0.5,0.5]));
}

#[test]
fn preview_and_apply() {
    let mut d = scene();
    let saved = d.execute(json!({"command":"save"})).unwrap();
    let mut r = json!({"command":"preview_patch","object":1,"guide":"ridge","faces":[1,2,3,4]});
    let preview = d.execute(r.clone()).unwrap();
    assert_eq!(preview["anchors"], json!([4, 6]));
    assert_eq!(preview["interior"], json!([[1., 1., 0.2]]));
    assert_eq!(saved, d.execute(json!({"command":"save"})).unwrap());
    r["command"] = json!("reroute_edge_flow");
    r["revision"] = preview["revision"].clone();
    assert_eq!(preview["apply"],r);
    let result = d.execute(preview["apply"].clone()).unwrap();
    assert_eq!(
        result["operation"]["created_faces"],
        preview["created_faces"]
    );
    assert!(d.execute(r).is_err());
    d.execute(json!({"command":"undo"})).unwrap();
    let restored = d.execute(json!({"command":"save"})).unwrap();
    assert_eq!(saved["mesh"], restored["mesh"]);
}

#[test]
fn reroute_replaces_triangle_fan_with_quads() {
    let mut d = Document::empty();
    d.execute(json!({"command":"surface_add","name":"fan","points":[[0,0,0],[1,0,0],[2,0,0],[2,1,0],[2,2,0],[1,2,0],[0,2,0],[0,1,0],[1,1,0]],"polygons":[[0,1,8],[1,2,8],[2,3,8],[3,4,8],[4,5,8],[5,6,8],[6,7,8],[7,0,8]]})).unwrap();
    d.execute(json!({"command":"form_guide_set","name":"ridge","closed":false,"points":[[0,1,0],[1,1,0.2],[2,1,0]]})).unwrap();
    let mut request = json!({"command":"preview_patch","object":1,"guide":"ridge","faces":[1,2,3,4,5,6,7,8],"rows":3});
    assert!(d.execute(request.clone()).is_err());
    request["rows"] = json!(2);
    let preview = d.execute(request.clone()).unwrap();
    let polygons = preview["polygons"].as_array().unwrap();
    assert_eq!(polygons.len(), 4);
    assert!(polygons.iter().all(|p| p.as_array().unwrap().len() == 4));
    request["command"] = json!("reroute_edge_flow");
    request["revision"] = preview["revision"].clone();
    let result = d.execute(request).unwrap();
    assert_eq!(
        result["operation"]["removed_faces"]
            .as_array()
            .unwrap()
            .len(),
        8
    );
    assert_eq!(
        result["operation"]["created_faces"]
            .as_array()
            .unwrap()
            .len(),
        4
    );
}

#[test]
fn suggestions_are_executable_without_manual_selection() {
    let mut d = scene();
    let saved = d.execute(json!({"command":"save"})).unwrap();
    let q = d
        .execute(json!({"command":"inspect_edge_flow","object":1,"guide":"ridge","radius":1.1}))
        .unwrap();
    let candidates = q["candidates"].as_array().unwrap();
    assert_eq!(candidates[0]["vertices"], json!([4, 5, 6]));
    assert!(
        candidates[0]["neighbors"]
            .as_array()
            .unwrap()
            .contains(&json!(2))
    );
    let preview = d.execute(candidates[0]["preview"].clone()).unwrap();
    assert_eq!(preview["anchors"], json!([4, 6]));
    assert_eq!(saved, d.execute(json!({"command":"save"})).unwrap());
    let result = d.execute(candidates[0]["align"].clone()).unwrap();
    assert_eq!(result["operation"]["moved"], 1);
}

#[test]
fn closed_loop_returns_disk_and_alignment() {
    let mut d = scene();
    d.execute(json!({"command":"form_guide_set","name":"rim","closed":true,"points":[[0,0,0.1],[2,0,0.1],[2,2,0.1],[0,2,0.1]]})).unwrap();
    let q = d
        .execute(json!({"command":"inspect_edge_flow","object":1,"guide":"rim","radius":0.25}))
        .unwrap();
    let candidate = &q["candidates"][0];
    assert_eq!(candidate["vertices"], json!([1, 2, 3, 6, 9, 8, 7, 4]));
    let disk = d.execute(candidate["disk"].clone()).unwrap();
    assert_eq!(disk["faces"], json!([1, 2, 3, 4]));
    let result = d.execute(candidate["align"].clone()).unwrap();
    assert_eq!(result["operation"]["moved"], 8);
}

#[test]
fn wider_band_offers_a_distinct_connected_alternative() {
    let mut d = scene();
    let q = d
        .execute(json!({"command":"inspect_edge_flow","object":1,"guide":"ridge","radius":20}))
        .unwrap();
    let candidates = q["candidates"].as_array().unwrap();
    assert_eq!(candidates.len(), 2);
    assert_ne!(candidates[0]["vertices"], candidates[1]["vertices"]);
    assert_eq!(candidates[1]["vertices"][0], 4);
    assert_eq!(
        candidates[1]["vertices"]
            .as_array()
            .unwrap()
            .last()
            .unwrap(),
        6
    );
}

#[test]
fn taper_pins_ends_and_blends_only_the_selected_bank() {
    let mut d = scene();
    d.execute(
        json!({"command":"form_guide_set","name":"lift","points":[[0,1,1],[2,1,1]],"closed":false}),
    )
    .unwrap();
    let result = d
        .execute(json!({"command":"inspect_edge_flow","object":1,"guide":"lift","radius":1.1}))
        .unwrap();
    let candidate = &result["candidates"][0];
    assert!(
        candidate["blend_candidates"]
            .as_array()
            .unwrap()
            .contains(&json!(2))
    );
    let mut move_request = candidate["tapered_align"].clone();
    move_request["max_move"] = json!(0.2);
    move_request["fade_start"] = json!(2.);
    move_request["blend_vertices"] = json!([2]);
    let operation = d.execute(move_request).unwrap();
    assert_eq!(operation["operation"]["changed_vertices"], json!([2, 5]));
    let report = d
        .execute(json!({"command":"select_guide_band","guide":"lift","radius":3,"object":1}))
        .unwrap();
    assert_eq!(report["positions"]["2"][2], 0.05);
    assert_eq!(report["positions"]["5"][2], 0.1);
    for id in ["4", "6", "8"] {
        assert_eq!(report["positions"][id][2], 0.);
    }
}

#[test]
fn invalid_blending_leaves_the_cage_intact() {
    let mut d = scene();
    d.execute(json!({"command":"form_guide_set","name":"ring","closed":true,"points":[[0,0,0],[2,0,0],[2,2,0]]})).unwrap();
    let before = d.execute(json!({"command":"save"})).unwrap();
    let mut r = json!({"command":"align_to_guide","guide":"ridge","object":1,"vertices":[4,5],"max_move":0.2});
    for bad in [json!([9]), json!([4]), json!([888])] {
        r["blend_vertices"] = bad;
        assert!(d.execute(r.clone()).is_err());
    }
    r["blend_vertices"] = json!([]);
    r["fade_start"] = json!(-0.1);
    assert!(d.execute(r.clone()).is_err());
    r["guide"] = json!("ring");
    r["vertices"] = json!([1, 2, 5, 4]);
    r["fade_start"] = json!(0.1);
    assert!(d.execute(r).is_err());
    assert_eq!(before, d.execute(json!({"command":"save"})).unwrap());
}
