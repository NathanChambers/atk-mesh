use atk_mesh::Document;
use serde_json::{Value, json};

fn save(doc: &mut Document) -> Value {
    doc.execute(json!({"command":"save"})).unwrap()
}
fn recipe() -> Value {
    json!({"bounds":[[-1.3,-1.3,-1.3],[1.3,1.3,1.3]],"parts":[{"kind":"volume","id":"shell","radii":[1,0.9,0.8]}]})
}

#[test]
fn projected_network_builds_a_grid_with_more_than_512_segments() {
    let mut doc = Document::empty();
    let mut guides = Vec::new();
    let coord = |i: i32| (i - 12) as f64 / 32.;
    for i in 0..=24 {
        for axis in 0..2 {
            let name = format!("line{axis}_{i}");
            let mut points = Vec::new();
            for j in 0..=24 {
                let mut point = [coord(i), coord(j), 1.];
                point.swap(axis, 0);
                points.push(point);
            }
            doc.execute(json!({"command":"form_guide_set","name":name,"points":points})).unwrap();
            guides.push(name);
        }
    }
    let request = json!({"command":"build_structure","name":"net","recipe":recipe(),"options":{"spacing":0.2,"network":{"normal":[0,0,1],"guides":guides}}});
    let result = doc.execute(request).unwrap();
    assert_eq!(result["operation"]["quality"]["quads"], 24 * 24);
}
#[test]
fn preserve_depth_and_resolve_backing() {
    let mut doc = Document::empty();
    let mut r = json!({"command":"preview_structure","name":"a","recipe":{
        "bounds":[[-2,-2,-2],[2,2,2]],"parts":[
            {"kind":"box","id":"body","radii":[1,1,0.4],"locked":true},
            {"kind":"box","id":"support","radii":[0.4,0.4,0.18],"center":[0,0,-0.24],"locked":true},
            {"kind":"depression","id":"cup","radii":[0.6,0.6,0.7],"center":[0,0,0.4],"locked":true}],
        "constraints":[{"kind":"depth","start":[0,0,0.4],"end":[0,0,-0.29],"priority":0},
        {"kind":"wall","start":[0,0,-0.31],"end":[0,0,-0.51],"adjust":["support"],"travel":[0,0,-0.2]}]},
        "sections":[[[0,0,-1],[0,0,1]]],"probes":[[0,0,-0.51]],"slice":{"normal":[0,1,0],"up":[0,0,1],"width":2.5,"center":[0,0,0]}});
    let before = save(&mut doc);
    let failed = doc.execute(r.clone()).unwrap();
    assert_eq!(failed["solution"]["feasible"], false);
    assert!(failed.get("apply").is_none());
    assert!(
        failed["solution"]["constraints"][1]["shortfall"]
            .as_f64()
            .unwrap()
            > 0.08
    );
    r["recipe"]["parts"][1]["locked"] = json!(false);
    let solved = doc.execute(r).unwrap();
    assert_eq!(solved["solution"]["feasible"], true);
    assert_eq!(solved["solution"]["moves"][0]["id"], "support");
    assert!(solved["svg"].as_str().unwrap().contains("P0"));
    assert_eq!(before, save(&mut doc));
    doc.execute(solved["apply"].clone()).unwrap();
    assert_eq!(save(&mut doc)["mesh"]["vertices"], json!({}));
    assert!(doc.execute(solved["apply"].clone()).is_err());
}
#[test]
fn generate_and_edit_local() {
    let mut doc = Document::empty();
    let plan = json!({"command":"preview_structure","name":"ball","recipe":recipe(),"options":{"spacing":0.15,"fit":3}});
    let p = doc.execute(plan).unwrap();
    let first = doc.execute(p["apply"].clone()).unwrap();
    assert_eq!(p["quality"], first["operation"]["quality"]);
    let before = save(&mut doc);
    let mut copy = Document::empty();
    copy.execute(json!({"command":"load","project":before}))
        .unwrap();
    let mut next = recipe();
    next["parts"][0]["radii"][0] = json!(1.05);
    copy.execute(json!({"command":"regenerate_structure","name":"ball","center":[1,0,0],"radius":0.7,"recipe":next})).unwrap();
    let after = save(&mut copy);
    assert_eq!(before["mesh"]["faces"], after["mesh"]["faces"]);
    assert_ne!(before["mesh"]["vertices"], after["mesh"]["vertices"]);
    for (id, v) in before["mesh"]["vertices"].as_object().unwrap() {
        if v[0].as_f64().unwrap() < 0.3 {
            assert_eq!(v, &after["mesh"]["vertices"][id])
        }
    }
    copy.execute(json!({"command":"undo"})).unwrap();
    assert_eq!(
        before["mesh"]["vertices"],
        save(&mut copy)["mesh"]["vertices"]
    );
}

