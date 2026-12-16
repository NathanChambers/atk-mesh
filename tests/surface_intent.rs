use atk_mesh::Document;
use serde_json::{Value, json};

fn disk() -> Document {
    let mut d = Document::empty();
    let rows: Vec<_> = (0..5)
        .map(|j| {
            (0..5)
                .map(|i| [if i == 2 && j == 2 { 2.7 } else { i as f64 }, j as f64, 0.])
                .collect::<Vec<_>>()
        })
        .collect();
    d.execute(json!({"command":"quad_strip","name":"disk","sections":rows}))
        .unwrap();
    d
}
fn save(d: &mut Document) -> Value {
    d.execute(json!({"command":"save"})).unwrap()
}

#[test]
fn live_and_frozen_crossings_are_independent() {
    let mut d = disk();
    d.execute(json!({"command":"freeze_surface","object":1,"name":"before"}))
        .unwrap();
    let mut state = save(&mut d);
    for p in state["mesh"]["vertices"]
        .as_object_mut()
        .unwrap()
        .values_mut()
    {
        p[2] = json!(0.25);
    }
    d.execute(json!({"command":"load","project":state}))
        .unwrap();
    let mut r =
        json!({"command":"probe_surface","object":1,"point":[0.37,0.51,1],"end":[0.37,0.51,-1]});
    let hit = d.execute(r.clone()).unwrap();
    assert_eq!(hit["status"], "hit");
    assert_eq!(hit["nearest"]["point"][2], 0.25);
    r.as_object_mut().unwrap().remove("object");
    r["reference"] = json!("before");
    assert_eq!(d.execute(r.clone()).unwrap()["hits"][0]["point"][2], 0.);
    r["end"] = json!([0.37, 0.51, 0.1]);
    assert_eq!(d.execute(r).unwrap()["status"], "miss");
}

#[test]
fn frozen_surface_survives_reload_and_bounds_edits() {
    let mut d = disk();
    let freeze = json!({"command":"freeze_surface","object":1,"name":"input"});
    d.execute(freeze.clone()).unwrap();
    let before = save(&mut d);
    let mut d = Document::empty();
    d.execute(json!({"command":"load","project":before}))
        .unwrap();
    let initial = save(&mut d);
    for request in [
        freeze,
        json!({"command":"conform_surface","object":1,"reference":"gone","max_move":1}),
        json!({"command":"optimize_surface","object":1,"max_move":1,"targets":{"aspect_p95":0}}),
        json!({"command":"optimize_surface","object":1,"iterations":13,"max_move":1}),
    ] {
        assert!(d.execute(request).is_err());
        assert_eq!(save(&mut d), initial);
    }
    let r=d.execute(json!({"command":"optimize_surface","object":1,"max_move":0.12,"reference":"input","targets":{"deviation_max":0.00001}})).unwrap();
    assert!(r["operation"]["changed"].as_u64().unwrap() > 0);
    let after = save(&mut d);
    for (id, v) in initial["mesh"]["vertices"].as_object().unwrap() {
        let p = &after["mesh"]["vertices"][id];
        let distance = (0..3)
            .map(|k| (v[k].as_f64().unwrap() - p[k].as_f64().unwrap()).powi(2))
            .sum::<f64>()
            .sqrt();
        assert!(distance <= 0.120001);
        if [0, 1]
            .iter()
            .any(|&k| matches!(v[k].as_f64(), Some(0. | 4.)))
        {
            assert_eq!(v, p);
        }
    }
    d.execute(json!({"command":"forget_surface","name":"input"}))
        .unwrap();
    assert!(
        d.execute(json!({"command":"inspect_topology","object":1,"reference":"input"}))
            .is_err()
    );
}
#[test]
fn structural_guide_graph_is_acyclic() {
    let mut d = disk();
    let mut g = json!({"command":"form_guide_set","name":"root","role":"ridge","points":[[1,2,0],[2,2,0.5],[2,3,0]]});
    d.execute(g.clone()).unwrap();
    let mut child = g.clone();
    child["name"] = json!("child");
    child["parent"] = json!("root");
    d.execute(child).unwrap();
    let start = save(&mut d);
    g["parent"] = json!("child");
    assert!(d.execute(g.clone()).is_err());
    g["parent"] = Value::Null;
    g["sections"] = json!([{"at":0.8},{"at":0.4}]);
    assert!(d.execute(g).is_err());
    assert_eq!(save(&mut d), start);
}
#[test]
fn named_sheet_reloads_rebuilds_and_detects_stale_connectivity() {
    let host: Value = serde_json::from_str(include_str!("fixtures/ear-ridges.json")).unwrap();
    let mut fold: Value = serde_json::from_str(include_str!("fixtures/ear-sheet.json")).unwrap();
    let mut d = Document::empty();
    let patch=d.execute(json!({"command":"surface_add","name":"host","points":host["points"],"polygons":host["polygons"]})).unwrap();
    for guide in host["guides"].as_array().unwrap() {
        d.execute(guide.clone()).unwrap();
    }
    let release = fold["ridge_patch"]["sheet"]
        .as_object_mut()
        .unwrap()
        .remove("release")
        .unwrap();
    let a = release.as_array().unwrap();
    let sections: Vec<_> = (0..=a.len())
        .map(|i| json!({"at":i as f64/a.len() as f64,"release":a[i%a.len()]}))
        .collect();
    fold["outline"]["sections"] = json!(sections);
    d.execute(fold["outline"].clone()).unwrap();
    let plan=d.execute(json!({"command":"preview_patch","object":1,"feature":"ear","faces":patch["operation"]["created_faces"],"ridge_patch":fold["ridge_patch"]})).unwrap();
    d.execute(plan["apply"].clone()).unwrap();
    let project = save(&mut d);
    let mut copy = Document::empty();
    copy.execute(json!({"command":"load","project":project}))
        .unwrap();
    let request = json!({"command":"regenerate_feature","name":"ear"});
    copy.execute(request.clone()).unwrap();
    assert_eq!(project["mesh"]["faces"], save(&mut copy)["mesh"]["faces"]);
    let mut stale = project.clone();
    stale["mesh"]["surfaces"]["features"]["ear"]["vertices"][0] = json!(999999999);
    copy.execute(json!({"command":"load","project":stale}))
        .unwrap();
    assert_eq!(
        copy.execute(json!({"command":"query_surfaces"})).unwrap()["features"][0]["stale"],
        true
    );
    let before = save(&mut copy);
    assert!(copy.execute(request).is_err());
    assert_eq!(save(&mut copy), before);
}
