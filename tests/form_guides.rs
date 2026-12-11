use atk_mesh::Document;
use serde_json::json;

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
fn marked_example_batches_survive_reload_and_reject_invalid_axis_edits() {
    for source in [
        include_str!("../examples/model-markings/eye-socket.json"),
        include_str!("../examples/model-markings/mounting-collar.json"),
    ] {
        let mut document = Document::empty();
        let commands: Vec<serde_json::Value> = serde_json::from_str(source).unwrap();
        for command in commands {
            document.execute(command).unwrap();
        }
        let query = json!({"command":"query_form_guides"});
        let expected = document.execute(query.clone()).unwrap()["guides"].clone();
        let project = document.execute(json!({"command":"save"})).unwrap();
        let mut reopened = Document::empty();
        reopened.execute(json!({"command":"load","project":project})).unwrap();
        assert_eq!(reopened.execute(query.clone()).unwrap()["guides"], expected);
        let name = &expected[0]["name"];
        assert!(reopened.execute(json!({"command":"form_guide_set","name":name,"marking":"attachment_axis","closed":true})).is_err());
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
