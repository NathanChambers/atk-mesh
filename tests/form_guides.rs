use atk_mesh::Document;
use serde_json::json;

#[test]
fn many_guides_and_long_weighted_paths_round_trip() {
    let mut doc = Document::empty();
    for i in 0..80 {
        let request = json!({"command":"form_guide_set","name":format!("path{i}"),"points":[[0,i,0],[1,i,0]]});
        doc.execute(request).unwrap();
    }
    let points: Vec<_> = (0..1025).map(|i| [i, 0, 0]).collect();
    let widths = vec![1.0; points.len()];
    let set = json!({"command":"form_guide_set","name":"long","points":points,"thickness":{"direction":[0,1,0],"widths":widths}});
    doc.execute(set).unwrap();
    let saved = doc.execute(json!({"command":"save"})).unwrap();
    let mut reopened = Document::empty();
    reopened.execute(json!({"command":"load","project":saved})).unwrap();
    let verified = reopened.execute(json!({"command":"save"})).unwrap();
    let guides = &verified["mesh"]["form_guides"];
    assert_eq!(guides.as_object().unwrap().len(), 81);
    assert_eq!(guides["long"]["points"].as_array().unwrap().len(), points.len());
    assert_eq!(guides["long"]["thickness"]["widths"], json!(widths));
    let invalid = json!({"command":"form_guide_set","name":"long","points":[[0,0,0],[1,0,0]]});
    assert!(reopened.execute(invalid).is_err());
}

#[test]
fn thickness_preserves_outline_and_interpolates_across_sections() {
    let mut doc = Document::empty();
    doc.execute(json!({"command":"cube"})).unwrap();
    let before = doc.execute(json!({"command":"save"})).unwrap();
    let points = json!([[-1,0,0],[0,-1,0],[1,0,0]]);
    let query = json!({"command":"query_form_guides","samples":true});
    doc.execute(json!({"command":"form_guide_set","name":"lobe","points":points,"interpolation":"spline","thickness":{"direction":[0,0,2],"widths":[0,2,0]}})).unwrap();
    let first = doc.execute(query.clone()).unwrap()["guides"][0].clone();
    assert_eq!(first["envelope"][0][4][2], -0.5);
    assert_eq!(first["envelope"][1][8][2], 1.0);
    assert_eq!(first["envelope"][1][16][2], 0.0);
    let capture = json!({"command":"capture","width":128,"height":128,"zoom":24,"yaw":90,"pitch":0,"form_guides":["lobe"]});
    let narrow = doc.execute(capture.clone()).unwrap();
    let mut underside = capture.clone();
    underside["pitch"] = json!(-80);
    let lower_view = doc.execute(underside.clone()).unwrap();
    doc.execute(json!({"command":"form_guide_set","name":"lobe","thickness":{"direction":[0,0,1],"widths":[4]}})).unwrap();
    let wide = doc.execute(query.clone()).unwrap()["guides"][0].clone();
    assert_eq!(wide["samples"], first["samples"]);
    assert_eq!(wide["envelope"][1][8][2], 2.0);
    assert_ne!(doc.execute(capture).unwrap()["png_base64"], narrow["png_base64"]);
    assert_ne!(doc.execute(underside).unwrap()["png_base64"], lower_view["png_base64"]);
    doc.execute(json!({"command":"undo"})).unwrap();
    assert_eq!(doc.execute(query.clone()).unwrap()["guides"][0], first);

    let saved = doc.execute(json!({"command":"save"})).unwrap();
    for key in ["faces", "vertices"] {
        assert_eq!(saved["mesh"][key], before["mesh"][key]);
    }
    let mut reopened = Document::empty();
    reopened.execute(json!({"command":"load","project":saved})).unwrap();
    assert_eq!(reopened.execute(query.clone()).unwrap()["guides"][0], first);
    for widths in [json!([]), json!([-1]), json!([1,2])] {
        assert!(reopened.execute(json!({"command":"form_guide_set","name":"lobe","thickness":{"direction":[1,0,0],"widths":widths}})).is_err());
    }
    reopened.execute(json!({"command":"form_guide_set","name":"lobe","thickness":null})).unwrap();
    assert!(reopened.execute(query).unwrap()["guides"][0].get("thickness").is_none());
}

