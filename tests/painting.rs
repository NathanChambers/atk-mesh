use atk_mesh::{Document, base64, session::Session};
use serde_json::{Value, json};

fn save(document: &mut Document) -> Value {
    document.execute(json!({"command":"save"})).unwrap()
}

fn define(document: &mut Document) {
    document.execute(json!({"command":"texture_define","name":"paint","width":16,"height":16,"rgba_base64":atk_mesh::base64::encode(&[0, 0, 255, 255].repeat(256))})).unwrap();
    document
        .execute(json!({"command":"uv_project","mode":"box"}))
        .unwrap();
    document
        .execute(json!({"command":"texture_assign","texture":"paint"}))
        .unwrap();
}
fn bytes(project: &Value, channel: &str) -> Vec<u8> {
    let texture = &project["mesh"]["textures"]["paint"];
    let data = if channel == "base_color" {
        &texture["rgba_base64"]
    } else {
        &texture["maps"][channel]
    };
    base64::decode(data.as_str().unwrap()).unwrap()
}

#[test]
fn workspace_images_are_shared_portable_and_checked_before_open() {
    use std::fs;
    let root = std::env::temp_dir().join(format!("mesh-images-{}", std::process::id()));
    let mut doc = Document::default();
    define(&mut doc);
    doc.execute(json!({"command":"texture_define","name":"paint","width":16,"height":16,"rgba_base64":base64::encode(&[128,0,128,255].repeat(256)),"maps":{"roughness":base64::encode(&[255;1024])}})).unwrap();
    let original = save(&mut doc);
    fs::create_dir_all(&root).unwrap();
    let path = root.join("project.json");
    fs::write(&path, original.to_string()).unwrap();
    let session = Session::open_workspace(root.clone()).unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), original.to_string());
    let source = atk_mesh::mesh_tree::storage::source(&root).unwrap();
    let mut saved: Value = serde_json::from_str(&source).unwrap();
    let file = saved["mesh"]["textures"]["paint"]["rgba_base64"]["file"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(file.starts_with("textures/") && file.ends_with(".png"));
    assert_eq!(fs::read_dir(root.join("textures")).unwrap().count(), 2);
    assert_eq!(
        Session::workspace_value(&root, &source).unwrap()["mesh"],
        original["mesh"]
    );
    let id = session.read("/sessions").unwrap()["current"]
        .as_str()
        .unwrap()
        .to_owned();
    let snapshot = session.read(&format!("/sessions/{id}/states/0")).unwrap();
    assert_eq!(snapshot["mesh"], original["mesh"]);
    drop(session);
    let mut reopened = Session::open_workspace(root.clone()).unwrap();
    assert_eq!(reopened.state()["mesh"], original["mesh"]);
    let export = reopened.execute(json!({"command":"save"}));
    let artifact = export["result"]["artifacts"]["project"]["path"]
        .as_str()
        .unwrap();
    let standalone: Value = serde_json::from_slice(&fs::read(artifact).unwrap()).unwrap();
    assert_eq!(standalone["mesh"], original["mesh"]);
    drop(reopened);
    assert_eq!(fs::read_dir(root.join("textures")).unwrap().count(), 2);
    saved["mesh"]["textures"]["paint"]["rgba_base64"]["file"] = json!("../outside.png");
    assert!(Session::workspace_value(&root, &saved.to_string()).is_err());
    let before = fs::read(&path).unwrap();
    fs::remove_file(root.join(file)).unwrap();
    assert!(Session::open_workspace(root.clone()).is_err());
    assert_eq!(fs::read(&path).unwrap(), before);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn reimport_preserves_sibling_maps_and_native_group_handoff() {
    let root = std::env::temp_dir().join(format!("mesh-reimport-{}", std::process::id()));
    let mut doc = Document::default();
    doc.execute(json!({"command":"object_create_box","name":"insert","min":[2,0,0],"max":[3,1,1]}))
        .unwrap();
    doc.execute(
        json!({"command":"collection_create","name":"module","objects":[1,2],"primary":true}),
    )
    .unwrap();
    doc.execute(json!({"command":"landmark_set","name":"pin","vertices":[9]}))
        .unwrap();
    doc.execute(json!({"command":"region_define","name":"seam","object":1,"faces":[1]}))
        .unwrap();
    define(&mut doc);
    doc.execute(json!({"command":"texture_define","name":"paint","width":16,"height":16,"rgba_base64":base64::encode(&[128,0,128,255].repeat(256)),"maps":{"roughness":base64::encode(&[255;1024]),"normal":base64::encode(&[128,128,255,255].repeat(256))}})).unwrap();
    let before = save(&mut doc);
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("project.json"), before.to_string()).unwrap();
    for size in [8, 16] {
        let file = std::fs::File::create(root.join(format!("{size}.png"))).unwrap();
        let mut encoder = png::Encoder::new(file, size, size);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder
            .write_header()
            .unwrap()
            .write_image_data(&[0, 255, 0, 255].repeat((size * size) as usize))
            .unwrap();
    }
    let mut session = Session::open_workspace(root.clone()).unwrap();
    let import = json!({"command":"texture_import","name":"paint","path":"16.png"});
    let result = session.execute(import.clone());
    assert_eq!(result["ok"], true, "{result}");
    let after = session.state();
    assert_eq!(
        after["mesh"]["textures"]["paint"]["maps"],
        before["mesh"]["textures"]["paint"]["maps"]
    );
    assert_eq!(&bytes(&after, "base_color")[..4], &[0, 255, 0, 255]);
    for key in [
        "uvs",
        "landmarks",
        "components",
        "collections",
        "face_textures",
    ] {
        assert!(before["mesh"].get(key).is_some(), "{key}");
        assert_eq!(before["mesh"][key], after["mesh"][key]);
    }
    assert_eq!(session.execute(json!({"command":"undo"}))["ok"], true);
    assert_eq!(session.state()["mesh"], before["mesh"]);
    let mut smaller = import.clone();
    smaller["path"] = json!("8.png");
    assert_eq!(session.execute(smaller.clone())["ok"], false);
    assert_eq!(session.state()["mesh"], before["mesh"]);
    smaller["replace_stack"] = json!(true);
    assert_eq!(session.execute(smaller)["ok"], true);
    assert_eq!(session.state()["mesh"]["textures"]["paint"]["width"], 8);
    assert_eq!(session.execute(json!({"command":"undo"}))["ok"], true);
    assert_eq!(session.execute(import)["ok"], true);
    assert_eq!(
        session.state()["mesh"]["textures"]["paint"],
        after["mesh"]["textures"]["paint"]
    );
    drop(session);

    let target = root.join("handoff");
    std::fs::create_dir(&target).unwrap();
    let source = atk_mesh::mesh_tree::storage::source(&root).unwrap();
    std::fs::write(target.join("project.json"), source).unwrap();
    std::fs::create_dir(target.join("textures")).unwrap();
    for image in std::fs::read_dir(root.join("textures")).unwrap() {
        let image = image.unwrap();
        std::fs::copy(
            image.path(),
            target.join("textures").join(image.file_name()),
        )
        .unwrap();
    }
    let mut reopened = Session::open_workspace(target).unwrap();
    for key in [
        "uvs",
        "landmarks",
        "components",
        "collections",
        "face_textures",
    ] {
        assert_eq!(reopened.state()["mesh"][key], before["mesh"][key]);
    }
    assert_eq!(
        reopened.state()["mesh"]["textures"]["paint"],
        after["mesh"]["textures"]["paint"]
    );
    let options = json!({"format":"glb","merge":"collection"});
    let export = reopened.execute(json!({"command":"export","format":"glb","merge":"collection"}));
    let path = &export["result"]["artifacts"]["glb"]["path"];
    let verified = reopened.execute(json!({"command":"export_verify","path":path,"export":options,"baseline":"source","response":"full"}));
    assert_eq!(verified["result"]["status"], "passed", "{verified}");
    drop(reopened);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn material_captures_respond_to_detail_maps_without_altering_unlit_color() {
    let mut document = Document::default();
    define(&mut document);
    let request = json!({"command":"capture","mode":"material","width":64,"height":64,"yaw":0,"pitch":0,"zoom":150});
    let initial = document.execute(request.clone()).unwrap()["png_base64"].clone();
    let unlit_request = json!({"command":"capture","mode":"textured","width":64,"height":64,"yaw":0,"pitch":0,"zoom":150});
    let unlit = document.execute(unlit_request.clone()).unwrap()["png_base64"].clone();
    for (_name, channel, color) in [
        ("normal", "normal", [1.0, 0.5, 0.5, 1.0]),
        ("rough", "roughness", [1.0, 1.0, 1.0, 1.0]),
        ("spec", "specular", [1.0, 1.0, 1.0, 1.0]),
        ("metal", "metallic", [1.0, 1.0, 1.0, 1.0]),
    ] {
        let rgba = color.map(|c| (c * 255.0_f64).round() as u8);
        document.execute(json!({"command":"texture_define","name":"paint","width":16,"height":16,"rgba_base64":base64::encode(&[0,0,255,255].repeat(256)),"maps":{(channel):base64::encode(&rgba.repeat(256))}})).unwrap();
        let changed = document.execute(request.clone()).unwrap()["png_base64"].clone();
        assert_ne!(changed, initial, "{channel} must affect lit output");
        assert_eq!(
            document.execute(unlit_request.clone()).unwrap()["png_base64"],
            unlit
        );
        document.execute(json!({"command":"undo"})).unwrap();
        assert_eq!(
            document.execute(request.clone()).unwrap()["png_base64"],
            initial
        );
    }
}

#[test]
fn tangent_normals_do_not_flip_across_a_front_facing_perspective_surface() {
    let mut document = Document::default();
    define(&mut document);
    document.execute(json!({"command":"texture_define","name":"paint","width":16,"height":16,"rgba_base64":base64::encode(&[153,102,64,255].repeat(256)),"maps":{"normal":base64::encode(&[128,255,128,255].repeat(256))}})).unwrap();
    let request = json!({"command":"capture","mode":"material","width":128,"height":128,"projection":"perspective","position":[0,0,4],"target":[0,0,0],"fov":45});
    let decode = |result: Value| {
        let bytes = base64::decode(result["png_base64"].as_str().unwrap()).unwrap();
        let mut reader = png::Decoder::new(std::io::Cursor::new(bytes))
            .read_info()
            .unwrap();
        let mut pixels = vec![0; reader.output_buffer_size()];
        reader.next_frame(&mut pixels).unwrap();
        pixels
    };
    let pixels = decode(document.execute(request.clone()).unwrap());
    let left = &pixels[(52 * 128 + 64) * 3..(52 * 128 + 64) * 3 + 3];
    let right = &pixels[(76 * 128 + 64) * 3..(76 * 128 + 64) * 3 + 3];
    // Perspective view vectors change the specular response by under 10 levels; a flipped tangent frame shifts it by over 150.
    for axis in 0..3 {
        assert!((i32::from(left[axis]) - i32::from(right[axis])).abs() < 16);
    }
    document
        .execute(json!({"command":"uv_transform","faces":[2],"scale":[1,-1]}))
        .unwrap();
    let mirrored = decode(document.execute(request).unwrap());
    let center = (64 * 128 + 64) * 3;
    assert!((i32::from(pixels[center]) - i32::from(mirrored[center])).abs() > 5);
}

#[test]
fn legacy_stacks_are_portable_and_replacement_is_revision_guarded() {
    use std::fs;
    let root = std::env::temp_dir().join(format!("mesh-material-source-{}", std::process::id()));
    let model = root.join(".mesh/workspaces/model");
    fs::create_dir_all(&model).unwrap();
    let mut doc = Document::default();
    define(&mut doc);
    let mut project = save(&mut doc);
    let mut texture = project["mesh"]["textures"]["paint"].clone();
    texture["paint"] =
        json!({"base":{"base_color":texture["rgba_base64"]},"layers":[],"normal_from_height":null});
    project["mesh"]["textures"]["paint"] = texture.clone();
    fs::write(model.join("project.json"), project.to_string()).unwrap();
    let mut session = Session::open_workspace(model.clone()).unwrap();
    let revision = session.revision();
    let export = session.execute(
        json!({"command":"material_source","texture":"paint","geometry":true,"revision":revision}),
    );
    assert_eq!(export["ok"], true, "{export}");
    let source: Value =
        serde_json::from_slice(&fs::read(model.join("material-source.json")).unwrap()).unwrap();
    assert_eq!(source["image"], texture);
    assert_eq!(source["faces"].as_object().unwrap().len(), 6);
    assert_eq!(session.revision(), revision);
    let material = root.join(".materials/workspaces/cloth");
    fs::create_dir_all(material.join("1")).unwrap();
    fs::write(
        material.join("project.json"),
        json!({"revision":1,"packed_orm":true,"layers":{"texture":"paint"}}).to_string(),
    )
    .unwrap();
    texture.as_object_mut().unwrap().remove("paint");
    fs::write(material.join("1/snapshot.json"), texture.to_string()).unwrap();
    let mut request = json!({"command":"material_import","name":"paint","session":"cloth","material_revision":1,"replace":true,"revision":revision+1});
    assert_eq!(session.execute(request.clone())["ok"], false);
    request["revision"] = json!(revision);
    let result = session.execute(request);
    assert_eq!(result["ok"], true, "{result}");
    assert_eq!(session.state()["mesh"]["textures"]["paint"], texture);

    let mut referenced = texture.clone();
    let (width, height) = (texture["width"].as_u64().unwrap(), texture["height"].as_u64().unwrap());
    fs::create_dir(material.join("images")).unwrap();
    let file = fs::File::create(material.join("images/color.png")).unwrap();
    let mut encoder = png::Encoder::new(file, width as u32, height as u32);
    encoder.set_color(png::ColorType::Rgba);
    let pixels = base64::decode(texture["rgba_base64"].as_str().unwrap()).unwrap();
    encoder.write_header().unwrap().write_image_data(&pixels).unwrap();
    referenced["rgba_base64"] = json!("file:color.png");
    referenced["maps"] = json!({"roughness":"file:color.png"});
    fs::write(material.join("1/snapshot.json"), referenced.to_string()).unwrap();
    let copy = session.execute(json!({"command":"material_import","name":"copy","session":"cloth","material_revision":1}));
    assert_eq!(copy["ok"], true, "{copy}");
    let mut expected = texture.clone();
    expected["maps"] = json!({"roughness":texture["rgba_base64"]});
    assert_eq!(session.state()["mesh"]["textures"]["copy"], expected);
    assert_eq!(session.execute(json!({"command":"undo"}))["ok"], true);

    assert_eq!(
        session.state()["mesh"]["face_textures"],
        project["mesh"]["face_textures"]
    );
    assert_eq!(session.execute(json!({"command":"undo"}))["ok"], true);
    assert_eq!(
        session.state()["mesh"]["textures"]["paint"],
        source["image"]
    );
    drop(session);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn repeated_saves_track_texture_edits_undo_and_missing_files() {
    use std::fs;
    let root = std::env::temp_dir().join(format!("mesh-saves-{}", std::process::id()));
    let mut session = Session::open_workspace(root.clone()).unwrap();
    let pixels = |color: [u8; 4]| base64::encode(&color.repeat(4));
    let define = |name: &str, color| json!({"command":"texture_define","name":name,"width":2,"height":2,"rgba_base64":pixels(color)});
    let saved = || Session::workspace_value(&root, &atk_mesh::mesh_tree::storage::source(&root).unwrap()).unwrap();
    let steps = [
        json!({"command":"cube"}),
        define("paint", [255, 0, 0, 255]),
        define("other", [0, 255, 0, 255]),
        json!({"command":"shade_smooth","object":1,"angle":40}),
        json!({"command":"texture_settings","texture":"paint","opacity":0.5}),
        define("paint", [0, 0, 255, 255]),
        json!({"command":"undo"}),
        json!({"command":"texture_remove","texture":"other"}),
        define("other", [9, 9, 9, 255]),
    ];
    for step in steps {
        let result = session.execute(step.clone());
        assert_eq!(result["ok"], true, "{step}: {result}");
        assert_eq!(saved()["mesh"], session.state()["mesh"], "{step}");
    }

    for file in fs::read_dir(root.join("textures")).unwrap() {
        fs::remove_file(file.unwrap().path()).unwrap();
    }
    assert_eq!(session.execute(json!({"command":"shade_smooth","object":1,"angle":50}))["ok"], true);
    assert_eq!(saved()["mesh"], session.state()["mesh"]);
    drop(session);
    fs::remove_dir_all(root).unwrap();
}
