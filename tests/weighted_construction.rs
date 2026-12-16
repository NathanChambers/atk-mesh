use atk_mesh::Document;
use serde_json::{Value, json};

#[test]
fn measured_envelope_preserves_default_behavior() {
    let mut d = Document::empty();
    let mut controls = Vec::new();
    d.execute(json!({"command":"form_guide_set","name":"rail","points":[[0.02,0,0],[0.02,0.01,0],[0.02,0.02,0]]})).unwrap();
    for (i, width) in [0.002, 0.009].into_iter().enumerate() {
        d.execute(json!({"command":"form_guide_set","name":"rib","points":[[0,0,0],[0,0.01,0],[0,0.02,0]],"thickness":{"widths":[width,width*0.75,width*0.5],"direction":[1,0,0]}})).unwrap();
        let r = d
            .execute(
                json!({"command":"quad_strip","name":format!("ribbon{i}"),"envelope_guide":"rib"}),
            )
            .unwrap();
        let plain=d.execute(json!({"command":"quad_strip","name":format!("plain{i}"),"guides":["rib","rail"],"guide_sampling":"landmarks"})).unwrap();
        let state = d.execute(json!({"command":"save"})).unwrap();
        let point = |v: &Value| state["mesh"]["vertices"][v.to_string()].clone();
        for j in 0..3 {
            let row = &r["operation"]["rings"];
            let actual =
                point(&row[1][j])[0].as_f64().unwrap() - point(&row[0][j])[0].as_f64().unwrap();
            assert!((actual - width * (1. - j as f64 * 0.25)).abs() < 1e-10);
        }
        controls.push(
            plain["operation"]["rings"][0]
                .as_array()
                .unwrap()
                .iter()
                .map(point)
                .collect::<Vec<_>>(),
        );
    }
    assert_eq!(controls[0], controls[1]);
}

fn panel() -> (Document, Value) {
    let mut d = Document::empty();
    let rows: Vec<_> = (0..=4)
        .map(|j| {
            (0..=4)
                .map(|i| [i as f64, j as f64, 0.])
                .collect::<Vec<_>>()
        })
        .collect();
    let r = d
        .execute(json!({"command":"quad_strip","name":"panel","sections":rows}))
        .unwrap();
    for (name, pts) in [
        ("a", [[1., 2., 0.], [2., 2., 0.], [3., 2., 0.]]),
        ("b", [[2., 2., 0.], [2., 2.5, 0.], [2., 3., 0.]]),
    ] {
        d.execute(json!({"command":"form_guide_set","name":name,"points":pts,"thickness":{"direction":[0,0,1],"widths":[0.,0.25,0.]}})).unwrap();
    }
    let p = json!({"command":"preview_patch","object":1,"faces":r["operation"]["created_faces"],"ridge_patch":{"normal":[0,0,1],"up":[0,1,0],"spacing":0.25,"paths":[{"guide":"a","height":0.5},{"guide":"b","height":0.5,"join_start":true}]}});
    (d, p)
}

#[test]
fn fork_preview_undo_and_reload() {
    let (mut d, mut p) = panel();
    let before = d.execute(json!({"command":"save"})).unwrap();
    p["ridge_patch"]["paths"][1]["join_start"] = json!(false);
    assert!(d.execute(p.clone()).is_err());
    p["ridge_patch"]["paths"][1]["join_start"] = json!(true);
    let preview = d.execute(p).unwrap();
    assert_eq!(before, d.execute(json!({"command":"save"})).unwrap());
    let routes = &preview["routes"];
    assert!(routes["a"].as_array().unwrap().contains(&routes["b"][0]));
    d.execute(preview["apply"].clone()).unwrap();
    let saved = d.execute(json!({"command":"save"})).unwrap();
    let mut copy = Document::empty();
    copy.execute(json!({"command":"load","project":saved}))
        .unwrap();
    assert_eq!(
        saved["mesh"],
        copy.execute(json!({"command":"save"})).unwrap()["mesh"]
    );
    d.execute(json!({"command":"undo"})).unwrap();
    assert_eq!(
        before["mesh"],
        d.execute(json!({"command":"save"})).unwrap()["mesh"]
    );
}