#[test]
fn intersecting_guides_and_counts() {
    let mut doc = Document::empty();
    for (name, points, closed) in [
        (
            "frame",
            json!([
                [-0.4, -0.4, 1],
                [0.4, -0.4, 1],
                [0.4, 0.4, 1],
                [-0.4, 0.4, 1]
            ]),
            true,
        ),
        ("u", json!([[-0.4, 0, 1], [0.4, 0, 1]]), false),
        ("v", json!([[0, -0.4, 1], [0, 0.4, 1]]), false),
    ] {
        doc.execute(json!({"command":"form_guide_set","name":name,"points":points,"closed":closed,"role":"flow"})).unwrap();
    }
    let request = json!({"command":"build_structure","name":"net","recipe":recipe(),"options":{"spacing":0.2,"network":{"normal":[0,0,1],"guides":["frame","u","v"],"counts":{"u":4,"v":3}}}});
    let p = doc.execute(request).unwrap();
    let q = &p["operation"];
    assert_eq!(q["layout"]["regions"].as_array().unwrap().len(), 4);
    assert_eq!(q["quality"]["quads"], 48);
    assert_eq!(q["vertices"].as_array().unwrap().len(), 63);
}
#[test]
fn guides_are_snapshot_dependencies_and_detachment_preserves_geometry() {
    let mut doc = Document::empty();
    let mut g =
        json!({"command":"form_guide_set","name":"ridge","points":[[-0.7,0,0],[0,0,0],[0.7,0,0]]});
    doc.execute(g.clone()).unwrap();
    let mut model = recipe();
    model["parts"] = json!([{"kind":"ridge","id":"branch","radius":0.21,"guide":"ridge"}]);
    let build = json!({"command":"build_structure","name":"branch","recipe":model,"options":{"spacing":0.105,"fit":1}});
    doc.execute(build).unwrap();
    g["points"][1][1] = json!(0.02);
    doc.execute(g).unwrap();
    let inspect = json!({"command":"inspect_structure","name":"branch"});
    let info = doc.execute(inspect.clone()).unwrap();
    assert_eq!(info["reference_guides_changed"], true);
    assert_eq!(info["output"]["guides_changed"], true);
    let before = save(&mut doc);
    doc.execute(json!({"command":"regenerate_structure","name":"branch","retopology":true}))
        .unwrap();
    assert_eq!(
        doc.execute(inspect).unwrap()["reference_guides_changed"],
        false
    );
    let after = save(&mut doc);
    assert_ne!(before["mesh"]["faces"], after["mesh"]["faces"]);
    doc.execute(json!({"command":"forget_structure","name":"branch"}))
        .unwrap();
    assert_eq!(
        save(&mut doc)["mesh"]["vertices"],
        after["mesh"]["vertices"]
    );
}

