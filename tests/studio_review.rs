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

#[test]
fn form_sheet_is_bounded_and_preserves_picking_views() {
    let mut doc = Document::default();
    let preview = json!({"command":"capture","width":192,"height":192});
    let first = doc.execute(preview.clone()).unwrap();
    let revision = doc.revision();
    let entry = json!({"name":"Body","view":{"yaw":35,"width":1200,"height":800},
        "visibility":{"solo_objects":[1]}});
    let mut request = json!({"command":"capture_views","form":true,"views":[entry]});
    let result = doc.execute(request.clone()).unwrap();
    assert_eq!(result["views"].as_object().unwrap().len(), 1);
    let sheet = &result["views"]["contact_sheet"];
    let png = atk_mesh::base64::decode(sheet["png_base64"].as_str().unwrap()).unwrap();
    let reader = png::Decoder::new(std::io::Cursor::new(png)).read_info().unwrap();
    assert_eq!(reader.info().size(), (576, 226));
    for (i, mode) in ["silhouette", "shaded", "reflection_stripes"].iter().enumerate() {
        assert_eq!(sheet["tiles"][i]["mode"], *mode);
        assert!(sheet["tiles"][i].get("artifact").is_none());
    }
    let last = doc.execute(preview).unwrap();
    assert_eq!(last["view_id"], first["view_id"].as_u64().unwrap() + 1);
    assert_eq!(revision, doc.revision());
    request["views"] = json!([entry, {"name":"Other","view":{}}]);
    assert!(doc.execute(request.clone()).is_err());
    request["views"] = json!([entry]);
    request["views"][0]["mode"] = json!("material");
    assert!(doc.execute(request).is_err());
}

#[test]
fn form_sheet_is_discoverable_in_critical_review() {
    let page = std::process::Command::new(env!("CARGO_BIN_EXE_atk-mesh-cli"))
        .args(["discover", "--topic", "critical-review"])
        .output()
        .unwrap();
    let reply: serde_json::Value = serde_json::from_slice(&page.stdout).unwrap();
    let text = reply["result"]["text"].as_str().unwrap();
    assert!(text.contains(r#""form":true"#));
    assert!(text.contains(r#""surface_quality":true"#));
    assert!(text.contains(r#""action":"region""#));
}

#[test]
fn surface_sheet_separates_a_ridge_from_a_plane_without_changing_state() {
    for ridge in [false, true] {
        let mut doc = Document::empty();
        let rows = [-1., 1.].map(|y| {
            (-40..=40).map(|i| {
                let x = i as f64 / 40.;
                [x, y, if ridge { -0.28 * x.abs() } else { 0. }]
            }).collect::<Vec<_>>()
        });
        doc.execute(json!({"command":"quad_strip","sections":rows,"name":"Strip"})).unwrap();
        doc.execute(json!({"command":"shade_smooth","object":1,"angle":180})).unwrap();
        let first = doc.execute(json!({"command":"capture"})).unwrap();
        let revision = doc.revision();
        let entry = json!({"name":"Test","view":{"yaw":0,"pitch":0},"visibility":{"solo_objects":[1]}});
        let mut request = json!({"command":"capture_views","surface_quality":true,"views":[entry]});
        let result = doc.execute(request.clone()).unwrap();
        let sheet = &result["views"]["contact_sheet"];
        assert_eq!(result["views"].as_object().unwrap().len(), 1);
        let png = atk_mesh::base64::decode(sheet["png_base64"].as_str().unwrap()).unwrap();
        let mut reader = png::Decoder::new(std::io::Cursor::new(png)).read_info().unwrap();
        assert_eq!(reader.info().size(), (768, 290));
        let mut pixels = vec![0; reader.output_buffer_size()];
        reader.next_frame(&mut pixels).unwrap();
        let index = 3 * (162 * 768 + 96);
        assert_eq!(pixels[index].abs_diff(pixels[index + 3 * 256]) > 10, ridge);
        let spots = result["surface_quality"]["candidates"].as_array().unwrap();
        assert_eq!(!spots.is_empty(), ridge);
        assert!(spots.len() <= 3);
        for spot in spots {
            assert!(spot["pixel"][0].as_u64().unwrap().abs_diff(128) <= 6);
        }
        assert_eq!(doc.revision(), revision);
        let last = doc.execute(json!({"command":"capture"})).unwrap();
        assert_eq!(last["view_id"], first["view_id"].as_u64().unwrap() + 1);
        for invalid in [json!("yes"), json!(1), json!(null)] {
            request["surface_quality"] = invalid;
            assert!(doc.execute(request.clone()).is_err());
        }
        request["surface_quality"] = json!(true);
        request["form"] = json!(true);
        assert!(doc.execute(request.clone()).is_err());
        request["form"] = json!(false);
        request["views"] = json!([entry,entry]);
        assert!(doc.execute(request).is_err());
    }
}