#[test]
fn curved_ribbons_preserve_authored_order_and_reject_zero_width() {
    let mut d = Document::empty();
    for (name, points) in [
        ("curve", [[0, 0, 0], [1, 1, 0], [2, 1, 0]]),
        ("reverse", [[2, 1, 0], [1, 1, 0], [0, 0, 0]]),
    ] {
        d.execute(json!({"command":"form_guide_set","name":name,"points":points,"interpolation":"spline","thickness":{"direction":[0,0,1],"widths":[0.4]}})).unwrap();
        let guide = d
            .execute(json!({"command":"query_form_guides","names":[name],"samples":true}))
            .unwrap();
        let ribbon = d
            .execute(json!({"command":"quad_strip","name":name,"envelope_guide":name}))
            .unwrap();
        let saved = d.execute(json!({"command":"save"})).unwrap();
        for (side, row) in ribbon["operation"]["rings"]
            .as_array()
            .unwrap()
            .iter()
            .enumerate()
        {
            for (i, id) in row.as_array().unwrap().iter().enumerate() {
                assert_eq!(
                    saved["mesh"]["vertices"][id.to_string()],
                    guide["guides"][0]["envelope"][side][i]
                );
            }
        }
    }
    let (mut d, _) = panel();
    assert!(
        d.execute(json!({"command":"quad_strip","name":"bad","envelope_guide":"a"}))
            .is_err()
    );
}

#[test]
fn curl_is_local_and_invalid_edits_roll_back() {
    let (mut d, mut p) = panel();
    let snapshot = d.execute(json!({"command":"save"})).unwrap();
    let flat = d.execute(p.clone()).unwrap();
    p["ridge_patch"]["paths"][0]["curl"] = json!(0.7);
    let bent = d.execute(p.clone()).unwrap();
    assert_eq!(flat["routes"], bent["routes"]);
    assert_eq!(flat["boundary_positions"], bent["boundary_positions"]);
    assert_ne!(flat["interior"], bent["interior"]);
    let mut bad = bent["apply"].clone();
    bad["ridge_patch"]["paths"][0]["curl"] = json!(2.);
    assert!(d.execute(bad).unwrap_err().contains("curl"));
    p["ridge_patch"]["normal"] = json!([0, 1, 0]);
    assert!(d.execute(p).is_err());
    assert_eq!(snapshot, d.execute(json!({"command":"save"})).unwrap());
}

