use atk_mesh::Document;
use serde_json::json;

#[test]
fn pressing_is_closed_symmetric_and_rejects_collapsed_stages() {
    let mut doc = Document::empty();
    let mut req = json!({"command":"extrude_polygon","name":"Plate","axis":"Z","depth":1,
        "points":[[-2,-2],[2,-2],[2,2],[-2,2]],"bevel":0.1,
        "pressing":{"points":[[-1,-1],[-1,1],[1,1],[1,-1]],"profile":[[0.1,0.05],[0.2,0.1]]}});
    let result = doc.execute(req.clone()).unwrap();
    assert_eq!(result["validation"]["boundary_edges"], 0);
    assert_eq!(result["validation"]["non_manifold_edges"], 0);
    let snapshot = doc.execute(json!({"command":"save"})).unwrap();
    let points = snapshot["mesh"]["vertices"].as_object().unwrap();
    for height in [0.1_f64, 0.9] {
        assert_eq!(
            points
                .values()
                .filter(|v| (v[2].as_f64().unwrap() - height).abs() < 1e-8
                    && v[0].as_f64().unwrap().abs() < 1.0)
                .count(),
            4
        );
    }
    req["name"] = json!("Bad");
    for profile in [
        json!([[1.2, 0.1]]),
        json!([[0.1, 0.5]]),
        json!([[0.2, 0.1], [0.1, 0.1]]),
    ] {
        req["pressing"]["profile"] = profile;
        assert!(doc.execute(req.clone()).is_err());
        assert_eq!(snapshot, doc.execute(json!({"command":"save"})).unwrap());
    }
}

#[test]
fn pressed_door_has_through_windows_and_rejects_interference() {
    let mut doc = Document::empty();
    let mut request = json!({
        "command":"extrude_polygon","name":"Door","axis":"Z","depth":0.06,"bevel":0.006,
        "points":[[0,0],[0.8,0],[0.8,1],[0,1]],
        "holes":[[[0.08,0.56],[0.38,0.56],[0.38,0.94],[0.08,0.94]],
                 [[0.42,0.56],[0.42,0.94],[0.72,0.94],[0.72,0.56]]],
        "pressing":{"points":[[0.06,0.06],[0.74,0.06],[0.74,0.46],[0.06,0.46]],
                    "profile":[[0.015,-0.01]]}
    });
    let edit = doc.execute(request.clone()).unwrap();
    assert_eq!(edit["operation"]["hole_count"], 2);
    let scan = doc.execute(json!({"command":"inspect_defects","spatial":true,"group_by":"object_pair"})).unwrap();
    assert_eq!(scan["complete"], true);
    assert_eq!(scan["finding_count"], 0);
    for key in ["boundary_edges", "non_manifold_edges", "inconsistent_winding_edges"] {
        assert_eq!(scan["topology"][key], 0, "{key}");
    }
    assert_eq!(scan["topology"]["disconnected_components"], 1);
    let saved = doc.execute(json!({"command":"save"})).unwrap();
    let mesh = &saved["mesh"];
    let faces = mesh["faces"].as_object().unwrap();
    let sides: usize = faces.values().map(|f| f.as_array().unwrap().len()).sum();
    // One connected shell with two passages has Euler characteristic -2.
    assert_eq!(mesh["vertices"].as_object().unwrap().len() + faces.len() + 2, sides / 2);

    request["name"] = json!("Invalid");
    for hole in [
        json!([[0.1,0.4],[0.3,0.4],[0.3,0.7],[0.1,0.7]]),
        json!([[0.1,0.46],[0.3,0.46],[0.3,0.7],[0.1,0.7]]),
        json!([[0.001,0.6],[0.3,0.6],[0.3,0.7],[0.001,0.7]]),
    ] {
        request["holes"][0] = hole;
        assert!(doc.execute(request.clone()).is_err());
        assert_eq!(saved, doc.execute(json!({"command":"save"})).unwrap());
    }
    doc.execute(json!({"command":"undo"})).unwrap();
    assert_eq!(doc.execute(json!({"command":"query_mesh","kind":"objects"})).unwrap()["total"], 0);
}

#[test]
fn revising_a_door_forms_two_features_only_on_the_requested_side() {
    for (side, raised, recessed, untouched) in [
        ("start", -0.1, 0.2, 1.0),
        ("end", 1.1, 0.8, 0.0),
    ] {
        let mut doc = Document::empty();
        let mut door = json!({
            "command":"extrude_polygon", "name":"Door", "axis":"Z", "depth":1,
            "points":[[0,0],[5,0],[5,7],[0,7]], "bevel":0.1,
            "holes":[[[1,4],[4,4],[4,6],[1,6]]]
        });
        // Begin with an isolated beveled panel, then revise its authored region.
        let mut initial = door.clone();
        initial.as_object_mut().unwrap().remove("holes");
        let created = doc.execute(initial).unwrap();
        let original = doc.execute(json!({"command":"save"})).unwrap();
        let components = doc.execute(json!({
            "command":"query_components","object":created["operation"]["object"],"response":"full"
        })).unwrap();
        let mut recipe = components["items"][0]["recipe"].clone();
        recipe["holes"] = door["holes"].take();
        let mut door = recipe;
        door.as_object_mut().unwrap().remove("name");
        door["object"] = created["operation"]["object"].clone();
        door["region"] = created["operation"]["region"].clone();
        door["mode"] = json!("replace_region");
        door["pressing"] = json!([
            {"side":side,"points":[[1,1],[3,1],[3,3],[1,3]],"profile":[[0.1,-0.1]]},
            {"side":side,"points":[[3.5,2],[3.5,3],[4.5,3],[4.5,2]],"profile":[[0.1,0.2]]}
        ]);
        for invalid in [json!([]), json!([door["pressing"][0],door["pressing"][0]]),
                        json!({"side":"left","points":[[1,1],[3,1],[3,3]],"profile":[[0.1,0.1]]})] {
            let mut bad = door.clone();
            bad["pressing"] = invalid;
            assert!(doc.execute(bad).is_err());
            assert_eq!(doc.execute(json!({"command":"save"})).unwrap(), original);
        }
        let revised = doc.execute(door).unwrap();
        assert_eq!(revised["operation"]["component_id"], created["operation"]["component_id"]);
        let saved = doc.execute(json!({"command":"save"})).unwrap();
        let vertices = saved["mesh"]["vertices"].as_object().unwrap();
        for (z, count) in [(raised, 4), (recessed, 4), (untouched, 8)] {
            let matches = vertices.values().filter(|v| (v[2].as_f64().unwrap() - z).abs() < 1e-8);
            assert_eq!(matches.count(), count, "{side} at {z}");
        }
        let scan = doc.execute(json!({"command":"inspect_defects","spatial":true,"group_by":"object_pair"})).unwrap();
        assert_eq!(scan["complete"], true);
        assert_eq!(scan["finding_count"], 0);
        assert_eq!(scan["topology"]["disconnected_components"], 1);
        assert_eq!(scan["topology"]["boundary_edges"], 0);
        assert_eq!(scan["topology"]["inconsistent_winding_edges"], 0);
        doc.execute(json!({"command":"undo"})).unwrap();
        assert_eq!(doc.execute(json!({"command":"save"})).unwrap()["mesh"]["faces"], original["mesh"]["faces"]);
    }
}
