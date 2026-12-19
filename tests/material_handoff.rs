use atk_mesh::{Document, base64};
use serde_json::{Value, json};

fn paint(mask: bool) -> Document {
    let mut d = Document::default();
    let recipe: Vec<Value> =
        serde_json::from_str(include_str!("fixtures/industrial-paint.json")).unwrap();
    for mut cmd in recipe {
        if mask && cmd["name"] == "safety-amber" {
            cmd["alpha_cutoff"] = json!(0.5);
        }
        d.execute(cmd).unwrap();
    }
    d.execute(json!({"command":"uv_set","faces":[2],"values":[{"vertex":5,"uv":[0,0]},{"vertex":6,"uv":[1,0]},{"vertex":7,"uv":[1,1]},{"vertex":8,"uv":[0,1]}]})).unwrap();
    d.execute(json!({"command":"texture_assign","texture":"safety-amber","faces":[1,2]}))
        .unwrap();
    d
}

#[test]
fn prediction_matches_export_with_and_without_mask() {
    for mask in [false, true] {
        let mut d = paint(mask);
        let before = d.revision();
        let r = d
            .execute(json!({"command":"material_handoff","faces":[1,2]}))
            .unwrap();
        assert_eq!(before, d.revision());
        assert_eq!(r["glb"]["dropped_for_uv"], 1);
        assert_eq!(r["face_average_rgb"]["ignored_texture_faces"], 2);
        let row = &r["items"][0];
        assert_eq!(row["incomplete_uv_examples"], json!([1]));
        assert_eq!(row["glb_textured_faces"], 1);
        let export = d
            .execute(json!({"command":"export","format":"glb"}))
            .unwrap();
        let bytes = base64::decode(export["glb_base64"].as_str().unwrap()).unwrap();
        let n = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
        let glb: Value = serde_json::from_slice(&bytes[20..20 + n]).unwrap();
        let actual = &glb["materials"][0];
        assert_eq!(actual["name"], row["texture"]);
        assert_eq!(actual["alphaCutoff"], row["glb"]["alpha_cutoff"]);
        assert_eq!(
            actual["pbrMetallicRoughness"]["metallicRoughnessTexture"].is_object(),
            !mask
        );
        if mask {
            assert_eq!(
                row["glb"]["export_separately"],
                json!(["metallic", "roughness"])
            );
        } else {
            assert_eq!(
                row["glb"]["channels_if_bound"],
                json!(["base_color", "metallic", "roughness"])
            );
        }
    }
}

#[test]
fn scoped_face_rgb_loss_and_pagination() {
    let mut d = paint(false);
    d.execute(json!({"command":"vertex_color_set","vertices":[5],"color":[0.9,0.6,0.1]}))
        .unwrap();
    let r = d
        .execute(json!({"command":"material_handoff","faces":[2]}))
        .unwrap();
    assert_eq!(r["face_average_rgb"]["fallback_corners"], 3);
    assert_eq!(r["items"][0]["mixed_vertex_faces"], 1);
    let r = d
        .execute(json!({"command":"material_handoff","limit":1,"offset":1}))
        .unwrap();
    assert_eq!(r["total"], 2);
    assert_eq!(r["items"][0]["texture"], "safety-amber");
    assert!(
        d.execute(json!({"command":"material_handoff","object":9000}))
            .is_err()
    );
}

#[test]
fn uniform_opacity_survives_export_and_rejects_masks() {
    let mut masked = paint(true);
    let edit = json!({"command":"texture_settings","texture":"safety-amber","opacity":0.22});
    assert!(masked.execute(edit.clone()).is_err());
    let mut document = paint(false);
    document.execute(edit).unwrap();
    let export = document
        .execute(json!({"command":"export","format":"glb"}))
        .unwrap();
    let bytes = base64::decode(export["glb_base64"].as_str().unwrap()).unwrap();
    let n = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
    let glb: Value = serde_json::from_slice(&bytes[20..20 + n]).unwrap();
    let material = &glb["materials"][0];
    assert_eq!(material["alphaMode"], "BLEND");
    assert_eq!(material["pbrMetallicRoughness"]["baseColorFactor"][3], 0.22);
}

