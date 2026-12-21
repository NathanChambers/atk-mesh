use atk_mesh::Document;
use serde_json::{Value, json};

#[test]
fn panel_cut_requires_explicit_rebinding_to_both_rims() {
    let mut d = Document::empty();
    d.execute(json!({"command":"connect","action":"strip","name":"body","sections":[[[-2,-2,0],[2,-2,0]],[[-2,2,0],[2,2,0]]]})).unwrap();
    d.execute(json!({"command":"form_guide_set","name":"loop","closed":true,"points":[[-1,-1,0],[1,-1,0],[1,1,0],[-1,1,0]]})).unwrap();
    d.execute(json!({"command":"surface_control","action":"define","name":"joint","definition":{"bands":{"body":{"objects":[1]}}}})).unwrap();
    d.execute(json!({"command":"object_separate_faces","object":1,"panel":{"name":"Cover","guide":"loop","normal":[0,0,1],"gap":0.04}})).unwrap();
    let query = json!({"command":"query_surface_controls","name":"joint"});
    assert_eq!(d.execute(query.clone()).unwrap()["stale"], true);
    let def = json!({"bands":{"body":{"objects":[1]},"panel":{"objects":[2]}},"seams":[{"bands":["body","panel"],"max_gap":0.06}]});
    let mut preview = query.clone();
    preview["definition"] = def.clone();
    assert_eq!(d.execute(preview).unwrap()["seam_pairs"], 4);
    d.execute(
        json!({"command":"surface_control","action":"rebind","name":"joint","definition":def}),
    )
    .unwrap();
    assert_eq!(d.execute(query).unwrap()["seam_pairs"], 4);
}

fn panels() -> Document {
    let mut d = Document::empty();
    for (name, x) in [("a", 0.), ("b", 2.1)] {
        d.execute(json!({"command":"surface_add","name":name,"points":[[x,0,0],[x+1.,0,0],[x+2.,0,0],[x+2.,1,0],[x+1.,1,0],[x,1,0]],"polygons":[[0,1,4,5],[1,2,3,4]]})).unwrap();
    }
    for name in ["rail", "section"] {
        d.execute(json!({"command":"form_guide_set","name":name,"points":[[2,0,0],[2,1,0]]}))
            .unwrap();
    }
    d
}
fn definition() -> Value {
    json!({"bands":{"a":{"objects":[1]},"b":{"objects":[2]},"fixed":{"objects":[1],"vertices":[1],"rings":1}},
 "seams":[{"bands":["a","b"],"max_gap":0.11}],"pinned":["fixed"],
 "links":[{"guide":"rail","point":0,"band":"a","radii":[3,2,2],"shared":[{"guide":"section","point":0}]}]})
}
fn save(d: &mut Document) -> Value {
    d.execute(json!({"command":"save"})).unwrap()
}
#[test]
fn linked_guide_survives_reload_and_undo() {
    let mut d = panels();
    let preview = d
        .execute(
            json!({"command":"query_surface_controls","name":"joint","definition":definition()}),
        )
        .unwrap();
    assert_eq!(preview["seam_pairs"], 2);
    assert_eq!(preview["pinned"], 3);
    d.execute(json!({"command":"surface_control","name":"joint","action":"define","definition":definition()})).unwrap();
    let before = save(&mut d);
    let mut d = Document::empty();
    d.execute(json!({"command":"load","project":before}))
        .unwrap();
    let edit = json!({"command":"form_guide_set","name":"rail","points":[[2,0,0.1],[2,1,0]]});
    d.execute(json!({"command":"transaction","commit":false,"commands":[edit]}))
        .unwrap();
    assert_eq!(save(&mut d)["mesh"], before["mesh"]);
    d.execute(edit).unwrap();
    let after = save(&mut d);
    let v = &after["mesh"]["vertices"];
    assert_eq!(v["3"][2], 0.05);
    assert_eq!(v["7"][2], v["3"][2]);
    assert_eq!(v["2"], before["mesh"]["vertices"]["2"]);
    assert_eq!(after["mesh"]["form_guides"]["section"]["points"][0][2], 0.1);
    assert!(
        d.execute(json!({"command":"form_guide_remove","name":"section"}))
            .is_err()
    );
    d.execute(json!({"command":"undo"})).unwrap();
    assert_eq!(save(&mut d)["mesh"], before["mesh"]);
    d.execute(json!({"command":"redo"})).unwrap();
    assert_eq!(save(&mut d)["mesh"], after["mesh"]);
}
#[test]
fn dimension_failure_is_atomic_and_topology_requires_repair() {
    let mut d = panels();
    let mut def = definition();
    def["dimensions"] = json!([{"vertices":[1,3],"target":2,"tolerance":0.00001}]);
    d.execute(
        json!({"command":"surface_control","action":"define","name":"joint","definition":def}),
    )
    .unwrap();
    let before = save(&mut d);
    let edit = json!({"command":"surface_control","action":"apply","name":"joint","steps":[{"kind":"translate","band":"a","delta":[0.2,0,0]}]});
    assert!(d.execute(edit).unwrap_err().contains("dimension"));
    assert_eq!(save(&mut d)["mesh"], before["mesh"]);
    d.execute(json!({"command":"triangulate","object":1}))
        .unwrap();
    let query = json!({"command":"query_surface_controls","name":"joint"});
    assert_eq!(d.execute(query.clone()).unwrap()["stale"], true);
    d.execute(json!({"command":"surface_control","action":"rebind","name":"joint"}))
        .unwrap();
    assert_eq!(d.execute(query).unwrap()["seam_pairs"], 2);
}
#[test]
fn section_diagnostics_detect_a_crease() {
    let mut d = panels();
    let inspect = json!({"command":"inspect_continuity","sections":[[[3,2,1],[7,8,9]]]});
    let flat = d.execute(inspect.clone()).unwrap();
    assert_eq!(flat["max_tangent_degrees"], 0.);
    assert_eq!(flat["max_curvature_delta"], 0.);
    let mut saved = save(&mut d);
    saved["mesh"]["vertices"]["8"][2] = json!(0.5);
    d.execute(json!({"command":"load","project":saved}))
        .unwrap();
    let crease = d.execute(inspect).unwrap();
    assert!(crease["max_tangent_degrees"].as_f64().unwrap() > 20.);
    // The three samples fit z = x - x²/2 in local coordinates.
    let curvature = crease["max_curvature_delta"].as_f64().unwrap();
    assert!((curvature - 1.0 / 2_f64.powf(1.5)).abs() < 1e-10);
    assert!(
        d.execute(json!({"command":"inspect_continuity","sections":[[[3,3,1],[7,8,9]]]}))
            .is_err()
    );
}
