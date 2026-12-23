use atk_render::{mesh_preview, mesh_style};
use serde_json::json;
use std::fs;

#[test]
fn previews_are_scoped_read_only_and_preserve_project_bindings() {
    let root = std::env::temp_dir().join(format!("mesh-picker-{}", std::process::id()));
    let workspace = root.join(".mesh/workspaces/lamp");
    fs::create_dir_all(&workspace).unwrap();
    fs::create_dir(root.join(".materials")).unwrap();
    assert_eq!(
        mesh_preview(&workspace, "catalog").unwrap()["styles"],
        json!([])
    );
    let file = root.join(".materials/styles.json");
    let source = json!({
        "revision": 5,
        "shaders": {"cel":{"parameters":{"tint":[1,1,1]},"nodes":[{"id":"ink","op":"multiply","inputs":["base","tint"]}],"output":"ink"}},
        "instances":{"red":{"shader":"cel","parameters":{"tint":[1,0,0]}}},
        "styles":{"main":{"default":"pbr","bindings":{"frame":"red"}},"alt":{"default":"unlit"}},
        "active":"main"
    }).to_string();
    fs::write(&file, &source).unwrap();
    let preview = |key| mesh_preview(&workspace, key).unwrap();
    let catalog = preview("catalog");
    assert!(catalog.get("program").is_none());
    assert_eq!(catalog["shaders"], json!(["cel"]));
    assert_eq!(catalog["instances"], json!(["red"]));
    assert_eq!(catalog["styles"], json!(["alt", "main"]));
    assert_eq!(
        preview("project")["program"],
        mesh_style(&workspace).unwrap()
    );
    assert_eq!(preview("style:main")["program"]["bindings"]["frame"], 1);
    assert_eq!(preview("style:alt")["program"]["default"], -4);
    let red = preview("instance:red");
    assert_eq!(red["program"]["bindings"], json!({}));
    assert_ne!(
        red["program"]["source"],
        preview("shader:cel")["program"]["source"]
    );
    assert!(mesh_preview(&workspace, "shader:absent").is_err());
    assert_eq!(fs::read_to_string(file).unwrap(), source);
    fs::remove_dir_all(root).unwrap();
}