#[test]
fn padded_edge_closes_and_remains_queryable_after_adding_more_guides() {
    let mut doc = Document::empty();
    for i in 0..64 {
        doc.execute(json!({"command":"form_guide_set","name":format!("edge{i}"),"closed":true,"interpolation":"spline","points":[[0,0,0],[1,0,0],[1,0,1]],"thickness":{"direction":[0,1,0],"widths":[0,1,2]}})).unwrap();
    }
    let query = json!({"command":"query_form_guides","names":["edge0"],"samples":true});
    let edge = doc.execute(query.clone()).unwrap();
    assert_eq!(edge["guides"][0]["envelope"][1][20][1], 0.5);
    doc.execute(json!({"command":"form_guide_set","name":"extra","points":[[0,0,0],[1,0,0]]})).unwrap();
    assert_eq!(doc.execute(query).unwrap()["guides"], edge["guides"]);
}

#[test]
fn spline_mode_preserves_controls_and_samples_open_and_closed_paths() {
    let mut document = Document::empty();
    let points = json!([[0.0, 0.0, 0.0], [1.0, 1.0, 0.0], [2.0, 0.0, 0.0]]);
    document.execute(json!({"command":"form_guide_set","name":"curve","points":points})).unwrap();
    let query = json!({"command":"query_form_guides","samples":true});
    let polyline = document.execute(query.clone()).unwrap();
    assert_eq!(polyline["guides"][0]["samples"], points);

    document.execute(json!({"command":"form_guide_set","name":"curve","interpolation":"spline"})).unwrap();
    let spline = document.execute(query.clone()).unwrap();
    assert_eq!(spline["guides"][0]["points"], points);
    let samples = spline["guides"][0]["samples"].as_array().unwrap();
    assert_eq!(samples.len(), 17);
    assert_eq!(samples[8], json!([1.0, 1.0, 0.0]));
    assert_eq!(samples[16], json!([2.0, 0.0, 0.0]));
    assert!(samples[4][1].as_f64().unwrap() > 0.5);

    document.execute(json!({"command":"form_guide_set","name":"curve","closed":true})).unwrap();
    let saved = document.execute(json!({"command":"save"})).unwrap();
    let mut reopened = Document::empty();
    reopened.execute(json!({"command":"load","project":saved})).unwrap();
    let closed = reopened.execute(query).unwrap();
    let samples = closed["guides"][0]["samples"].as_array().unwrap();
    assert_eq!(samples.len(), 24);
    assert_ne!(samples.first(), samples.last());
    assert_eq!(closed["guides"][0]["interpolation"], "spline");
}

#[test]
fn guides_round_trip_project_depth_and_overlay_without_touching_geometry() {
    let mut document = Document::empty();
    document.execute(json!({"command":"cube"})).unwrap();
    let camera = json!({"width":128,"height":128,"zoom":32,"yaw":0,"pitch":0});
    document
        .execute(json!({
            "command":"form_guide_set","name":"off surface",
            "trace":{"camera":camera,"samples":[[58,63,-1.4],[65,68,-1.6],[71,64,-1.8]]}
        }))
        .unwrap();
    let before = document.execute(json!({"command":"save"})).unwrap();

    let mut capture = camera;
    capture["command"] = json!("capture");
    capture["clean"] = json!(true);
    let plain = document.execute(capture.clone()).unwrap();
    capture["form_guides"] = json!(["off surface"]);
    let overlay = document.execute(capture).unwrap();
    assert_ne!(plain["png_base64"], overlay["png_base64"]);
    let projected = overlay["form_guides"][0]["projected"].as_array().unwrap();
    for (actual, expected) in projected
        .iter()
        .zip([[58.0, 63.0], [65.0, 68.0], [71.0, 64.0]])
    {
        for axis in 0..2 {
            assert!((actual[axis].as_f64().unwrap() - expected[axis]).abs() < 1e-9);
        }
    }

    let mut reopened = Document::empty();
    reopened
        .execute(json!({"command":"load","project":before}))
        .unwrap();
    let query = json!({"command":"query_form_guides"});
    let guides = reopened.execute(query.clone()).unwrap();
    assert_eq!(guides["guides"][0]["name"], "off surface");
    assert_eq!(
        reopened.execute(json!({"command":"save"})).unwrap()["mesh"]["vertices"],
        before["mesh"]["vertices"]
    );
    reopened
        .execute(json!({"command":"form_guide_remove","name":"off surface"}))
        .unwrap();
    assert_eq!(
        reopened.execute(query.clone()).unwrap()["guides"],
        json!([])
    );
    reopened.execute(json!({"command":"undo"})).unwrap();
    assert_eq!(reopened.execute(query).unwrap()["guides"], guides["guides"]);
}

