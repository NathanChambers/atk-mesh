use atk_mesh::Document;
use serde_json::{Value, json};

#[test]
fn diagonal_bind_arm_compiles_without_external_axis_conversion() {
    let mut doc = Document::default();
    doc.execute(json!({"command":"rig_set","rig":{"bones":[
        {"name":"UpperArm.L","position":[0,0,0]},
        {"name":"Forearm.L","parent":"UpperArm.L","position":[1,-1,0]},
        {"name":"Hand.L","parent":"Forearm.L","position":[2,-2,0]}
    ]}}))
    .unwrap();
    let motion =
        json!({"poses":[{"phase":0,"arms":{"L":[0,90,0]}},{"phase":0.5,"arms":{"L":[24,8,12]}}]});
    doc.execute(set(motion.clone())).unwrap();
    let hand = doc
        .execute(json!({"command":"animation_sample","clip":"Cycle","bones":["Hand.L"],"time":0}))
        .unwrap();
    let p = &hand["items"][0]["position"];
    assert!(p[0].as_f64().unwrap().abs() < 1e-6);
    assert!((p[2].as_f64().unwrap() - 2f64.sqrt()).abs() < 1e-6);
    let result = doc
        .execute(
            json!({"command":"query_animation","clip":"Cycle","bone":"UpperArm.L","offset":30}),
        )
        .unwrap();
    for (actual, expected) in result["items"][0]["rotation"]
        .as_array()
        .unwrap()
        .iter()
        .zip([17.4753, 16.7147, -30.4131])
    {
        assert!((actual.as_f64().unwrap() - expected).abs() < 0.0001);
    }
    assert_eq!(source(&mut doc), motion);
    assert!(
        doc.execute(set(
            json!({"poses":[{"arms":{"L":[0,0,0]},"rotations":{"UpperArm.L":[1,0,0]}}]})
        ))
        .is_err()
    );
}

fn walker() -> Document {
    let mut doc = Document::default();
    doc.execute(json!({"command":"rig_set","rig":{"bones":[
        {"name":"Pelvis","position":[0,10,0]},
        {"name":"Thigh.L","parent":"Pelvis","position":[1,9,0]},
        {"name":"Shin.L","parent":"Thigh.L","position":[1,5,0.3]},
        {"name":"Foot.L","parent":"Shin.L","position":[1,1,0]},
        {"name":"Thigh.R","parent":"Pelvis","position":[-1,9,0]},
        {"name":"Shin.R","parent":"Thigh.R","position":[-1,5,0.3]},
        {"name":"Foot.R","parent":"Shin.R","position":[-1,1,0]}
    ],"weights":{"1":[{"bone":"Pelvis","weight":1}]}}}))
        .unwrap();
    doc
}
fn set(motion: Value) -> Value {
    json!({"command":"animation_set","name":"Cycle","clip":{"duration":1,"looping":true,"motion":motion}})
}
fn source(doc: &mut Document) -> Value {
    doc.execute(json!({"command":"query_animation","kind":"source","clip":"Cycle"}))
        .unwrap()["motion"]
        .clone()
}
#[test]
fn poses_retime_persist_and_detach() {
    let mut doc = walker();
    let spec = json!({"poses":[{"phase":0,"translations":{"Pelvis":[0,0,0]}},{"phase":0.25,"translations":{"Pelvis":[1,0,0]}},{"phase":0.5,"translations":{"Pelvis":[2,0,0]}}]});
    doc.execute(set(spec.clone())).unwrap();
    let project = doc.execute(json!({"command":"save"})).unwrap();
    let mut reloaded = Document::default();
    reloaded
        .execute(json!({"command":"load","project":project}))
        .unwrap();
    assert_eq!(source(&mut reloaded), spec);
    let track = json!({"command":"query_animation","clip":"Cycle","bone":"Pelvis","limit":100});
    let keys = doc.execute(track.clone()).unwrap();
    assert!(keys["items"][16]["translation"][0].as_f64().unwrap() > 1.05);
    doc.execute(json!({"command":"animation_update","name":"Cycle","duration":2,"motion_patch":{"lag":{"Pelvis":0.25}}})).unwrap();
    let updated = doc.execute(track).unwrap();
    assert_eq!(updated["total"], 121);
    assert_eq!(updated["items"][30]["translation"][0], 0.0);
    let raw =
        json!({"command":"animation_track_set","name":"Cycle","bone":"Pelvis","keys":[{"time":0}]});
    assert!(doc.execute(raw.clone()).is_err());
    doc.execute(json!({"command":"animation_update","name":"Cycle","detach":true}))
        .unwrap();
    doc.execute(raw).unwrap();
    assert!(source(&mut doc).is_null());
}

