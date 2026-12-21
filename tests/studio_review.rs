use atk_mesh::Document;
use serde_json::json;

#[test]
fn studio_is_replayable_and_opt_in() {
    let mut doc = Document::default();
    let camera = json!({"width":256,"height":180,"yaw":-43,"pitch":16,"zoom":165});
    let mut capture = camera.clone();
    capture["command"] = json!("capture");
    capture["mode"] = json!("material");
    capture["clean"] = json!(true);
    let before = doc.execute(capture.clone()).unwrap();
    let revision = doc.revision();
    let legacy = capture.clone();
    capture["review"] = json!("studio");
    capture["light_direction"] = json!(119);
    capture["environment_intensity"] = json!(0.65);
    let studio = doc.execute(capture.clone()).unwrap();
    assert_eq!(studio["review"]["preset"], "studio");
    assert_ne!(before["png_base64"], studio["png_base64"]);
    let views = doc
        .execute(json!({"command":"capture_views","views":[{
            "name":"review","review":"studio","view":camera,
            "lighting":{"light_direction":119,"environment_intensity":0.65}
        }]}))
        .unwrap();
    assert_eq!(studio["png_base64"], views["views"]["view_1"]["png_base64"]);
    capture["mode"] = json!("orientation");
    assert!(doc.execute(capture.clone()).is_err());
    capture["mode"] = json!("material");
    capture["review"] = json!("missing");
    assert!(doc.execute(capture).is_err());
    assert_eq!(
        before["png_base64"],
        doc.execute(legacy).unwrap()["png_base64"]
    );
    assert_eq!(revision, doc.revision());
}

#[test]
fn studio_responds_to_linear_roughness_and_normal_maps() {
    fn sample(roughness: u8, normal: [u8; 4]) -> String {
        let mut doc = Document::default();
        let encode = atk_mesh::base64::encode;
        doc.execute(
            json!({"command":"texture_define","name":"swatch","width":1,"height":1,
            "rgba_base64":encode(&[128,128,128,255]),"maps":{
                "normal":encode(&normal),"roughness":encode(&[roughness,roughness,roughness,255]),
                "metallic":encode(&[128,128,128,255])
            }}),
        )
        .unwrap();
        doc.execute(json!({"command":"uv_project","object":1,"mode":"box"}))
            .unwrap();
        doc.execute(json!({"command":"texture_assign","object":1,"texture":"swatch"}))
            .unwrap();
        doc.execute(
            json!({"command":"capture","mode":"material","clean":true,"review":"studio",
            "width":220,"height":180,"zoom":165,"yaw":-38,"pitch":25}),
        )
        .unwrap()["png_base64"]
            .as_str()
            .unwrap()
            .to_owned()
    }
    let flat = [128, 128, 255, 255];
    let satin = sample(128, flat);
    assert_ne!(satin, sample(32, flat));
    assert_ne!(satin, sample(224, flat));
    assert_ne!(satin, sample(128, [180, 128, 244, 255]));
}
