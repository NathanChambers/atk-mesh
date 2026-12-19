use atk_mesh::{Document, base64};
use serde_json::{Value, json};

fn actor() -> Document {
    let mut d = Document::default();
    d.execute(json!({"command":"rig_set","rig":{"bones":[
 {"name":"Pelvis","position":[0,6,0]},
 {"name":"Thigh.L","parent":"Pelvis","position":[1,6,0]},
 {"name":"Shin.L","parent":"Thigh.L","position":[1,3,1]},
 {"name":"Foot.L","parent":"Shin.L","position":[1,0,0]},
 {"name":"Helper","parent":"Thigh.L","position":[1,3,1]}]}}))
        .unwrap();
    d.execute(json!({"command":"skin_weights_set","auto":{"objects":[1],"bones":["Thigh.L","Shin.L"],"radius":2}})).unwrap();
    d.execute(json!({"command":"animation_set","name":"Base","clip":{"duration":1,"looping":true,"motion":{"poses":[{"phase":0,"rotations":{"Thigh.L":[0,0,0]}},{"phase":0.5,"rotations":{"Thigh.L":[30,0,0]}}]}}})).unwrap();
    d
}
fn foot(d: &mut Document, name: &str) -> Value {
    d.execute(json!({"command":"animation_sample","clip":name,"time":0,"bones":["Foot.L"]}))
        .unwrap()["items"][0]["position"]
        .clone()
}

#[test]
fn transfer_pin_and_unreachable_report() {
    let mut d = actor();
    d.execute(
        json!({"command":"animation_set","name":"Copy","transfer":{"clip":"Base","samples":8}}),
    )
    .unwrap();
    let analysis=d.execute(json!({"command":"query_animation","kind":"analysis","samples":8,"clip":"Copy","compare":"Base"})).unwrap();
    assert!(
        analysis["metrics"]["Foot.L"]["relative_rms"]
            .as_f64()
            .unwrap()
            < 1e-6
    );
    let p = foot(&mut d, "Copy");
    d.execute(json!({"command":"animation_update","name":"Copy","pose":{"label":"key0","shift":[0,-1,0],"pins":["Foot.L"]}})).unwrap();
    let after = foot(&mut d, "Copy");
    for i in 0..3 {
        assert!((p[i].as_f64().unwrap() - after[i].as_f64().unwrap()).abs() < 1e-7);
    }
    let r=d.execute(json!({"command":"animation_update","name":"Copy","pose":{"label":"key0","targets":{"Foot.L":[1,0,50]}}})).unwrap();
    assert_eq!(r["operation"]["targets"][0]["clamped_samples"], 1);
}

#[test]
fn layers_correctives_smooth_and_block() {
    let mut d = actor();
    d.execute(json!({"command":"skin_weights_set","smooth":{"objects":[1],"strength":0.5,"iterations":2}})).unwrap();
    d.execute(json!({"command":"animation_update","name":"Base","motion_patch":{
 "layers":[{"name":"load","weight":0.5,"poses":[{"phase":0,"rotations":{"Thigh.L":[60,0,0]}}]}],
 "correctives":{"Helper":{"driver":"Thigh.L","range":[0,30],"axis":[1,0,0],"translation":[1,0,0]}}
 }})).unwrap();
    let r = d
        .execute(json!({"command":"query_animation","clip":"Base","bone":"Helper"}))
        .unwrap();
    assert!((r["items"][0]["translation"][0].as_f64().unwrap() - 1.).abs() < 1e-6);
    let p = foot(&mut d, "Base");
    d.execute(json!({"command":"animation_update","name":"Base","block":[0,0.25,0.5,0.75]}))
        .unwrap();
    assert_eq!(foot(&mut d, "Base"), p);
    assert!(
        d.execute(json!({"command":"rig_set","roles":{"Shin.L":"unknown"}}))
            .is_err()
    );
}

#[test]
fn compare_webp_decodes_all_frames() {
    let mut d = actor();
    let result=d.execute(json!({"command":"capture","clip":"Base","width":96,"height":96,"sheet":{"animated":true,"frames":4,"support":true,"compare":"Base"}})).unwrap();
    let data = base64::decode(result["webp_base64"].as_str().unwrap()).unwrap();
    let mut decoder = image_webp::WebPDecoder::new(std::io::Cursor::new(data)).unwrap();
    assert_eq!(decoder.dimensions(), (192, 96));
    assert_eq!(decoder.num_frames(), 4);
    let mut pixels = vec![0; decoder.output_buffer_size().unwrap()];
    for _ in 0..4 {
        decoder.read_frame(&mut pixels).unwrap();
    }
}
