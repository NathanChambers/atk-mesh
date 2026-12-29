use atk_mesh::Document;
use serde_json::{Value, json};

fn sheets() -> Document {
    let mut doc = Document::empty();
    let mut points = vec![];
    let mut polygons = vec![];
    for z in [0., 0.01] {
        for y in 0..5 {
            for x in 0..5 {
                let i = points.len();
                points.push([x as f64, y as f64, z]);
                if x < 4 && y < 4 {
                    polygons.push([i, i + 1, i + 6, i + 5]);
                }
            }
        }
    }
    doc.execute(
        json!({"command":"surface_add","name":"layers","points":points,"polygons":polygons}),
    )
    .unwrap();
    doc
}
fn brush() -> Value {
    json!({"command":"sculpt_profile","object":1,"strokes":[{"vertices":[11,15],"width":2,"profile":[[-1,0],[-0.5,-0.1],[0,0.2],[1,0]],"fade_start":1,"fade_end":1}]})
}
fn state(doc: &mut Document) -> Value {
    doc.execute(json!({"command":"inspect_region","object":1,"response":"full"}))
        .unwrap()
}
#[test]
fn tapered_signed_profile_uses_one_sheet_and_preserves_connectivity() {
    let mut doc = sheets();
    let initial = state(&mut doc);
    let mut cmd = brush();
    cmd["pinned"] = json!([12]);
    let r = doc.execute(cmd).unwrap();
    assert_eq!(r["operation"]["profiles"][0]["vertices"], 14);
    let after = state(&mut doc);
    assert_eq!(initial["faces"], after["faces"]);
    for id in [11, 12, 15, 38] {
        assert_eq!(
            initial["vertices"][id.to_string()],
            after["vertices"][id.to_string()]
        );
    }
    for (id, z) in [(13, 0.2), (18, -0.1), (8, 0.1)] {
        assert!((after["vertices"][id.to_string()][2].as_f64().unwrap() - z).abs() < 1e-12);
    }
    doc.execute(json!({"command":"undo"})).unwrap();
    assert_eq!(state(&mut doc)["vertices"], initial["vertices"]);
}
#[test]
fn rejects_disconnected_anchors_and_invalid_profile_without_changes() {
    let mut doc = sheets();
    let rev = doc.revision();
    let mut cmd = brush();
    cmd["strokes"][0]["vertices"] = json!([11, 40]);
    assert!(doc.execute(cmd).is_err());
    let mut cmd = brush();
    cmd["strokes"][0]["profile"][1][0] = json!(0);
    assert!(doc.execute(cmd).is_err());
    assert_eq!(doc.revision(), rev);
}
#[test]
fn named_path_and_coarse_sampling_report() {
    let mut doc = sheets();
    doc.execute(json!({"command":"form_guide_set","name":"ridge","closed":false,"points":[[0,2,0],[4,2,0]]})).unwrap();
    let mut cmd = brush();
    let s = &mut cmd["strokes"][0];
    s.as_object_mut().unwrap().remove("vertices");
    s["guide"] = json!("ridge");
    s["seed"] = json!(13);
    s["width"] = json!(1.25);
    let result = doc.execute(cmd).unwrap();
    assert_eq!(result["operation"]["profiles"][0]["coarse"], true);
    assert!((state(&mut doc)["vertices"]["13"][2].as_f64().unwrap() - 0.2).abs() < 1e-12);
}

#[test]
fn softening_keeps_pins_and_endpoints_fixed() {
    let mut doc = sheets();
    let before = state(&mut doc);
    let mut cmd = brush();
    cmd["smooth_passes"] = json!(2);
    cmd["pinned"] = json!([12]);
    doc.execute(cmd).unwrap();
    let after = state(&mut doc);
    for id in ["11", "12", "15", "38"] {
        assert_eq!(after["vertices"][id], before["vertices"][id]);
    }
    let z = after["vertices"]["13"][2].as_f64().unwrap();
    assert!(z > 0. && z < 0.2);
}

#[test]
fn world_space_fold_tapers_and_stays_on_the_nearest_sheet() {
    let mut doc = sheets();
    let mut request = json!({"command":"deform","action":"profile","object":1,"strokes":[{
        "points":[[0,2,0],[4,2,0]],"width":2,"end_width":0.8,"profile":[[-1,0],[0,0.2],[1,0]]
    }]});
    doc.execute(request.clone()).unwrap();
    let after = state(&mut doc);
    assert!(after["vertices"]["6"][2].as_f64().unwrap() > 0.08);
    assert_eq!(after["vertices"]["10"][2], 0.0);
    assert_eq!(after["vertices"]["38"][2], 0.01);

    request["strokes"][0]["end_width"] = json!(0);
    assert!(doc.execute(request.clone()).is_err());
    request["strokes"][0]["end_width"] = json!(1);
    request["strokes"][0]["points"][0] = json!([0,2,8]);
    assert!(doc.execute(request).is_err());
}