// The control contains only the unmodified host, open guides and profile
// parameters. No replacement vertices or manually authored ear faces.
#[test]
fn ear_rebuild_keeps_the_host_and_returns_over_the_bowl() {
    let control: Value = serde_json::from_str(include_str!("fixtures/ear-ridges.json")).unwrap();
    let mut d = Document::empty();
    let host=d.execute(json!({"command":"surface_add","name":"side","points":control["points"],"polygons":control["polygons"]})).unwrap();
    for guide in control["guides"].as_array().unwrap() {
        d.execute(guide.clone()).unwrap();
    }
    let preview=d.execute(json!({"command":"preview_patch","object":1,"faces":host["operation"]["created_faces"],"ridge_patch":control["ridge_patch"]})).unwrap();
    let result = d.execute(preview["apply"].clone()).unwrap();
    let op = &result["operation"];
    let m = d.execute(json!({"command":"save"})).unwrap();
    let coords = |id: &Value| -> [f64; 3] {
        serde_json::from_value(m["mesh"]["vertices"][id.to_string()].clone()).unwrap()
    };
    for (i, v) in preview["boundary"].as_array().unwrap().iter().enumerate() {
        assert_eq!(json!(coords(v)), preview["boundary_positions"][i]);
    }
    let mut edges = std::collections::BTreeSet::new();
    let mut ratios = Vec::new();
    let mut cuts = vec![Vec::new(); 6];
    for f in m["mesh"]["faces"].as_object().unwrap().values() {
        let ids = f.as_array().unwrap();
        assert_eq!(ids.len(), 4);
        let mut shortest = f64::INFINITY;
        let mut longest = 0.0_f64;
        for (i, j) in ids.iter().zip(ids.iter().cycle().skip(1)) {
            assert!(edges.insert((i.as_u64().unwrap(), j.as_u64().unwrap())));
            let a = coords(i);
            let b = coords(j);
            let len = (0..3).map(|k| (a[k] - b[k]).powi(2)).sum::<f64>().sqrt();
            shortest = shortest.min(len);
            longest = longest.max(len);
            for (k, y) in [-0.014, -0.007, 0., 0.006, 0.012, 0.017]
                .into_iter()
                .enumerate()
            {
                if (a[1] > y) != (b[1] > y) {
                    let t = (y - a[1]) / (b[1] - a[1]);
                    cuts[k].push((a[0] + t * (b[0] - a[0]), a[2] + t * (b[2] - a[2])));
                }
            }
        }
        ratios.push(longest / shortest);
    }
    ratios.sort_by(f64::total_cmp);
    assert!(ratios[ratios.len() * 95 / 100] < 7.097);
    for row in op["routes"].as_object().unwrap().values() {
        for pair in row.as_array().unwrap().windows(2) {
            assert!(edges.contains(&(pair[0].as_u64().unwrap(), pair[1].as_u64().unwrap())));
        }
    }
    for section in cuts {
        assert!(section.len() >= 4);
        assert!((100..=300).any(|i| {
            let z = -(i as f64) * 0.0001;
            let mut hits = Vec::new();
            for segment in section.chunks_exact(2) {
                let (x0, z0) = segment[0];
                let (x1, z1) = segment[1];
                if (z0 > z) != (z1 > z) {
                    hits.push(x0 + (x1 - x0) * (z - z0) / (z1 - z0));
                }
            }
            hits.sort_by(f64::total_cmp);
            hits.len() >= 3 && hits.windows(2).all(|p| p[1] - p[0] > 0.0003)
        }));
    }
}
#[test]
fn folded_panel_keeps_the_host_and_limits_poles() {
    let (mut doc, mut preview) = panel();
    let outline: Vec<_> = (0..16)
        .map(|i| {
            let a = std::f64::consts::TAU * i as f64 / 16.;
            [
                2. + 1.1 * a.cos(),
                2. + 1.2 * a.sin(),
                0.45 * (0.5 + 0.5 * a.cos()),
            ]
        })
        .collect();
    doc.execute(json!({"command":"form_guide_set","name":"fold","points":outline,"closed":true,"thickness":{"direction":[0,0,1],"widths":[0.14]}})).unwrap();
    preview["ridge_patch"] = json!({
        "normal":[0,0,1],"up":[0,1,0],"spacing":0.11,"fairing":1,
        "paths":[{"guide":"a","height":0.2}],
        "fields":[{"center":[2.45,2,0],"radii":[0.9,1],"depth":0.6}],
        "sheet":{"outline":"fold","center":[2,2,0],"columns":4,"inset":0.4,
            "release":[1,1,1,0.6,0.2,0,0,0,0,0,0,0,0.2,0.6,1,1]}
    });
    let before = doc.execute(json!({"command":"save"})).unwrap();
    let proposal = doc.execute(preview.clone()).unwrap();
    assert_eq!(proposal["sheet"]["poles"].as_array().unwrap().len(), 4);
    let mut bad = proposal["apply"].clone();
    bad["ridge_patch"]["sheet"]["release"] = json!([1.0]);
    assert!(doc.execute(bad).is_err());
    assert_eq!(before, doc.execute(json!({"command":"save"})).unwrap());
    let result = doc.execute(proposal["apply"].clone()).unwrap();
    assert_eq!(result["operation"]["sheet"], proposal["sheet"]);
    let saved = doc.execute(json!({"command":"save"})).unwrap();
    for v in proposal["boundary"].as_array().unwrap() {
        assert_eq!(
            before["mesh"]["vertices"][v.to_string()],
            saved["mesh"]["vertices"][v.to_string()]
        );
    }
    let mut copy = Document::empty();
    copy.execute(json!({"command":"load","project":saved}))
        .unwrap();
    assert_eq!(
        saved["mesh"],
        copy.execute(json!({"command":"save"})).unwrap()["mesh"]
    );
    doc.execute(json!({"command":"undo"})).unwrap();
    assert_eq!(
        before["mesh"],
        doc.execute(json!({"command":"save"})).unwrap()["mesh"]
    );
}

