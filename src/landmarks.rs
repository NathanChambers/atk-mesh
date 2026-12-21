use crate::{Mesh, base64, comparison, projection::Camera, render::CaptureVisibility, vector};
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

    pub(crate) fn position(&self, mesh: &Mesh) -> Option<[f64; 3]> {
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

pub(super) fn binding_audit(before: &Mesh, after: &Mesh) -> Vec<Value> {
    let mut rows = Vec::new();
    let mut replacements = std::collections::BTreeMap::new();
    for landmark in before.landmarks.values() {
        let Landmark::Bound { vertices } = landmark else { continue };
        for id in vertices {
            if !after.vertices.contains_key(id) && let Some(point) = before.vertices.get(id) {
                replacements.entry(point.map(f64::to_bits)).or_insert_with(Vec::new);
            }
        }
    }
    if !replacements.is_empty() {
        for (id, point) in &after.vertices {
            if !before.vertices.contains_key(id) && let Some(ids) = replacements.get_mut(&point.map(f64::to_bits)) {
                ids.push(*id);
            }
        }
    }

    for (name, landmark) in &before.landmarks {
        let Landmark::Bound { vertices } = landmark else { continue };
        let current = after.landmarks.get(name);
        let mut row = json!({"name":name,"before":vertices});
        let Some(Landmark::Bound { vertices: next }) = current else {
            row["status"] = json!(if current.is_some() { "detached" } else { "removed" });
            rows.push(row);
            continue;
        };

        let mut missing = Vec::new();
        let mut ambiguous = false;
        for id in next {
            if after.vertices.contains_key(id) {
                continue;
            }
            let mut loss = json!({"vertex":id});
            if let Some(point) = before.vertices.get(id)
                && let Some(candidates) = replacements.get(&point.map(f64::to_bits))
            {
                ambiguous |= candidates.len() > 1;
                loss["coincident_candidates"] = json!(candidates.iter().take(8).collect::<Vec<_>>());
                loss["candidate_count"] = json!(candidates.len());
            }
            missing.push(loss);
        }
        let status = if ambiguous {
            "ambiguous"
        } else if !missing.is_empty() {
            "missing"
        } else if next != vertices {
            "rebound"
        } else {
            "retained"
        };
        row["status"] = json!(status);
        row["after"] = json!(next);
        row["missing"] = json!(missing);
        rows.push(row);
    }
    rows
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

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LandmarkPair {
    target: String,
    actual: String,
}

fn pairs(value: &Value) -> Result<Vec<LandmarkPair>, String> {
    let pairs: Vec<LandmarkPair> = serde_json::from_value(value.clone())
        .map_err(|_| "landmark_pairs must contain target and actual landmark names")?;
    if pairs.len() > 32 || pairs.iter().any(|pair| !valid_name(&pair.target) || !valid_name(&pair.actual)) {
        return Err("landmark_pairs accepts up to 32 pairs of valid names".into());
    }
    Ok(pairs)
}

pub(super) fn validate_pairs(value: &Value) -> Result<(), String> {
    pairs(value).map(|_| ())
}

pub(super) fn overlay(mesh: &Mesh, request: &Value, camera: &Camera, result: &mut Value) -> Result<(), String> {
    let Some(value) = request.get("landmark_pairs") else {
        return Ok(());
    };
    let pairs = pairs(value)?;
    if pairs.is_empty() {
        return Ok(());
    }

    let visibility = CaptureVisibility::parse(request, mesh)?;
    let encoded = result["png_base64"].as_str().ok_or("missing capture")?;
    let (width, height, mut pixels) = comparison::decode(&base64::decode(encoded)?)?;
    let projector = |point| camera.project(point).ok().map(|[x, y, _]| [x, y]);
    let mut report = Vec::with_capacity(pairs.len());
    for pair in pairs {
        let target = match mesh.landmarks.get(&pair.target) {
            Some(Landmark::Fixed { position }) => *position,
            _ => return Err(format!("landmark target {:?} must be a fixed landmark", pair.target)),
        };
        let mut missing = Vec::new();
        let (actual, status) = match mesh.landmarks.get(&pair.actual) {
            Some(bound @ Landmark::Bound { vertices }) => {
                missing.extend(vertices.iter().copied().filter(|id| !mesh.vertices.contains_key(id)));
                if !missing.is_empty() {
                    (None, "missing")
                } else if vertices.iter().any(|id| !visibility.includes_vertex(id)) {
                    (None, "hidden")
                } else {
                    (bound.position(mesh), "resolved")
                }
            }
            Some(Landmark::Fixed { .. }) => return Err(format!("landmark actual {:?} must be bound to vertices", pair.actual)),
            None => (None, "unbound"),
        };
        let target_pixel = projector(target);
        let actual_pixel = actual.and_then(projector);
        let world_delta = actual.map(|point| [point[0] - target[0], point[1] - target[1], point[2] - target[2]]);
        let pixel_delta = target_pixel.zip(actual_pixel).map(|(a, b)| [b[0] - a[0], b[1] - a[1]]);

        if let Some((a, b)) = target_pixel.zip(actual_pixel) {
            comparison::line(&mut pixels, width, a, b, [51, 51, 51]);
        }
        if let Some([x, y]) = target_pixel {
            comparison::line(&mut pixels, width, [x - 4.0, y], [x + 4.0, y], [0, 110, 114]);
            comparison::line(&mut pixels, width, [x, y - 4.0], [x, y + 4.0], [0, 110, 114]);
        }
        if let Some([x, y]) = actual_pixel {
            comparison::line(&mut pixels, width, [x - 2.0, y - 2.0], [x + 2.0, y + 2.0], [204, 75, 0]);
            comparison::line(&mut pixels, width, [x - 2.0, y + 2.0], [x + 2.0, y - 2.0], [204, 75, 0]);
        }

        report.push(json!({"target":pair.target,"actual":pair.actual,"status":status,"missing_vertices":missing,"target_pixel":target_pixel,"actual_pixel":actual_pixel,"world_delta":world_delta,"pixel_delta":pixel_delta}));
    }
    result["png_base64"] = json!(base64::encode(&comparison::encode(width, height, &pixels)?));
    result["landmark_pairs"] = json!(report);
    result.as_object_mut().unwrap().remove("svg");
    Ok(())
}
