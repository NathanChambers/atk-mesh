use atk_mesh::{Document, session::Session};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        let sequence = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("mesh-glb-{}-{sequence}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn write(&self, source: Value) -> PathBuf {
        self.write_with_attributes(source, &[])
    }

    fn write_with_attributes(&self, mut source: Value, extra: &[u8]) -> PathBuf {
        let mut binary = vec![];
        for position in [[0.0_f32, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]] {
            for component in position {
                binary.extend(component.to_le_bytes());
            }
            binary.extend([0; 4]);
        }
        binary.extend([0, 1, 2, 0]);
        binary.extend_from_slice(extra);
        source["asset"] = json!({"version":"2.0"});
        source["buffers"] = json!([{"byteLength":binary.len()}]);
        source["bufferViews"] = json!([{"buffer":0,"byteLength":48,"byteStride":16},{"buffer":0,"byteOffset":48,"byteLength":3}]);
        if !extra.is_empty() {
            let view = json!({"buffer":0,"byteOffset":52,"byteLength":extra.len(),"byteStride":8});
            source["bufferViews"].as_array_mut().unwrap().push(view);
        }
        if source.get("accessors").is_none() {
            source["accessors"] = json!([{"bufferView":0,"componentType":5126,"type":"VEC3","count":3},{"bufferView":1,"componentType":5121,"type":"SCALAR","count":3}]);
        }
        if source.get("meshes").is_none() {
            source["meshes"] = json!([{"primitives":[{"attributes":{"POSITION":0},"indices":1}]}]);
        }
        let mut encoded = serde_json::to_vec(&source).unwrap();
        while encoded.len() % 4 != 0 {
            encoded.push(b' ');
        }
        let length = 12 + 8 + encoded.len() + 8 + binary.len();
        let mut bytes = b"glTF".to_vec();
        bytes.extend(2_u32.to_le_bytes());
        bytes.extend((length as u32).to_le_bytes());
        bytes.extend((encoded.len() as u32).to_le_bytes());
        bytes.extend(0x4e4f534a_u32.to_le_bytes());
        bytes.extend(encoded);
        bytes.extend((binary.len() as u32).to_le_bytes());
        bytes.extend(0x004e4942_u32.to_le_bytes());
        bytes.extend(binary);
        let path = self.0.join("fixture.glb");
        std::fs::write(&path, bytes).unwrap();
        path
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn source() -> Value {
    json!({"scenes":[{"nodes":[0]}],"nodes":[{"translation":[2,3,4],"children":[1,2]},{"name":"Part","mesh":0,"scale":[-2,1,1]},{"name":"Part","mesh":0,"translation":[0,0,5]}]})
}

#[test]
fn import_appends_transformed_objects_and_is_undoable() {
    let fixture = Fixture::new();
    let path = fixture.write(source());
    let mut document = Document::default();
    let before = document.execute(json!({"command":"save"})).unwrap();
    let imported = document
        .execute(json!({"command":"import_glb","path":path}))
        .unwrap();
    assert_eq!(imported["operation"]["objects"], json!([2, 3]));
    assert_eq!(imported["mesh"]["objects"]["2"]["name"], "Part");
    assert_eq!(imported["mesh"]["objects"]["3"]["name"], "Part 2");
    assert_eq!(
        imported["mesh"]["objects"]["2"]["origin"],
        json!([2.0, 3.0, 4.0])
    );
    assert_eq!(imported["mesh"]["vertices"]["10"], json!([0.0, 3.0, 4.0]));
    assert_eq!(imported["mesh"]["vertices"]["12"], json!([2.0, 3.0, 9.0]));
    assert_eq!(imported["mesh"]["faces"]["7"], json!([9, 11, 10]));
    assert_eq!(imported["mesh"]["faces"]["8"], json!([12, 13, 14]));
    assert_eq!(
        imported["mesh"]["objects"]["1"],
        before["mesh"]["objects"]["1"]
    );
    assert_eq!(
        document.execute(json!({"command":"undo"})).unwrap()["mesh"],
        before["mesh"]
    );
    assert_eq!(
        document.execute(json!({"command":"redo"})).unwrap()["mesh"],
        imported["mesh"]
    );
    let saved = document.execute(json!({"command":"save"})).unwrap();
    let mut restored = Document::default();
    assert_eq!(
        restored
            .execute(json!({"command":"load","project":saved}))
            .unwrap()["mesh"],
        imported["mesh"]
    );
}

#[test]
fn invalid_imports_roll_back_geometry_ids_and_history() {
    let fixture = Fixture::new();
    let mut document = Document::default();
    let before = document.execute(json!({"command":"inspect"})).unwrap();
    let mut invalid = source();
    invalid["nodes"][2]["mesh"] = json!(99);
    let path = fixture.write(invalid);
    assert!(
        document
            .execute(json!({"command":"import_glb","path":path}))
            .is_err()
    );
    let after = document.execute(json!({"command":"inspect"})).unwrap();
    assert_eq!(after, before);

    let mut cyclic = source();
    cyclic["nodes"][2]["children"] = json!([0]);
    let path = fixture.write(cyclic);
    assert!(
        document
            .execute(json!({"command":"import_glb","path":path}))
            .is_err()
    );
    let path = fixture.write(source());
    let mut bytes = std::fs::read(&path).unwrap();
    bytes.pop();
    std::fs::write(&path, bytes).unwrap();
    assert!(
        document
            .execute(json!({"command":"import_glb","path":path}))
            .is_err()
    );
    assert_eq!(
        document.execute(json!({"command":"inspect"})).unwrap(),
        before
    );
}

#[test]
fn session_resolves_workspace_paths_records_and_restores_imports() {
    let fixture = Fixture::new();
    fixture.write(source());
    let mut session = Session::open_workspace(fixture.0.clone()).unwrap();
    let imported = session.execute(json!({"command":"import_glb","path":"fixture.glb"}));
    assert_eq!(imported["ok"], true, "{imported}");
    assert!(imported["trace"]["session"].is_string());
    let state = session.state();
    drop(session);
    let mut session = Session::open_workspace(fixture.0.clone()).unwrap();
    assert_eq!(session.state()["mesh"], state["mesh"]);
    let outside = Fixture::new();
    let path = outside.write(source());
    assert_eq!(
        session.execute(json!({"command":"import_glb","path":path}))["ok"],
        false
    );
    assert_eq!(session.state()["mesh"], state["mesh"]);
}

#[test]
fn nonindexed_triangles_bake_column_major_matrix_and_quaternion() {
    let fixture = Fixture::new();
    let path = fixture.write(json!({
        "scenes":[{"nodes":[0]}],
        "nodes":[
            {"matrix":[1,0,0,0,0,1,0,0,0,0,1,0,2,3,4,1],"children":[1]},
            {"mesh":0,"rotation":[0,0,1,0]}
        ],
        "meshes":[{"primitives":[{"attributes":{"POSITION":0}}]}]
    }));
    let mut document = Document::default();
    let imported = document
        .execute(json!({"command":"import_glb","path":path}))
        .unwrap();
    assert_eq!(imported["mesh"]["vertices"]["9"], json!([2.0, 3.0, 4.0]));
    assert_eq!(imported["mesh"]["vertices"]["10"], json!([1.0, 3.0, 4.0]));
    assert_eq!(imported["mesh"]["vertices"]["11"], json!([2.0, 2.0, 4.0]));
}

#[test]
fn unsupported_features_and_out_of_bounds_accessors_fail_atomically() {
    let fixture = Fixture::new();
    let mut document = Document::default();
    let before = document.execute(json!({"command":"inspect"})).unwrap();
    for (pointer, value) in [
        ("/extensionsRequired", json!(["KHR_draco_mesh_compression"])),
        ("/animations", json!([{}])),
        ("/nodes/1/skin", json!(0)),
        ("/nodes/1/scale", json!([0, 1, 1])),
        ("/nodes/1/rotation", json!([0, 0, 0, 0])),
    ] {
        let mut invalid = source();
        let (parent, key) = pointer.rsplit_once('/').unwrap();
        invalid.pointer_mut(parent).unwrap()[key] = value;
        let path = fixture.write(invalid);
        assert!(
            document
                .execute(json!({"command":"import_glb","path":path}))
                .is_err(),
            "{pointer}"
        );
        assert_eq!(
            document.execute(json!({"command":"inspect"})).unwrap(),
            before
        );
    }
    let mut invalid = source();
    invalid["accessors"] = json!([{"bufferView":0,"componentType":5126,"type":"VEC3","count":4}]);
    let path = fixture.write(invalid);
    assert!(
        document
            .execute(json!({"command":"import_glb","path":path}))
            .is_err()
    );
    assert_eq!(
        document.execute(json!({"command":"inspect"})).unwrap(),
        before
    );
}

fn painted_triangle() -> Value {
    let mut data = source();
    data["accessors"] = json!([
        {"bufferView":0,"componentType":5126,"type":"VEC3","count":3},
        {"bufferView":1,"componentType":5121,"type":"SCALAR","count":3},
        {"bufferView":2,"componentType":5123,"normalized":true,"type":"VEC2","count":3},
        {"bufferView":2,"componentType":5121,"normalized":true,"type":"VEC4","count":3,"byteOffset":4}
    ]);
    data["meshes"] = json!([{"primitives":[{
        "attributes":{"POSITION":0,"TEXCOORD_0":2,"COLOR_0":3},"indices":1
    }]}]);
    data
}

// Three interleaved normalized UV16 / RGBA8 records.
const PAINT: [u8; 24] = [
    0, 0, 0, 0, 255, 0, 0, 255,
    255, 255, 0, 0, 0, 128, 0, 255,
    0, 0, 255, 255, 0, 0, 255, 120,
];

#[test]
fn import_keeps_paint_and_uv_corners_under_reflection() {
    let fixture = Fixture::new();
    let path = fixture.write_with_attributes(painted_triangle(), &PAINT);
    let mut doc = Document::default();
    let result = doc.execute(json!({"command":"import_glb","path":path})).unwrap();
    let receipt = &result["operation"];
    assert_eq!(receipt["uv_faces"], 2);
    assert_eq!(receipt["colored_vertices"], 6);
    assert_eq!(receipt["discarded_alpha_vertices"], 2);
    assert!(receipt["warnings"].to_string().contains("non-opaque alpha"));

    let mesh = &result["mesh"];
    assert_eq!(mesh["objects"]["2"]["vertex_color_space"], "linear");
    assert_eq!(mesh["objects"]["3"]["vertex_color_space"], "linear");
    assert!(mesh["objects"]["1"].get("vertex_color_space").is_none());
    assert_eq!(mesh["faces"]["7"], json!([9,11,10]));
    assert_eq!(mesh["uvs"]["7"], json!({"9":[0.0,1.0],"10":[1.0,1.0],"11":[0.0,0.0]}));
    assert_eq!(mesh["uvs"]["8"]["14"], json!([0.0,0.0]));
    assert_eq!(mesh["vertex_colors"]["10"], json!([0.0,128.0/255.0,0.0]));
    assert_eq!(mesh["vertex_colors"]["11"], json!([0.0,0.0,1.0]));

    doc.execute(json!({"command":"undo"})).unwrap();
    assert_eq!(doc.execute(json!({"command":"redo"})).unwrap()["mesh"], *mesh);
}

#[test]
fn import_float_rgb_and_uv_retains_tiled_coordinates() {
    let fixture = Fixture::new();
    let mut data = painted_triangle();
    data["accessors"][2] = json!({"bufferView":2,"componentType":5126,"type":"VEC2","count":3});
    data["meshes"][0]["primitives"][0]["attributes"]["COLOR_0"] = json!(0);
    let uv = [-0.5_f32, 1.25, 0.0, 0.0, 1.0, 1.0];
    let bytes: Vec<_> = uv.into_iter().flat_map(f32::to_le_bytes).collect();
    let path = fixture.write_with_attributes(data, &bytes);
    let mut doc = Document::default();
    let result = doc.execute(json!({"command":"import_glb","path":path})).unwrap();
    assert_eq!(result["mesh"]["uvs"]["7"]["9"], json!([-0.5,-0.25]));
    assert_eq!(result["mesh"]["vertex_colors"]["10"], json!([1.0,0.0,0.0]));
    assert_eq!(result["operation"]["discarded_alpha_vertices"], 0);
}

#[test]
fn invalid_attribute_layouts_leave_the_document_unchanged() {
    let fixture = Fixture::new();
    let mut doc = Document::default();
    let before = doc.execute(json!({"command":"inspect"})).unwrap();
    for (accessor, key, value) in [
        (2, "count", json!(2)),
        (3, "count", json!(2)),
        (3, "normalized", json!(false)),
        (3, "type", json!("VEC2")),
        (2, "byteOffset", json!(6)),
    ] {
        let mut data = painted_triangle();
        data["accessors"][accessor][key] = value;
        let path = fixture.write_with_attributes(data, &PAINT);
        assert!(doc.execute(json!({"command":"import_glb","path":path})).is_err());
        assert_eq!(doc.execute(json!({"command":"inspect"})).unwrap(), before);
    }
}
