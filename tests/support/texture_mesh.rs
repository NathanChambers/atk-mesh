use serde_json::{Value, json};

pub fn project(geometry: &str) -> Value {
    let mut mesh: Value = serde_json::from_str(geometry).unwrap();
    let count = mesh["vertices"].as_object().unwrap().len();
    let vertices: Vec<_> = (1..=count).collect();
    mesh["objects"] = json!({"1":{"name":"test","origin":[0,0,0],"vertices":vertices}});
    mesh["selection"] = json!([]);
    json!({"version":3,"mesh":mesh})
}
