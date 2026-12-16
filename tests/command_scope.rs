use atk_mesh::{Document, command_catalog};
use serde_json::json;

#[test]
fn public_catalog_has_audited_names_and_consistent_schemas() {
    let mut inventory = include_str!("fixtures/public-commands.txt").lines();
    let mut seen = std::collections::BTreeSet::new();
    for tool in command_catalog::cli_tools() {
        let name = tool["name"].as_str().unwrap();
        assert!(seen.insert(name), "duplicate {name}");
        assert_eq!(
            inventory.next(),
            Some(name),
            "update the public command list for {name}"
        );
        let schema = &tool["inputSchema"];
        for key in schema["required"].as_array().into_iter().flatten() {
            assert!(
                schema["properties"].get(key.as_str().unwrap()).is_some(),
                "{name} lacks {key}"
            );
        }
        let desc = tool["description"].as_str().unwrap();
        assert!(
            !desc.is_empty() && !desc.contains("See atk-mesh help for command details"),
            "{name} needs a summary"
        );
    }
    assert!(inventory.next().is_none());
}

#[test]
fn removing_metadata_preserves_geometry_and_supports_undo() {
    let mut d = Document::default();
    let cases = [
        (
            json!({"command":"region_define","object":1,"name":"patch","faces":[1]}),
            json!({"command":"region_remove","name":"patch"}),
        ),
        (
            json!({"command":"selection_define","name":"patch","kind":"faces","faces":[1]}),
            json!({"command":"selection_remove","name":"patch"}),
        ),
        (
            json!({"command":"rig_set","rig":{"bones":[{"name":"root","position":[0,0,0]}]}}),
            json!({"command":"rig_clear"}),
        ),
        (
            json!({"command":"vertex_color_set","object":1,"vertices":[1,2],"color":[1,0,0]}),
            json!({"command":"vertex_color_clear","object":1,"vertices":[1]}),
        ),
    ];
    for (setup, remove) in cases {
        d.execute(setup).unwrap();
        let before = d.execute(json!({"command":"save"})).unwrap()["mesh"].clone();
        d.execute(remove).unwrap();
        let after = d.execute(json!({"command":"save"})).unwrap()["mesh"].clone();
        assert_ne!(before, after);
        for key in ["faces", "vertices"] {
            assert_eq!(before[key], after[key]);
        }
        d.execute(json!({"command":"undo"})).unwrap();
        assert_eq!(
            before,
            d.execute(json!({"command":"save"})).unwrap()["mesh"]
        );
        d.execute(json!({"command":"redo"})).unwrap();
        assert_eq!(after, d.execute(json!({"command":"save"})).unwrap()["mesh"]);
    }
}

#[test]
fn layer_order_queries_are_read_only() {
    let mut d = Document::default();
    d.execute(json!({"command":"texture_create","texture":"coat","width":16,"height":16,"color":[0,0,1,1]})).unwrap();
    for name in ["first", "second"] {
        d.execute(json!({"command":"texture_layer_add","texture":"coat","layer":{"name":name,"color":[1,0,0,1]}})).unwrap();
    }
    d.execute(json!({"command":"texture_layer_move","texture":"coat","layer":"second","index":0}))
        .unwrap();
    let rev = d.revision();
    let layers = d
        .execute(json!({"command":"query_texture_layers","texture":"coat"}))
        .unwrap();
    assert_eq!(layers["items"][0]["name"], "second");
    assert_eq!(
        d.execute(json!({"command":"query_constructions"})).unwrap()["total"],
        0
    );
    assert_eq!(rev, d.revision());
}

#[test]
fn rotate_keeps_connectivity_while_dissolve_keeps_positions() {
    let mut d = Document::empty();
    d.execute(json!({"command":"surface_add","name":"fan","points":[[0,0,0],[1,0,0],[1,1,0],[0,1,0]],"polygons":[[0,1,2],[0,2,3]]})).unwrap();
    let before = d.execute(json!({"command":"save"})).unwrap();
    d.execute(json!({"command":"rotate","vertices":[1,2,3,4],"value":[0,90,0]}))
        .unwrap();
    let rotated = d.execute(json!({"command":"save"})).unwrap();
    assert_eq!(before["mesh"]["faces"], rotated["mesh"]["faces"]);
    assert_ne!(before["mesh"]["vertices"], rotated["mesh"]["vertices"]);
    d.execute(json!({"command":"dissolve_edges","object":1,"edges":[[1,3]]}))
        .unwrap();
    let after = d.execute(json!({"command":"save"})).unwrap();
    assert_eq!(rotated["mesh"]["vertices"], after["mesh"]["vertices"]);
    assert_eq!(after["mesh"]["faces"].as_object().unwrap().len(), 1);
}