#[test]
fn marked_guides_survive_reload_and_reject_invalid_axis_edits() {
    for marking in ["edge_flow", "blended_transition", "attachment_footprint", "crisp_transition"] {
        let mut document = Document::empty();
        let points = json!([[0,0,0],[1,0,0],[1,1,0],[0,1,0]]);
        for command in [
            json!({"command":"form_guide_set","name":"rim","marking":marking,"closed":true,"points":points}),
            json!({"command":"form_guide_set","name":"axis","marking":"attachment_axis","closed":false,"points":[[0,0,0],[0,0,1]]}),
            json!({"command":"surface_add","name":"panel","points":points,"polygons":[[0,1,2,3]]}),
        ] {
            document.execute(command).unwrap();
        }
        let query = json!({"command":"query_form_guides"});
        let expected = document.execute(query.clone()).unwrap()["guides"].clone();
        let project = document.execute(json!({"command":"save"})).unwrap();
        let mut reopened = Document::empty();
        reopened.execute(json!({"command":"load","project":project})).unwrap();
        assert_eq!(reopened.execute(query.clone()).unwrap()["guides"], expected);
        assert!(reopened.execute(json!({"command":"form_guide_set","name":"axis","marking":"attachment_axis","closed":true})).is_err());
        assert_eq!(reopened.execute(query).unwrap()["guides"], expected);
    }
}

#[test]
fn retired_correspondence_loads_as_a_plain_guide() {
    let mut document = Document::empty();
    let mut command = json!({"command":"form_guide_set","name":"old","points":[[0.0,0.0,0.0],[1.0,1.0,1.0]]});
    document.execute(command.clone()).unwrap();
    let mut saved = document.execute(json!({"command":"save"})).unwrap();
    saved["mesh"]["form_guides"]["old"]["marking"] = json!("correspondence");
    document.execute(json!({"command":"load","project":saved})).unwrap();
    let query = document.execute(json!({"command":"query_form_guides"})).unwrap();
    assert_eq!(query["guides"][0]["points"], command["points"]);
    assert!(query["guides"][0].get("marking").is_none());
    command["marking"] = json!("correspondence");
    assert!(document.execute(command).is_err());
}

#[test]
fn joint_bend_rotates_downstream_frames_and_preserves_lengths() {
    let mut doc = Document::empty();
    doc.execute(json!({"command":"form_guide_set","name":"digit","marking":"joint",
        "points":[[0,0,0],[1,0,0],[2,0,0],[3,0,0]],
        "joints":[{"axis":[0,0,1]},{"axis":[0,0,1],"pad":[1,0,0]},{"axis":[1,0,0]}]})).unwrap();
    doc.execute(json!({"command":"form_guide_set","name":"digit","bend":{"joint":1,"degrees":90}})).unwrap();
    let saved = doc.execute(json!({"command":"save"})).unwrap();
    let mut reopened = Document::empty();
    reopened.execute(json!({"command":"load","project":saved})).unwrap();
    let query = json!({"command":"query_form_guides"});
    let result = reopened.execute(query.clone()).unwrap();
    let g = &result["guides"][0];
    assert_eq!(g["points"][1], json!([1.0,0.0,0.0]));
    assert_eq!(g["points"][3][1], 2.0);
    assert_eq!(g["segment_lengths"], json!([1.0,1.0,1.0]));
    assert_eq!(g["joints"][1]["pad"][1], 1.0);
    assert_eq!(g["joints"][2]["axis"][1], 1.0);
    for bad in [json!({"bend":{"joint":3,"degrees":10}}), json!({"closed":true}), json!({"joints":[{"axis":[0,0,0]}]})] {
        let mut edit = bad;
        edit["command"] = json!("form_guide_set");
        edit["name"] = json!("digit");
        assert!(reopened.execute(edit).is_err());
    }
    assert_eq!(reopened.execute(query).unwrap()["guides"], result["guides"]);
}