#[test]
fn unpacked_orm_survives_assignment_capture_and_glb_export() {
    let mut document = paint(false);
    document.execute(json!({"command":"texture_define","name":"safety-amber","width":1,"height":1,"rgba_base64":"1YAh/w==","maps":{"occlusion":base64::encode(&[76,76,76,255]),"roughness":base64::encode(&[121,121,121,255]),"metallic":base64::encode(&[243,243,243,255])}})).unwrap();
    let saved = document.execute(json!({"command":"save"})).unwrap();
    let maps = &saved["mesh"]["textures"]["safety-amber"]["maps"];
    for (channel, value) in [("occlusion", 76), ("roughness", 121), ("metallic", 243)] {
        assert_eq!(maps[channel], base64::encode(&[value, value, value, 255]));
    }

    let mut shot = json!({"command":"capture","mode":"material","width":64,"height":64,"yaw":0,"pitch":0,"zoom":20});
    let lit = document.execute(shot.clone()).unwrap();
    shot["environment_intensity"] = json!(0);
    let direct = document.execute(shot.clone()).unwrap();
    assert_ne!(lit["png_base64"], direct["png_base64"]);
    shot["environment_intensity"] = json!(-1);
    assert!(document.execute(shot).is_err());

    let export = document
        .execute(json!({"command":"export","format":"glb"}))
        .unwrap();
    let bytes = base64::decode(export["glb_base64"].as_str().unwrap()).unwrap();
    let n = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
    let glb: Value = serde_json::from_slice(&bytes[20..20 + n]).unwrap();
    let material = &glb["materials"][0];
    let binding = &material["occlusionTexture"];
    assert!(binding.is_object());
    assert_eq!(
        binding,
        &material["pbrMetallicRoughness"]["metallicRoughnessTexture"]
    );
    let source = glb["textures"][binding["index"].as_u64().unwrap() as usize]["source"]
        .as_u64()
        .unwrap();
    let view = glb["images"][source as usize]["bufferView"]
        .as_u64()
        .unwrap();
    let offset = glb["bufferViews"][view as usize]["byteOffset"]
        .as_u64()
        .unwrap_or(0) as usize;
    let mut png = png::Decoder::new(&bytes[28 + n + offset..])
        .read_info()
        .unwrap();
    let mut output = vec![0; png.output_buffer_size()];
    png.next_frame(&mut output).unwrap();
    assert_eq!(&output[..3], &[76, 121, 243]);
}

#[test]
fn studio_matches_front_facing_materials_swatches() {
    let mut document = paint(false);
    let color = base64::encode(&[152, 125, 78, 255]);
    document.execute(json!({"command":"texture_define","name":"cloth","width":1,"height":1,"rgba_base64":color})).unwrap();
    document
        .execute(json!({"command":"texture_assign","texture":"cloth","faces":[2]}))
        .unwrap();

    // Reference pixels from the Materials tile with its default key, room and exposure.
    for (roughness, metallic, ao, expected) in [
        (199, 0, 255, [160u8, 134, 87]),
        (199, 255, 255, [135, 103, 53]),
        (62, 255, 255, [138, 110, 59]),
        (199, 0, 32, [99, 77, 43]),
    ] {
        document.execute(json!({"command":"texture_define","name":"cloth","width":1,"height":1,"rgba_base64":color,"maps":{"occlusion":base64::encode(&[ao,ao,ao,255]),"roughness":base64::encode(&[roughness,roughness,roughness,255]),"metallic":base64::encode(&[metallic,metallic,metallic,255])}})).unwrap();
        let shot = document.execute(json!({"command":"capture","mode":"material","clean":true,"width":128,"height":128,"yaw":0,"pitch":0,"zoom":200})).unwrap();
        let bytes = base64::decode(shot["png_base64"].as_str().unwrap()).unwrap();
        let mut png = png::Decoder::new(bytes.as_slice()).read_info().unwrap();
        let mut output = vec![0; png.output_buffer_size()];
        png.next_frame(&mut output).unwrap();
        let center = (64 * 128 + 64) * 3;
        let actual = &output[center..center + 3];
        assert!(
            actual.iter().zip(expected).all(|(a, b)| a.abs_diff(b) <= 6),
            "{actual:?} vs {expected:?}"
        );
    }
}