#[test]
fn chart_scope_is_never_silently_widened() {
    let mut doc = Document::empty();
    doc.execute(json!({"command":"quad_strip","name":"disk","sections":[[[0,0,0],[1,0,0],[2,0,0]],[[0,1,0],[1.4,1,0],[2,1,0]],[[0,2,0],[1,2,0],[2,2,0]]]})).unwrap();
    let before = doc.execute(json!({"command":"save"})).unwrap();
    for tool in command_catalog::cli_tools() {
        let name = tool["name"].as_str().unwrap();
        let props = &tool["inputSchema"]["properties"];
        assert_eq!(props.get("chart").is_some(), name == "inspect_structure");
        assert_eq!(
            props.get("charts").is_some(),
            matches!(
                name,
                "regenerate_feature" | "regenerate_structure" | "preview_structure"
            )
        );
    }
    for request in [
        json!({"command":"optimize_surface","object":1,"max_move":0.5,"charts":["missing"]}),
        json!({"command":"optimize_surface","object":1,"max_move":0.5,"chart":"missing"}),
        json!({"command":"inspect_structure","chart":"missing"}),
    ] {
        assert!(doc.execute(request).unwrap_err().contains("chart"));
    }
    assert_eq!(before, doc.execute(json!({"command":"save"})).unwrap());
}

#[test]
fn empty_selection_cannot_widen_to_a_whole_object() {
    let mut d = Document::default();
    let before = d.execute(json!({"command":"save"})).unwrap();
    for q in [
        json!({"command":"optimize_surface","object":1,"faces":[],"max_move":0.1}),
        json!({"command":"freeze_surface","object":1,"name":"empty","faces":[]}),
        json!({"command":"remesh_surface","object":1,"vertices":[1],"method":"voxel","spacing":0.25}),
    ] {
        assert!(d.execute(q).is_err());
    }
    assert_eq!(before, d.execute(json!({"command":"save"})).unwrap());
}

#[test]
fn remesh_reports_resolution_and_enforces_budget_before_replacement() {
    let mut d = Document::default();
    let before = d.execute(json!({"command":"save"})).unwrap();
    let rev = d.revision();
    let mut q = json!({"command":"remesh_surface","object":1,"preview":true,"method":"voxel","spacing":0.25,"max_faces":2000});
    let report = d.execute(q.clone()).unwrap();
    let cost = report["operation"]["triangles"].as_u64().unwrap();
    assert_eq!(report["operation"]["old_faces"], 6);
    assert!(cost > 6);
    assert_eq!(d.revision(), rev);
    q["max_faces"] = json!(cost - 1);
    for preview in [true, false] {
        q["preview"] = json!(preview);
        assert!(d.execute(q.clone()).unwrap_err().contains("max_faces"));
    }
    assert_eq!(before, d.execute(json!({"command":"save"})).unwrap());
    let applied = d.execute(report["apply"].clone()).unwrap();
    assert_eq!(applied["operation"], report["operation"]);
    assert!(
        d.execute(report["apply"].clone())
            .unwrap_err()
            .contains("stale")
    );
    d.execute(json!({"command":"undo"})).unwrap();
    assert_eq!(
        before["mesh"],
        d.execute(json!({"command":"save"})).unwrap()["mesh"]
    );
}

#[test]
fn matching_coordinates_do_not_share_ids_but_loop_input_does() {
    for shared in [false, true] {
        let mut d = Document::empty();
        let rows: Vec<_> = (0..4)
            .map(|y| json!([[0, y, 0], [1, y, 0], [2, y, 0]]))
            .collect();
        let a = d
            .execute(json!({"command":"quad_strip","name":"strip","sections":rows[..2]}))
            .unwrap();
        let b = d
            .execute(
                json!({"command":"quad_strip","object":1,"mode":"append","sections":rows[2..]}),
            )
            .unwrap();
        let mut q = json!({"command":"quad_strip","object":1,"mode":"append"});
        if shared {
            q["loops"] = json!([a["operation"]["rings"][1], b["operation"]["rings"][0]])
        } else {
            q["sections"] = json!(rows[1..3])
        }
        d.execute(q).unwrap();
        let m = d.execute(json!({"command":"save"})).unwrap();
        assert_eq!(
            m["mesh"]["vertices"].as_object().unwrap().len(),
            if shared { 12 } else { 18 }
        );
        assert_eq!(m["mesh"]["faces"].as_object().unwrap().len(), 6);
    }
}
