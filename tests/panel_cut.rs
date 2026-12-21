use atk_mesh::Document;
use serde_json::{Value, json};

fn sheet() -> Document {
    let mut doc = Document::empty();
    doc.execute(json!({"command":"connect","action":"strip","name":"Sloping test sheet","sections":[[[-2,-2,-1],[2,-2,1]],[[-2,2,-1],[2,2,1]]]})).unwrap();
    doc
}

fn panel() -> Value {
    json!({"command":"object_separate_faces","object":1,"panel":{"name":"Cover","guide":"loop","normal":[0,0,1],"gap":0.04}})
}

#[test]
fn spline_inside_one_quad_on_incline_preserves_gap_and_history() {
    let mut doc = sheet();
    doc.execute(json!({"command":"form_guide_set","name":"loop","closed":true,"interpolation":"spline","points":[[-0.61,0,0],[-0.4,0.47,0],[0.08,0.56,0],[0.55,0.31,0],[0.62,-0.23,0],[0.1,-0.54,0],[-0.42,-0.43,0]]})).unwrap();
    let before = doc.execute(json!({"command":"save"})).unwrap();
    let cut = doc.execute(panel()).unwrap();
    let info = &cut["operation"]["panel"];
    assert_eq!(info["split_faces"], 1);
    assert!(info["inner"].as_array().unwrap().len() >= 56);
    let measured = info["measured"]["minimum"].as_f64().unwrap();
    assert!((measured - 0.04).abs() < 1e-7, "{measured}");
    for point in cut["mesh"]["vertices"].as_object().unwrap().values() {
        let expected = point[0].as_f64().unwrap() * 0.5;
        assert!((point[2].as_f64().unwrap() - expected).abs() < 1e-9);
    }
    assert_eq!(
        doc.execute(json!({"command":"undo"})).unwrap()["mesh"],
        before["mesh"]
    );
    assert_eq!(
        doc.execute(json!({"command":"redo"})).unwrap()["mesh"],
        cut["mesh"]
    );
    let check = doc.execute(json!({"command":"inspect_defects"})).unwrap();
    assert_eq!(check["total"], 0);
}

#[test]
fn rejects_open_missed_and_overlapping_cuts_without_changes() {
    let mut doc = sheet();
    for guide in [
        json!({"points":[[0,0,0],[1,0,0],[1,1,0]],"closed":false}),
        json!({"points":[[0,0,0],[3,0,0],[1,1,0]],"closed":true}),
        json!({"points":[[-1,-1,0],[1,1,0],[1,-1,0],[-1,1,0]],"closed":true}),
        json!({"points":[[-1,-1,0],[1,-1,0],[1,1.99,0],[-1,1.99,0]],"closed":true}),
    ] {
        doc.execute(json!({"command":"form_guide_set","name":"loop","closed":guide["closed"],"points":guide["points"]})).unwrap();
        let before = doc.execute(json!({"command":"save"})).unwrap();
        assert!(doc.execute(panel()).is_err());
        assert_eq!(doc.execute(json!({"command":"save"})).unwrap(), before);
    }
}

#[test]
fn curved_sheet_keeps_corner_shading_and_closed_rims_across_save() {
    let mut doc = Document::empty();
    doc.execute(json!({"command":"connect","action":"strip","name":"Cowl","sections":[[[-2,-2,0],[0,-2,0.4],[2,-2,0]],[[-2,2,0],[0,2,0.4],[2,2,0]]]})).unwrap();
    doc.execute(json!({"command":"shade_smooth","object":1,"angle":60}))
        .unwrap();
    doc.execute(json!({"command":"form_guide_set","name":"loop","closed":true,"interpolation":"spline","points":[[-0.91,0,0],[-0.5,0.57,0],[0.1,0.7,0],[0.65,0.38,0],[0.72,-0.35,0],[0.1,-0.66,0],[-0.56,-0.61,0]]})).unwrap();
    let result = doc.execute(panel()).unwrap();
    let info = &result["operation"]["panel"];
    assert_eq!(info["split_faces"], 2);
    assert!(info["measured"]["minimum"].as_f64().unwrap() > 0.038);
    assert!(
        info["measured"]["max_vertex_to_opposite_rim"]
            .as_f64()
            .unwrap()
            < 0.042
    );
    let saved = doc.execute(json!({"command":"save"})).unwrap();
    let normals = &saved["mesh"]["panel_normals"];
    assert!(!normals.as_object().unwrap().is_empty());
    doc.execute(json!({"command":"load","project":saved}))
        .unwrap();
    let reloaded = doc.execute(json!({"command":"save"})).unwrap();
    assert_eq!(reloaded["mesh"]["panel_normals"], *normals);
    let loops = doc
        .execute(json!({"command":"query_boundaries","object":2}))
        .unwrap();
    assert_eq!(loops["total"], 1);
    assert_eq!(loops["items"][0]["closed"], true);
    let flat = doc
        .execute(json!({"command":"shade_smooth","object":2,"angle":0}))
        .unwrap();
    assert!(
        flat["mesh"]["panel_normals"].as_object().unwrap().len()
            < normals.as_object().unwrap().len()
    );
}

#[test]
fn discover_curved_panel_help() {
    let mut doc = Document::empty();
    let result = doc
        .execute(json!({"command":"help","intent":"curved panel cuts"}))
        .unwrap();
    assert_eq!(
        result["techniques"][0]["read"]["topic"],
        "curved-panel-cuts"
    );
    doc.execute(json!({"command":"help","topic":"curved-panel-cuts"}))
        .unwrap();
}

#[test]
fn boundary_cut_transfers_the_free_edge_to_the_panel() {
    let mut doc = sheet();
    let mut request = panel();
    request["panel"]["to_boundary"] = json!(true);
    for y in [1.5, 2.2] {
        doc.execute(json!({"command":"form_guide_set","name":"loop","closed":false,"points":[[-1,2.2,0],[-1,-1,0],[1,-1,0],[1,y,0]]})).unwrap();
        if y < 2. {
            let before = doc.execute(json!({"command":"save"})).unwrap();
            assert!(doc.execute(request.clone()).is_err());
            assert_eq!(doc.execute(json!({"command":"save"})).unwrap(), before);
            continue;
        }
        let result = doc.execute(request.clone()).unwrap();
        assert_eq!(result["operation"]["panel"]["closed"], false);
        for object in [1, 2] {
            let loops = doc
                .execute(json!({"command":"query_boundaries","object":object}))
                .unwrap();
            assert_eq!(loops["total"], 1);
            assert_eq!(loops["items"][0]["closed"], true);
        }
    }
}
