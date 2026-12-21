use atk_mesh::Document;
use serde_json::{Value, json};
use std::path::Path;
use std::process::Command;

fn invoke(root: &Path, request: Value, output: &str) -> Value {
    let input = root.join("request.json");
    std::fs::write(&input, request.to_string()).unwrap();
    let result = Command::new(env!("CARGO_BIN_EXE_atk-mesh-cli"))
        .current_dir(root)
        .env("MESH_PORT", "invalid")
        .arg("--input")
        .arg(input)
        .args(["--output", output])
        .output()
        .unwrap();
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let reply: Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(reply["ok"], true);
    reply["result"].clone()
}

#[test]
fn reconstructs_masked_depth_and_fits_visible_vertices() {
    let root = std::env::temp_dir().join(format!("mesh-depth-reconstruction-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let write_png = |name: &str, bit_depth, data: &[u8]| {
        let file = std::fs::File::create(root.join(name)).unwrap();
        let mut encoder = png::Encoder::new(file, 64, 64);
        encoder.set_color(png::ColorType::Grayscale);
        encoder.set_depth(bit_depth);
        encoder.write_header().unwrap().write_image_data(data).unwrap();
    };
    let mask: Vec<_> = (0..4096).map(|index| if index % 64 == 32 { 0 } else { 255 }).collect();
    write_png("mask.png", png::BitDepth::Eight, &mask);
    let depths: Vec<_> = (0..4096).flat_map(|index| {
        let sample = if index % 64 < 16 { 0_u16 } else { u16::MAX };
        sample.to_be_bytes()
    }).collect();
    write_png("depth.png", png::BitDepth::Sixteen, &depths);
    let view = json!({
        "camera":{"width":64,"height":64,"yaw":0,"pitch":0,"zoom":200},
        "mask":"mask.png","depth":"depth.png","distance_range":[0,0.25],
        "aspect":"front_three_quarter","source":"original"
    });
    let built = invoke(&root, json!({"command":"depth_mesh","view":view}), "surface.json");
    assert_eq!(built["faces"], 2 * 63 * 60);
    assert_eq!(built["reference_coverage"]["suggested_views"][0]["aspect"], "side");

    let mut document = Document::empty();
    document.execute(json!({"command":"object_create_box","name":"Visible","min":[-0.4,-0.4,-0.75],"max":[0.4,0.4,-0.5]})).unwrap();
    document.execute(json!({"command":"object_create_box","name":"Hidden","min":[-0.25,-0.25,-1.25],"max":[-0.1,-0.1,-1]})).unwrap();
    let project = document.execute(json!({"command":"save"})).unwrap();
    let vertices: Vec<_> = project["mesh"]["vertices"].as_object().unwrap().iter()
        .filter(|(_, point)| point[2].as_f64().unwrap() != -0.75)
        .map(|(id, _)| id.parse::<u64>().unwrap()).collect();
    std::fs::write(root.join("box.json"), project.to_string()).unwrap();
    let fit = invoke(&root, json!({
        "command":"fit_depth","view":view,"project":"box.json","vertices":vertices,
        "strength":0.5,"maximum_move":1
    }), "fit.json");
    assert_eq!(fit["fitted_vertices"], 4);
    assert_eq!(fit["skipped_vertices"], 8);
    assert_eq!(fit["mean_target_distance_after"].as_f64().unwrap() * 2.0,
        fit["mean_target_distance_before"].as_f64().unwrap());
}

#[test]
fn orthographic_landmarks_fit_uniform_scale_and_pan() {
    let root = std::env::temp_dir().join(format!("mesh-ortho-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let request = json!({
        "command":"reference_guides",
        "camera":{"width":800,"height":600,"yaw":0,"pitch":0,"center":[1,2,3]},
        "anchors":[{"world":[0,0,0],"pixel":[200,400]},{"world":[2,0,0],"pixel":[600,400]}],
        "guides":[{"kind":"landmark","points":[[400,200]]}]
    });
    let result = invoke(&root, request, "alignment.json");
    assert_eq!(result["camera"]["pixels_per_unit"], 200.0);
    assert_eq!(result["fit_diagnostics"]["rms_canvas_pixels"], 0.0);
    assert_eq!(result["guides"][0]["rays"][0]["origin"], json!([1.0,1.0,3.0]));
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn exports_reference_guides_and_fits_camera() {
    let root = std::env::temp_dir().join(format!("mesh-reconstruction-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let camera = json!({"width":160,"height":160,"projection":"perspective","position":[0,0,3],"yaw":0,"pitch":0,"fov":90,"lens_shift":[0.1,0]});
    let guides = json!([
        {"kind":"silhouette","points":[[80,64],[112,64],[112,96],[80,96]]},
        {"kind":"edge","points":[[80,64],[112,64]]},
        {"kind":"landmark","points":[[96,80]]}
    ]);
    let request = json!({"command":"reference_guides","camera":camera,"guides":guides});
    let output = invoke(&root, request, "guides.svg");
    assert_eq!(
        output["guides"][2]["rays"][0]["origin"],
        json!([0.0, 0.0, 3.0])
    );
    let direction = &output["guides"][2]["rays"][0]["direction"];
    assert!(direction[0].as_f64().unwrap().abs() < 1e-12);
    assert_eq!(direction[2], -1.0);
    let svg = std::fs::read_to_string(root.join("guides.svg")).unwrap();
    assert!(svg.contains("<polygon") && svg.contains("<polyline") && svg.contains("<circle"));

    let mut anchors = Vec::new();
    for x in [-0.5, 0.5] {
        for y in [-0.4, 0.4] {
            for z in [-0.3, 0.3] {
                let scale = 80.0 / (3.0 - z);
                anchors.push(json!({"world":[x,y,z],"pixel":[96.0+x*scale,80.0-y*scale]}));
            }
        }
    }
    let mut initial_camera = camera.clone();
    initial_camera["position"] = json!([0.2, 0, 3]);
    let fitted = invoke(
        &root,
        json!({"command":"reference_guides","camera":initial_camera,"guides":guides,"anchors":anchors,"fit_parameters":["position_x"]}),
        "fitted-guides.json",
    );
    assert!(
        fitted["fit_diagnostics"]["rms_canvas_pixels"]
            .as_f64()
            .unwrap()
            < 1e-5
    );

    println!("Test artifacts: {}", root.display());
}
