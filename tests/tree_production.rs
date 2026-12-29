mod common;
use atk_mesh::mesh_tree::storage;
use std::fs;
fn args(s: &str) -> Vec<String> {
    s.split_whitespace().map(String::from).collect()
}
#[test]
fn production_round_trip() {
    let dir = std::env::temp_dir().join(format!(
        "mesh-production-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let old = dir.join("legacy");
    let root = dir.join("native");
    common::write_cube_project(&old);
    storage::revise(&old, &root, &[]).unwrap();
    let update = |s: &str| storage::update(&root, &args(s));
    update("duplicate objects/1 --name Child -- duplicate objects/1 --name Spare -- join objects/2 --objects [3]").unwrap();
    update("pivot-set objects/1 --pivot [1,0,0] -- parent objects/2 --parent 1 -- clip-create objects --clip Turn --duration 1 -- keyframe objects/1 --clip Turn --keys [{\"time\":0},{\"time\":1,\"rotation\":[0,0,180]}]").unwrap();
    let tag = storage::tag(&root).unwrap();
    assert!(update("parent objects/1 --parent 2").is_err());
    assert!(update("join objects/1 --objects [2]").is_err());
    let result=update("clip-sample objects --clip Turn --time 0.5 -- inspect-motion objects/1 --target 2 --clip Turn --steps 2").unwrap();
    let origin = &result["operations"][0]["poses"][1]["origin"];
    assert!((origin[0].as_f64().unwrap() - 1.).abs() < 1e-6);
    assert!((origin[1].as_f64().unwrap() + 1.).abs() < 1e-6);
    assert_eq!(result["operations"][1]["samples"], 3);
    assert_eq!(storage::tag(&root).unwrap(), tag);
    update("uv-unwrap objects --resolution 256 --padding 2 -- atlas-bake objects --size 32 --name A --tiles [{\"objects\":[1],\"color\":[10,20,30]}] -- atlas-bake objects --size 32 --name B --tiles [{\"objects\":[2],\"color\":[10,20,30]}] -- material-consolidate objects").unwrap();
    let budget = update("inspect-budget objects").unwrap();
    assert_eq!(budget["operations"][0]["materials"], 1);
    assert_eq!(budget["operations"][0]["estimated_draw_calls"], 2);
    let mut doc = storage::open(&root).unwrap();
    let glb = doc
        .execute(serde_json::json!({"command":"export","format":"glb"}))
        .unwrap();
    let bytes = atk_mesh::base64::decode(glb["glb_base64"].as_str().unwrap()).unwrap();
    let n = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
    let g: serde_json::Value = serde_json::from_slice(&bytes[20..20 + n]).unwrap();
    assert_eq!(g["animations"][0]["name"], "Turn");
    assert_eq!(g["nodes"][0]["children"][0], 1);
    assert_eq!(g["materials"].as_array().unwrap().len(), 1);
    let simple = dir.join("simple");
    storage::revise(
        &old,
        &simple,
        &args("subdivision objects/1 --levels 2 --name Sphere -- decimate objects/2 --target 100"),
    )
    .unwrap();
    let b = storage::update(&simple, &args("inspect-budget objects")).unwrap();
    assert!(b["operations"][0]["triangles"].as_u64().unwrap() <= 112);
    let master = storage::open(&simple).unwrap();
    let level = dir.join("level");
    storage::lod(&master, &level, 80, true, &[1]).unwrap();
    let budget = storage::update(&level, &args("inspect-budget objects")).unwrap();
    assert_eq!(budget["operations"][0]["triangles"], 80);
    assert!(storage::lod(&doc, &dir.join("invalid"), 12, true, &[]).is_err());
    let capture=update("clip-sample objects --clip Turn --time 0.5 --render {\"width\":128,\"height\":128,\"mode\":\"material\"}").unwrap();
    assert!(
        capture["operations"][0]["png_base64"]
            .as_str()
            .unwrap()
            .starts_with("iVBOR")
    );
    fs::remove_dir_all(dir).unwrap();
}