#[test]
fn support_retains_pelvis_swing_and_timing() {
    let mut doc = walker();
    doc.execute(set(json!({"gait":{"stride":8,"stance":0.55,"sink":1.1,"lift":1.5}}))).unwrap();
    for (name, contacts) in [("FK",false),("Support",true)] {
        doc.execute(json!({"command":"animation_set","name":name,"transfer":{"clip":"Cycle","samples":60,"contacts":contacts}})).unwrap();
    }
    let read = |d: &mut Document, name: &str| {
        d.execute(json!({"command":"query_animation","kind":"source","clip":name})).unwrap()["motion"].clone()
    };
    let direct = read(&mut doc,"FK");
    let corrected = read(&mut doc,"Support");
    assert!(corrected.get("gait").is_none());
    let mut edits = 0;
    for i in 0..60 {
        let a = &direct["poses"][i];
        let b = &corrected["poses"][i];
        assert_eq!(a["phase"],b["phase"]);
        assert_eq!(a["translations"],b["translations"]);
        assert_eq!(a["rotations"]["Pelvis"],b["rotations"]["Pelvis"]);
        if a["rotations"]["Shin.L"] != b["rotations"]["Shin.L"] {
            edits += 1;
        }
    }
    assert!(edits > 0 && edits < 60);
    assert_eq!(direct["poses"][45]["rotations"]["Shin.L"],corrected["poses"][45]["rotations"]["Shin.L"]);
}

#[test]
fn contact_transfer_owns_legs_and_retains_requested_speed() {
    let mut doc = walker();
    doc.execute(set(json!({"gait":{"stride":8,"stance":0.55,"sink":1.1,"lift":1.5}}))).unwrap();
    let mut request = json!({"command":"animation_set","name":"Grounded","transfer":{"clip":"Cycle","contacts":{"speed":7,"stance":0.52}}});
    let result = doc.execute(request.clone()).unwrap();
    assert_eq!(result["operation"]["constraints"].as_array().unwrap().len(), 2);
    let report = doc.execute(json!({"command":"query_animation","kind":"motion","clip":"Grounded","samples":80})).unwrap();
    assert_eq!(report["contacts"][0]["speed"], 7.);
    assert!(report["contacts"][1]["stance_drift"].as_f64().unwrap() < 0.001);
    request["transfer"]["phase"] = json!(0.2);
    assert!(doc.execute(request).is_err());
}

#[test]
fn frame_bounds_include_second_clip_and_keep_explicit_camera() {
    let mut doc = walker();
    doc.execute(set(json!({"poses":[{"phase":0,"translations":{"Pelvis":[0,0,0]}}]}))).unwrap();
    let mut shifted = set(json!({"poses":[{"phase":0,"translations":{"Pelvis":[0,0,0]}},{"phase":0.5,"translations":{"Pelvis":[0,150,0]}}]}));
    shifted["name"] = json!("Far");
    doc.execute(shifted).unwrap();
    let mut request = json!({"command":"capture","clip":"Cycle","pitch":0,"sheet":{"frames":4,"compare":"Far"}});
    let result = doc.execute(request.clone()).unwrap();
    assert!(result["camera"]["center"][1].as_f64().unwrap() > 70.);
    assert!(result["camera"]["zoom"].as_f64().unwrap() < 10.);
    request["zoom"] = json!(22);
    assert_eq!(doc.execute(request).unwrap()["camera"]["zoom"], 22.);
}

#[test]
fn gait_contact_review_sheet_and_loop() {
    let mut doc = walker();
    let result = doc
        .execute(set(json!({"gait":{"stride":8,"stance":0.55,"sink":1.1}})))
        .unwrap();
    assert_eq!(result["operation"]["constraints"][0]["clamped_samples"], 0);
    let review=doc.execute(json!({"command":"query_animation","clip":"Cycle","kind":"motion","bones":["Foot.L"],"samples":60,"paths":true})).unwrap();
    assert_eq!(
        review["bones"]["Foot.L"]["path"].as_array().unwrap().len(),
        61
    );
    assert!(review["contacts"][0]["stance_drift"].as_f64().unwrap() < 1e-6);
    assert!(review["endpoint_vertex_error"].as_f64().unwrap() < 1e-6);
    let sheet=doc.execute(json!({"command":"capture","clip":"Cycle","width":128,"height":160,"sheet":{"frames":4,"columns":2,"trails":["Foot.L"]}})).unwrap();
    assert_eq!(sheet["width"], 256);
    assert_eq!(sheet["height"], 320);
    assert!(sheet["png_base64"].as_str().unwrap().starts_with("iVBOR"));
    let saved = source(&mut doc);
    assert!(doc.execute(json!({"command":"animation_update","name":"Cycle","motion_patch":{"gait":{"stance":1.2}}})).is_err());
    assert_eq!(source(&mut doc), saved);
}

