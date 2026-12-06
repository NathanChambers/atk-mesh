use crate::{Mesh, vector};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeSet;

const MAX_LANDMARKS: usize = 256;
const MAX_VERTICES: usize = 256;

#[derive(Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(super) enum Landmark {
    Fixed { position: [f64; 3] },
    Bound { vertices: BTreeSet<u64> },
}

impl Landmark {
    fn valid(&self) -> bool {
        match self {
            Self::Fixed { position } => position.iter().all(|value| value.is_finite()),
            Self::Bound { vertices } => !vertices.is_empty() && vertices.len() <= MAX_VERTICES,
        }
    }

    fn position(&self, mesh: &Mesh) -> Option<[f64; 3]> {
        match self {
            Self::Fixed { position } => Some(*position),
            Self::Bound { vertices } => {
                let count = vertices.len() as f64;
                let mut center = [0.0; 3];
                for vertex in vertices {
                    let point = mesh.vertices.get(vertex)?;
                    for (sum, coordinate) in center.iter_mut().zip(point) {
                        *sum += coordinate / count;
                    }
                }
                Some(center)
            }
        }
    }
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.trim() == name
        && name.len() <= 96
        && !name.chars().any(char::is_control)
}

pub(super) fn validate(mesh: &Mesh) -> Result<(), String> {
    if mesh.landmarks.len() > MAX_LANDMARKS {
        return Err("landmark budget exceeded (256)".into());
    }
    for (name, landmark) in &mesh.landmarks {
        if !valid_name(name) || !landmark.valid() {
            return Err(format!("invalid saved landmark {name:?}"));
        }
    }
    Ok(())
}

pub(super) fn edit(mesh: &mut Mesh, command: &str, request: &Value) -> Result<Value, String> {
    let name = request["name"].as_str().filter(|name| valid_name(name))
        .ok_or("landmark name must contain 1..96 bytes without surrounding whitespace or control characters")?;
    if command == "landmark_remove" {
        mesh.landmarks.remove(name).ok_or("unknown landmark")?;
        return Ok(json!({"name":name,"removed":true}));
    }

    let landmark = match (request.get("position"), request.get("vertices")) {
        (Some(position), None) => Landmark::Fixed {
            position: vector(position)?,
        },
        (None, Some(vertices)) => {
            let vertices: BTreeSet<u64> = serde_json::from_value(vertices.clone())
                .map_err(|_| "vertices must contain vertex IDs")?;
            if vertices.iter().any(|id| !mesh.vertices.contains_key(id)) {
                return Err("landmark vertices must exist in the mesh".into());
            }
            Landmark::Bound { vertices }
        }
        _ => return Err("provide either position or vertices".into()),
    };
    if !landmark.valid() {
        return Err("landmark requires a finite position or 1..256 distinct vertices".into());
    }
    if mesh.landmarks.len() >= MAX_LANDMARKS && !mesh.landmarks.contains_key(name) {
        return Err("landmark budget exceeded (256)".into());
    }
    let result = describe(mesh, name, &landmark);
    mesh.landmarks.insert(name.to_owned(), landmark);
    Ok(result)
}

fn describe(mesh: &Mesh, name: &str, landmark: &Landmark) -> Value {
    let mut result = json!(landmark);
    result["name"] = json!(name);
    result["position"] = json!(landmark.position(mesh));
    if let Landmark::Bound { vertices } = landmark {
        let missing: Vec<_> = vertices
            .iter()
            .filter(|id| !mesh.vertices.contains_key(id))
            .collect();
        result["missing_vertices"] = json!(missing);
    }
    result
}

pub(super) fn query(mesh: &Mesh, request: &Value, revision: u64) -> Result<Value, String> {
    let mut landmarks = Vec::new();
    if let Some(value) = request.get("names") {
        let names: BTreeSet<String> = serde_json::from_value(value.clone())
            .map_err(|_| "names must contain landmark names")?;
        for name in names {
            let landmark = mesh
                .landmarks
                .get(&name)
                .ok_or_else(|| format!("unknown landmark {name:?}"))?;
            landmarks.push(describe(mesh, &name, landmark));
        }
    } else {
        for (name, landmark) in &mesh.landmarks {
            landmarks.push(describe(mesh, name, landmark));
        }
    }
    Ok(json!({"revision":revision,"landmarks":landmarks}))
}

pub(super) fn resolve(mesh: &Mesh, value: &Value) -> Result<[f64; 3], String> {
    let name = value.as_str().ok_or("landmark must be a name")?;
    let landmark = mesh
        .landmarks
        .get(name)
        .ok_or_else(|| format!("unknown landmark {name:?}"))?;
    landmark
        .position(mesh)
        .ok_or_else(|| format!("landmark {name:?} has missing bound vertices"))
}
