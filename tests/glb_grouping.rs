use atk_mesh::{Document, base64};
use serde_json::{Value, json};

#[test]
fn collection_export_keeps_interleaved_face_order_and_excludes_hidden_members() {
    let mut document = Document::default();
    for request in [
        json!({"command":"object_create_box","name":"Second","min":[3,-1,-1],"max":[5,1,1]}),
        json!({"command":"object_create_box","name":"Hidden","min":[5,-1,-1],"max":[7,1,1]}),
        json!({"command":"object_add_box","object":1,"mode":"append","min":[7,-1,-1],"max":[9,1,1]}),
        json!({"command":"object_instance","object":2,"name":"Linked","value":[12,0,0]}),
        json!({"command":"collection_create","name":"Assembly","objects":[1,2,3]}),
    ] {
        document.execute(request).unwrap();
    }

    let request = json!({"command":"export","format":"glb","merge":"collection","hide_objects":[3]});
    let result = document.execute(request).unwrap();
    let bytes = base64::decode(result["glb_base64"].as_str().unwrap()).unwrap();
    let length = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
    let file: Value = serde_json::from_slice(&bytes[20..20 + length]).unwrap();
    let nodes = file["nodes"].as_array().unwrap();
    assert_eq!(nodes.len(), 2);
    assert_eq!(nodes[0]["name"], "Linked");
    assert_eq!(nodes[1]["name"], "Assembly");
    assert_eq!(nodes[1]["extras"]["sourcePivots"].as_array().unwrap().len(), 2);

    let mesh = nodes[1]["mesh"].as_u64().unwrap() as usize;
    let position = file["meshes"][mesh]["primitives"][0]["attributes"]["POSITION"].as_u64().unwrap() as usize;
    let accessor = &file["accessors"][position];
    let view = accessor["bufferView"].as_u64().unwrap() as usize;
    let offset = file["bufferViews"][view]["byteOffset"].as_u64().unwrap() as usize;
    let start = 28 + length + offset;
    let origin = nodes[1]["translation"][0].as_f64().unwrap() as f32;
    assert_eq!(accessor["count"], 72);
    // The first object's second box was appended after the second object's faces.
    for index in 0..72 {
        let at = start + 12 * index;
        let x = f32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()) + origin;
        let center = (index / 24) as f32 * 4.0;
        assert_eq!((x - center).abs(), 1.0);
    }
}
