mod common;

use atk_mesh::{base64, mesh_tree::storage};
use serde_json::{Value, json};
use std::fs;

fn update(root: &std::path::Path, command: &str) -> Result<Value, String> {
    let args = command
        .split_whitespace()
        .map(String::from)
        .collect::<Vec<_>>();
    storage::update(root, &args).map_err(|e| e.to_string())
}

#[test]
fn atlas_scopes_and_channels_survive_native_updates() {
    let dir = std::env::temp_dir().join(format!(
        "mesh-atlas-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let old = dir.join("old");
    let root = dir.join("native");
    common::write_cube_project(&old);
    storage::revise(&old, &root, &[]).unwrap();
    let apply = |cmd: &str| update(&root, cmd);
    apply("duplicate objects/1 --name Spare").unwrap();
    let bake = |tiles: Value| {
        apply(&format!(
            "atlas-bake objects --size 32 --name Merged --tiles {tiles}"
        ))
    };
    let initial = storage::tag(&root).unwrap();
    assert!(
        bake(json!([{"objects":[1]}]))
            .unwrap_err()
            .contains("missing UVs")
    );
    assert_eq!(storage::tag(&root).unwrap(), initial);

    apply("uv-project objects/1 --mode box --region [0.1,0.1,0.4,0.4] -- uv-project objects/2 --mode box").unwrap();
    apply("uv-unwrap objects --resolution 128 -- uv-pack objects --resolution 128").unwrap();
    let violations = || {
        let report = storage::open(&root)
            .unwrap()
            .execute(json!({"command":"inspect"}))
            .unwrap();
        report["source_metrics"]["region_violations"]
            .as_array()
            .unwrap()
            .len()
    };
    assert_eq!(
        violations(),
        0,
        "repacked UVs still use the old projection bounds"
    );
    apply(r#"atlas-bake objects --size 16 --name Red --tiles [{"objects":[1],"color":[211,21,13],"roughness":71,"metallic":4,"normal_rgba":"gED//w=="}]"#).unwrap();
    let tag = storage::tag(&root).unwrap();
    for tiles in [
        json!([{"source":"Red","objects":[2]}]),
        json!([{"source":"Red","color":[0,0,0]}]),
        json!([{"source":"Red","normal_rgba":"AAAAAA=="}]),
        json!([{"objects":[1]},{"objects":[1]}]),
        json!([{"objects":[2],"repeat":0}]),
    ] {
        assert!(bake(tiles.clone()).is_err(), "accepted {tiles}");
        assert_eq!(storage::tag(&root).unwrap(), tag);
    }
    bake(json!([{"source":"Red"},{"objects":[2],"color":[7,16,255]}])).unwrap();
    assert_eq!(violations(), 0, "atlas UVs outside the updated bounds");
    apply("material-consolidate objects").unwrap();
    let saved = storage::open(&root)
        .unwrap()
        .execute(json!({"command":"save"}))
        .unwrap();
    let mesh = &saved["mesh"];
    assert_eq!(mesh["textures"].as_object().unwrap().len(), 1);
    let atlas = &mesh["textures"]["Merged"];
    let pixels = |data: &Value| base64::decode(data.as_str().unwrap()).unwrap();
    let color = pixels(&atlas["rgba_base64"]);
    let rough = pixels(&atlas["maps"]["roughness"]);
    let normal = pixels(&atlas["maps"]["normal"]);
    let metal = pixels(&atlas["maps"]["metallic"]);
    for y in 0..16 {
        for x in 0..32 {
            let i = (y * 32 + x) * 4;
            let (rgb, r, m) = if x < 16 {
                ([211, 21, 13], 71, 4)
            } else {
                ([7, 16, 255], 166, 0)
            };
            let green = if x < 16 { 64 } else { 128 };
            assert_eq!(normal[i..i + 4], [128, green, 255, 255]);
            assert_eq!(color[i..i + 3], rgb);
            assert_eq!((rough[i], metal[i]), (r, m));
        }
    }
    let faces = mesh["face_textures"].as_object().unwrap();
    assert_eq!(faces.len(), 12);
    for (face, name) in faces {
        assert_eq!(name, "Merged");
        let x = if face.parse::<u64>().unwrap() <= 6 {
            0.
        } else {
            16.
        };
        for uv in mesh["uvs"][face].as_object().unwrap().values() {
            assert!((2.5..=13.5).contains(&(uv[0].as_f64().unwrap() * 32. - x)));
            assert!((2.5..=13.5).contains(&((1. - uv[1].as_f64().unwrap()) * 32.)));
        }
    }
    fs::remove_dir_all(dir).unwrap();
}
