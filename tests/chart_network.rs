use atk_mesh::Document;
use serde_json::{Value, json};

fn panel() -> (Document, Value) {
    let mut d = Document::empty();
    d.execute(json!({"command":"define_structure","name":"panel","recipe":{"bounds":[[-1.4,-1.4,-1.4],[1.4,1.4,1.4]],"parts":[{"kind":"box","id":"panel","radii":[1,1,0.08]}]}})).unwrap();
    let mut guides = |name: String, points: Value| {
        d.execute(json!({"command":"form_guide_set","name":name,"role":"flow","points":points,"closed":false})).unwrap();
    };
    let mut last = [0., 0.];
    let mut charts = vec![];
    for (i, [x, z]) in [[0.4, 0.08], [1., 0.08], [1., -0.08], [0.4, -0.08]]
        .into_iter()
        .enumerate()
    {
        guides(format!("v{i}"), json!([[x, -0.4, z], [x, 0.4, z]]));
        if i > 0 {
            for (k, y) in [("b", -0.4), ("t", 0.4)] {
                guides(format!("{k}{i}"), json!([[last[0], y, last[1]], [x, y, z]]));
            }
            charts.push(json!({"id":i.to_string(),"edges":[format!("b{i}"),format!("v{i}"),format!("-t{i}"),format!("-v{}",i-1)],"normal":if i==2{[1,0,0]}else{[0,0,1]},"hit":usize::from(i==3)}));
        }
        last = [x, z];
    }
    (
        d,
        json!({"command":"preview_structure","name":"panel","options":{"spacing":0.08,"fit":0,"network":{"charts":charts,"counts":{"v0":10,"b2":2}}}}),
    )
}
fn save(d: &mut Document) -> Value {
    d.execute(json!({"command":"save"})).unwrap()
}

#[test]
fn shared_network_accepts_more_than_64_charts() {
    let (mut doc, mut request) = panel();
    let mut charts = Vec::new();
    for i in 0..=65 {
        let x = (i as f64 - 32.) * 0.02;
        let right = format!("rail{i}");
        doc.execute(json!({"command":"form_guide_set","name":right,"points":[[x,0,0.08],[x,0.02,0.08]]})).unwrap();
        if i == 0 {
            continue;
        }
        for (prefix, y) in [("top", 0.02), ("bottom", 0.)] {
            let name = format!("{prefix}{i}");
            doc.execute(json!({"command":"form_guide_set","name":name,"points":[[x-0.02,y,0.08],[x,y,0.08]]})).unwrap();
        }
        let edges = [format!("bottom{i}"), right, format!("-top{i}"), format!("-rail{}", i-1)];
        charts.push(json!({"id":i.to_string(),"edges":edges,"normal":[0,0,1],"hit":0}));
    }
    request["options"]["network"] = json!({"charts":charts});
    let plan = doc.execute(request).unwrap();
    let built = doc.execute(plan["apply"].clone()).unwrap();
    assert_eq!(built["operation"]["quality"]["quads"], 65);
    assert_eq!(built["operation"]["vertices"].as_array().unwrap().len(), 132);
}

#[test]
fn hidden_return_and_shared_vertices_survive_local_rebuild() {
    let (mut d, q) = panel();
    let plan = d.execute(q).unwrap();
    let apply = plan["apply"].clone();
    let out = d.execute(apply.clone()).unwrap()["operation"].clone();
    assert_eq!(out["quality"]["poles"], 0);
    let seam = &out["layout"]["seams"]["v2"];
    assert_eq!(seam["vertices"].as_array().unwrap().len(), 11);
    assert!(seam["normal_jump_max_degrees"].as_f64().unwrap() > 89.);
    assert!(d.execute(apply).is_err());
    let before = save(&mut d);
    let mut d = Document::empty();
    d.execute(json!({"command":"load","project":before}))
        .unwrap();
    let inspect = d
        .execute(json!({"command":"inspect_structure","name":"panel","chart":"3"}))
        .unwrap();
    assert_eq!(inspect["chart"]["hit"], 1);
    d.execute(json!({"command":"form_guide_set","name":"v1","role":"flow","points":[[1,-0.4,0.08],[0.99,0,0.08],[1,0.4,0.08]]})).unwrap();
    let changed = d
        .execute(json!({"command":"regenerate_structure","name":"panel","charts":["1"]}))
        .unwrap();
    assert_eq!(
        changed["operation"]["layout"]["affected"],
        json!(["1", "2"])
    );
    let after = save(&mut d);
    assert_eq!(before["mesh"]["faces"], after["mesh"]["faces"]);
    for v in seam["vertices"].as_array().unwrap() {
        let key = v.to_string();
        assert_eq!(
            before["mesh"]["vertices"][&key],
            after["mesh"]["vertices"][&key]
        );
    }
    d.execute(json!({"command":"undo"})).unwrap();
    d.execute(json!({"command":"redo"})).unwrap();
    assert_eq!(save(&mut d)["mesh"], after["mesh"]);
}