#[test]
fn sheet_lobule_has_three_distinct_layers_and_four_interior_poles() {
    let host: Value = serde_json::from_str(include_str!("fixtures/ear-ridges.json")).unwrap();
    let fold: Value = serde_json::from_str(include_str!("fixtures/ear-sheet.json")).unwrap();
    let mut doc = Document::empty();
    let patch=doc.execute(json!({"command":"surface_add","name":"host","points":host["points"],"polygons":host["polygons"]})).unwrap();
    for guide in host["guides"].as_array().unwrap() {
        doc.execute(guide.clone()).unwrap();
    }
    doc.execute(fold["outline"].clone()).unwrap();
    let plan=doc.execute(json!({"command":"preview_patch","object":1,"faces":patch["operation"]["created_faces"],"ridge_patch":fold["ridge_patch"]})).unwrap();
    let applied = doc.execute(plan["apply"].clone()).unwrap();
    let state = doc.execute(json!({"command":"save"})).unwrap();
    let mesh = &state["mesh"];
    let point = |id: &Value| {
        serde_json::from_value::<[f64; 3]>(mesh["vertices"][id.to_string()].clone()).unwrap()
    };
    let mut edges = std::collections::BTreeSet::new();
    let mut cuts = Vec::new();
    for face in mesh["faces"].as_object().unwrap().values() {
        let row = face.as_array().unwrap();
        assert_eq!(row.len(), 4);
        let mut intersections = Vec::new();
        for (a, b) in row.iter().zip(row.iter().cycle().skip(1)) {
            assert!(edges.insert((a.as_u64().unwrap(), b.as_u64().unwrap())));
            let p = point(a);
            let q = point(b);
            if (p[1] > -0.030) != (q[1] > -0.030) {
                let t = (-0.030 - p[1]) / (q[1] - p[1]);
                intersections.push((p[0] + (q[0] - p[0]) * t, p[2] + (q[2] - p[2]) * t));
            }
        }
        for pair in intersections.chunks_exact(2) {
            let [(x0, z0), (x1, z1)] = [pair[0], pair[1]];
            if (z0 > -0.003) != (z1 > -0.003) {
                cuts.push(x0 + (x1 - x0) * (-0.003 - z0) / (z1 - z0));
            }
        }
    }
    cuts.sort_by(f64::total_cmp);
    assert_eq!(cuts.len(), 3);
    assert!(cuts[1] - cuts[0] > 0.003 && cuts[2] - cuts[1] > 0.003);
    let boundary = plan["boundary"].as_array().unwrap();
    let poles = mesh["vertices"]
        .as_object()
        .unwrap()
        .keys()
        .map(|k| k.parse::<u64>().unwrap())
        .filter(|id| {
            !boundary.contains(&json!(id)) && edges.iter().filter(|e| e.0 == *id).count() != 4
        })
        .count();
    assert_eq!(poles, 4);
    assert_eq!(
        applied["operation"]["sheet"]["poles"]
            .as_array()
            .unwrap()
            .len(),
        poles
    );
}