#[test]
fn seed_protects_perimeter_and_refuses_external_edits() {
    let mut d = Document::empty();
    let sections: Vec<_> = (0..7)
        .map(|j| {
            (0..7)
                .map(|i| [(i as f64 - 3.) * 0.14, (j as f64 - 3.) * 0.14, 0.72])
                .collect::<Vec<_>>()
        })
        .collect();
    let p = d
        .execute(json!({"command":"quad_strip","name":"seed","sections":sections}))
        .unwrap();
    let seed = json!({"object":1,"faces":p["operation"]["created_faces"],"origin":[0,0,0],"normal":[0,0,1],"up":[0,1,0],"scale":1,"max_move":0.09,"falloff":1});
    let before = save(&mut d);
    let result=d.execute(json!({"command":"build_structure","name":"seed","recipe":recipe(),"options":{"spacing":0.14,"seed":seed}})).unwrap();
    let mut after = save(&mut d);
    let op = &result["operation"];
    for v in op["layout"]["boundary"].as_array().unwrap() {
        assert_eq!(
            before["mesh"]["vertices"][v.to_string()],
            after["mesh"]["vertices"][v.to_string()]
        );
    }
    assert_eq!(before["mesh"]["faces"], after["mesh"]["faces"]);
    assert_ne!(before["mesh"]["vertices"], after["mesh"]["vertices"]);
    let overlap = json!({"command":"build_structure","name":"other","recipe":recipe(),"options":{"spacing":0.14,"seed":seed}});
    assert!(d.execute(overlap).unwrap_err().contains("detach structure"));
    assert_eq!(save(&mut d), after);
    let hits = d
        .execute(
            json!({"command":"probe_surface","structure":"seed","point":[0,0,2],"end":[0,0,-2]}),
        )
        .unwrap();
    assert_eq!(hits["status"], "ambiguous");
    after["mesh"]["vertices"]["1"][2] = json!(0.71);
    d.execute(json!({"command":"load","project":after}))
        .unwrap();
    let saved = save(&mut d);
    assert!(
        d.execute(json!({"command":"regenerate_structure","name":"seed"}))
            .unwrap_err()
            .contains("externally")
    );
    assert_eq!(save(&mut d), saved);
}

#[test]
fn thickness_and_clearance_are_measured_separately() {
    let mut d = Document::empty();
    let rows = json!([
        [[-0.7, -0.8, 0], [0.7, -0.8, 0]],
        [[-0.7, 0.65, 0], [0.7, 0.65, 0]],
        [[-0.7, 0.65, 0.4], [0.7, 0.65, 0.4]],
        [[-0.7, -0.35, 0.4], [0.7, -0.35, 0.4]]
    ]);
    let r = json!({"command":"define_structure","name":"fold","recipe":{"bounds":[[-1,-1,-1],[1,1,1]],"parts":[{"kind":"fold","id":"fold","rows":rows,"thickness":0.12}],"constraints":[{"kind":"clearance","start":[0,0,0.07],"end":[0,0,0.33]}]},"sections":[[[0,0,-1],[0,0,1]]]});
    let report = d.execute(r).unwrap();
    let section = report["operation"]["sections"][0].as_array().unwrap();
    assert_eq!(section.len(), 5);
    for i in [1, 3] {
        assert!((section[i]["length"].as_f64().unwrap() - 0.12).abs() < 1e-6);
    }
    assert!((section[2]["length"].as_f64().unwrap() - 0.28).abs() < 1e-6);
}

#[test]
fn review_without_geometry() {
    let mut doc = Document::empty();
    let plan = json!({"command":"preview_structure","name":"shape","recipe":recipe(),"probes":[[0,0,0.8]],"view":{"normal":[0,0,1],"up":[0,1,0],"center":[0,0,0],"width":2.6,"size":64}});
    let preview = doc.execute(plan).unwrap();
    assert_eq!(preview["view"]["marks"][0]["pixel"], json!([32, 32]));
    assert!(preview["view"]["hits"].as_u64().unwrap() > 1000);
    assert!(
        preview["view"]["png_base64"]
            .as_str()
            .unwrap()
            .starts_with("iVBOR")
    );
    assert!(
        save(&mut doc)["mesh"]["vertices"]
            .as_object()
            .unwrap()
            .is_empty()
    );
}

#[test]
fn controlled_grid_cap_avoids_high_valence_fan() {
    let mut doc = Document::empty();
    let ring: Vec<_> = (0..16)
        .map(|i| {
            let a = std::f64::consts::TAU * i as f64 / 16.;
            [a.cos() * 0.52, a.sin() * 0.45, 1.]
        })
        .collect();
    doc.execute(json!({"command":"form_guide_set","name":"rim","closed":true,"points":ring}))
        .unwrap();
    let r=doc.execute(json!({"command":"build_structure","name":"cap","recipe":recipe(),"options":{"spacing":0.15,"network":{"normal":[0,0,1],"guides":["rim"],"corner":1}}})).unwrap();
    assert_eq!(r["operation"]["quality"]["poles"], 0);
    assert_eq!(r["operation"]["quality"]["faces"], 64);
}