#[test]
fn moving_targets_hold_and_report_limits() {
    let mut doc = walker();
    let mut ik = json!({"chain":["Thigh.L","Shin.L","Foot.L"],"pole":[1,4,10],"targets":[
        {"phase":0,"position":[1,2,0],"plant":true},{"phase":0.25,"position":[1,2,0]},{"phase":0.5,"position":[1,3,2]}]});
    doc.execute(set(json!({"ik":[ik.clone()]}))).unwrap();
    let review = doc
        .execute(json!({"command":"query_animation","clip":"Cycle","kind":"motion","samples":60}))
        .unwrap();
    assert!(review["contacts"][0]["max_target_error"].as_f64().unwrap() < 1e-6);
    ik["targets"][1]["position"] = json!([1, 1, 0]);
    assert!(doc.execute(set(json!({"ik":[ik.clone()]}))).is_err());
    ik["targets"][0]["plant"] = json!(false);
    ik["targets"][2]["position"] = json!([1, 40, 0]);
    let result = doc.execute(set(json!({"ik":[ik]}))).unwrap();
    assert!(
        result["operation"]["constraints"][0]["clamped_samples"]
            .as_u64()
            .unwrap()
            > 0
    );
}

#[test]
fn discovery_leads_to_motion_source() {
    let mut doc = walker();
    let help = doc
        .execute(json!({"command":"help","intent":"walk run animation gait"}))
        .unwrap();
    assert_eq!(help["techniques"][0]["read"]["topic"], "motion-authoring");
    assert!(
        doc.execute(json!({"command":"help","topic":"motion-authoring"}))
            .unwrap()["text"]
            .as_str()
            .unwrap()
            .contains("clip")
    );
}

#[test]
fn explicit_slopes_and_reach_controls_are_live() {
    let mut doc = walker();
    let poses = json!([{"phase":0,"translations":{"Pelvis":[0,0,0]},"translation_rates":{"Pelvis":[4,0,0]}},{"phase":0.5,"translations":{"Pelvis":[0,0,0]}}]);
    doc.execute(set(json!({"poses":poses}))).unwrap();
    let sample = doc
        .execute(
            json!({"command":"animation_sample","clip":"Cycle","time":0.25,"bones":["Pelvis"]}),
        )
        .unwrap();
    assert!((sample["items"][0]["position"][0].as_f64().unwrap() - 0.25).abs() < 1e-6);
    doc.execute(set(json!({"gait":{"stride":8,"stance":0.55,"sink":1.1}})))
        .unwrap();
    let change=doc.execute(json!({"command":"animation_update","name":"Cycle","motion_patch":{"gait":{"stride":10}}})).unwrap();
    assert_eq!(
        change["operation"]["constraints"].as_array().unwrap().len(),
        2
    );
    assert_eq!(source(&mut doc)["gait"]["stance"], 0.55);
    let before = doc.execute(json!({"command":"save"})).unwrap();
    let mut copy = Document::default();
    copy.execute(json!({"command":"load","project":before}))
        .unwrap();
    assert_eq!(source(&mut copy), source(&mut doc));
    let report = copy
        .execute(json!({"command":"query_animation","clip":"Cycle","kind":"motion"}))
        .unwrap();
    assert_eq!(report["contacts"][0]["speed"], 10.0);
    assert!(report["contacts"][0]["stance_pelvis_x_min"].is_number());
}

#[test]
fn source_errors_are_atomic_and_sheet_reads_do_not_edit() {
    let mut doc = walker();
    doc.execute(set(
        json!({"poses":[{"phase":0,"rotations":{"Pelvis":[0,22,0]}}]}),
    ))
    .unwrap();
    let before = doc.execute(json!({"command":"save"})).unwrap();
    let invalid = set(
        json!({"ik":[{"chain":["Thigh.L","Shin.L","missing"],"pole":[0,1,10],"targets":[{"phase":0,"position":[1,2,0]}]}]}),
    );
    assert!(doc.execute(invalid).is_err());
    assert!(
        doc.execute(json!({"command":"capture","clip":"Cycle","sheet":{"frames":25}}))
            .is_err()
    );
    doc.execute(json!({"command":"capture","clip":"Cycle","width":128,"height":128,"sheet":{"frames":2,"onion":true}})).unwrap();
    assert_eq!(doc.execute(json!({"command":"save"})).unwrap(), before);
}