fn add_fold_patch(doc: &mut Document) -> Value {
    let patch: Value = serde_json::from_str(include_str!("fixtures/ear-ridges.json")).unwrap();
    let result = doc.execute(json!({
        "command":"surface_add", "name":"host",
        "points":patch["points"], "polygons":patch["polygons"]
    })).unwrap();
    result["operation"]["created_faces"].clone()
}

#[test]
fn sheet_charts_share_boundaries_and_mask_local_edits() {
    let mut d = Document::empty();
    let faces = add_fold_patch(&mut d);
    let host: Value = serde_json::from_str(include_str!("fixtures/ear-ridges.json")).unwrap();
    let f: Value = serde_json::from_str(include_str!("fixtures/ear-sheet.json")).unwrap();
    for g in host["guides"].as_array().unwrap() {
        d.execute(g.clone()).unwrap();
    }
    d.execute(f["outline"].clone()).unwrap();
    let mut patch = f["ridge_patch"].clone();
    patch["sheet"]["charts"] = json!({"attachment":7,"rear":5,"rim":4,"front":6});
    let preview=d.execute(json!({"command":"preview_patch","object":1,"faces":faces,"feature":"fold","ridge_patch":patch})).unwrap();
    let output = d.execute(preview["apply"].clone()).unwrap();
    let c = &output["operation"]["charts"];
    assert_eq!(c["attachment"]["entry"].as_array().unwrap().len(), 56);
    for pair in ["attachment", "rear", "rim", "front", "cap"].windows(2) {
        assert_eq!(c[pair[0]]["exit"], c[pair[1]]["entry"]);
    }
    let before = save(&mut d);
    patch["fields"][0]["depth"] = json!(0.0109);
    let r=d.execute(json!({"command":"regenerate_feature","name":"fold","charts":["cap"],"ridge_patch":patch})).unwrap();
    assert!(r["operation"]["changed"].as_u64().unwrap() > 0);
    let after = save(&mut d);
    let protected = c["cap"]["range"][0].as_u64().unwrap() as usize;
    for face in &output["operation"]["created_faces"].as_array().unwrap()[..protected] {
        for id in before["mesh"]["faces"][face.to_string()]
            .as_array()
            .unwrap()
        {
            assert_eq!(
                before["mesh"]["vertices"][id.to_string()],
                after["mesh"]["vertices"][id.to_string()]
            );
        }
    }
    assert!(
        d.execute(json!({"command":"regenerate_feature","name":"fold","charts":["invalid"]}))
            .is_err()
    );
    assert_eq!(after, save(&mut d));
}

#[test]
fn charted_fit_recovers_from_a_subdivision_only_collision() {
    let mut d = Document::empty();
    let faces = add_fold_patch(&mut d);
    let fixture: Value =
        serde_json::from_str(include_str!("fixtures/chart-subdivision.json")).unwrap();
    d.execute(fixture["guide"].clone()).unwrap();
    let mut q = json!({"command":"preview_patch","object":1,"feature":"fold","faces":faces,"ridge_patch":fixture["ridge_patch"]});
    let before = save(&mut d);
    assert!(
        d.execute(q.clone())
            .unwrap_err()
            .contains("subdivision check failed")
    );
    q["fit_sheet"] = json!(true);
    let plan = d.execute(q).unwrap();
    assert_eq!(before, save(&mut d));
    assert_eq!(plan["apply"]["ridge_patch"]["fairing"], 1);
    d.execute(plan["apply"].clone()).unwrap();
    d.execute(json!({"command":"subdivision_surface","source":1,"name":"check","levels":1}))
        .unwrap();
    let report = d
        .execute(
            json!({"command":"inspect_defects","object":2,"response":"full","max_pairs":2000000}),
        )
        .unwrap();
    assert_eq!(report["complete"], true);
    assert_eq!(report["total"], 0);
}

#[test]
fn impossible_layouts_leave_no_output() {
    let (mut d, q) = panel();
    let before = save(&mut d);
    for (path, value, error) in [
        ("/counts/v3", json!(12), "conflicting"),
        ("/charts/2/hit", json!(4), "missing"),
        ("/charts/2/edges/3", json!("v2"), "opposite"),
        ("/charts/1/id", json!("1"), "duplicate"),
    ] {
        let mut trial = q.clone();
        let net = &mut trial["options"]["network"];
        if path == "/counts/v3" {
            net["counts"]["v3"] = value
        } else {
            *net.pointer_mut(path).unwrap() = value
        }
        let msg = d.execute(trial).unwrap_err();
        assert!(msg.contains(error), "{msg}");
        assert_eq!(before, save(&mut d));
    }
}
