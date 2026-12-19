#[path = "support/texture_mesh.rs"]
mod texture_mesh;

use atk_mesh::Document;
use serde_json::{Value, json};

fn fixture(geometry: &str) -> Document {
    let mut document = Document::default();
    let project = texture_mesh::project(geometry);
    run(&mut document, json!({"command":"load","project":project}));
    run(
        &mut document,
        json!({"command":"texture_define","name":"atlas","width":128,"height":128,"rgba_base64":atk_mesh::base64::encode(&[0, 0, 0, 255].repeat(16384))}),
    );
    run(
        &mut document,
        json!({"command":"texture_assign","texture":"atlas"}),
    );
    document
}

fn run(document: &mut Document, request: Value) -> Value {
    document
        .execute(request.clone())
        .unwrap_or_else(|error| panic!("{request}: {error}"))
}

#[test]
fn cube_face_expansion_and_named_region_mask() {
    let mut cube = fixture(include_str!("fixtures/atlas-cube-geometry.json"));
    let island = run(
        &mut cube,
        json!({"command":"query_texture_faces","seed_face":1,"expand":"uv_island"}),
    );
    assert_eq!(island["faces"], json!([1]));
    let connected = run(
        &mut cube,
        json!({"command":"query_texture_faces","seed_face":1,"expand":"connected"}),
    );
    assert_eq!(connected["faces"], json!([1, 2, 3, 4, 5, 6]));
    run(&mut cube,json!({"command":"region_define","name":"lower-left","faces":[1]}));
    assert_eq!(run(&mut cube,json!({"command":"query_texture_faces","region":"lower-left"}))["faces"],json!([1]));
}
