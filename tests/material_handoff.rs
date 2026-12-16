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
    let export = document.execute(json!({"command":"export","format":"glb"})).unwrap();
    let bytes = base64::decode(export["glb_base64"].as_str().unwrap()).unwrap();
    let n = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
    let glb: Value = serde_json::from_slice(&bytes[20..20 + n]).unwrap();
    let material = &glb["materials"][0];
    assert_eq!(material["alphaMode"], "BLEND");
    assert_eq!(material["pbrMetallicRoughness"]["baseColorFactor"][3], 0.22);
}
