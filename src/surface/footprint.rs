use super::{BTreeMap, BTreeSet, Mesh, Value, json, move_vertices};

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Rectangle {
    side: String,
    center: [f64; 2],
    size: [f64; 2],
}

struct Patch {
    axis: usize,
    sign: f64,
    plane: [usize; 2],
    rect: Rectangle,
    vertices: BTreeSet<u64>,
}

fn patch(mesh: &Mesh, request: &Value) -> Result<Patch, String> {
    let id = request["object"]
        .as_u64()
        .ok_or("footprint requires object")?;
    let object = mesh.objects.get(&id).ok_or("unknown object")?;
    let rect: Rectangle = serde_json::from_value(request["footprint"].clone())
        .map_err(|_| "footprint requires side, center:[u,v] and size:[width,height]")?;
    let (axis, plane) = match rect.side.as_str() {
        "+X" | "-X" => (0, [1, 2]),
        "+Y" | "-Y" => (1, [0, 2]),
        "+Z" | "-Z" => (2, [0, 1]),
        _ => return Err("side must be +X, -X, +Y, -Y, +Z or -Z".into()),
    };
    if rect.size.iter().any(|n| *n <= 0.0) {
        return Err("footprint dimensions must be positive".into());
    }

    let sign = if rect.side.starts_with('-') {
        -1.0
    } else {
        1.0
    };
    let [min, max] =
        crate::construction::bounds_points(mesh, &object.vertices).ok_or("empty object")?;
    let mid = (min[axis] + max[axis]) * 0.5;
    let mut vertices = BTreeSet::new();
    for &vertex in &object.vertices {
        let p = mesh.vertices[&vertex];
        if (p[axis] - mid) * sign < 0.0 {
            continue;
        }
        if (0..2).all(|i| (p[plane[i]] - rect.center[i]).abs() <= rect.size[i] * 0.5) {
            vertices.insert(vertex);
        }
    }
    if vertices.is_empty() {
        return Err("footprint contains no vertices on the chosen side".into());
    }
    Ok(Patch {
        axis,
        sign,
        plane,
        rect,
        vertices,
    })
}

pub(crate) fn select_footprint(mesh: &Mesh, request: &Value) -> Result<BTreeSet<u64>, String> {
    if request.get("min").is_some() || request.get("max").is_some() {
        return Err("use footprint separately from min/max".into());
    }
    Ok(patch(mesh, request)?.vertices)
}

pub(super) fn recess(mesh: &mut Mesh, request: &Value) -> Result<Value, String> {
    for key in request.as_object().unwrap().keys() {
        if !matches!(
            key.as_str(),
            "command"
                | "object"
                | "footprint"
                | "depth"
                | "transition"
                | "revision"
                | "response"
                | "cli_request_id"
                | "suggestions"
        ) {
            return Err(format!("footprint cannot be combined with {key}"));
        }
    }
    let Patch {
        axis,
        sign,
        plane,
        rect,
        mut vertices,
    } = patch(mesh, request)?;
    let depth = request["depth"]
        .as_f64()
        .filter(|d| *d > 0.0)
        .ok_or("supply positive depth")?;
    let half = rect.size.map(|n| n * 0.5);
    let transition = super::number(request, "transition", 0.0, 0.0, half[0].min(half[1]))?;
    let mut links = BTreeMap::<u64, BTreeSet<u64>>::new();
    for face in mesh.faces.values() {
        for (&a, &b) in face.iter().zip(face.iter().cycle().skip(1)) {
            if vertices.contains(&a) || vertices.contains(&b) {
                links.entry(a).or_default().insert(b);
                links.entry(b).or_default().insert(a);
            }
        }
    }
    // Use the closest rows for the fitted rim. On a curved grid a row
    // can cross the requested edge partway along its length.
    let mut extra = BTreeSet::new();
    for (&id, neighbors) in &links {
        if vertices.contains(&id) {
            continue;
        }
        let p = mesh.vertices[&id];
        for other in neighbors {
            let q = mesh.vertices[other];
            let span = plane.map(|k| (p[k] - q[k]).abs());
            let i = usize::from(span[1] > span[0]);
            let k = plane[i];
            let gap = (p[k] - rect.center[i]).abs() - half[i];
            if gap > 0.0 && gap < span[i] * 0.5 && span[i] > (p[axis] - q[axis]).abs() {
                extra.insert(id);
            }
        }
    }
    if !extra.is_empty() {
        for face in mesh.faces.values() {
            for (&a, &b) in face.iter().zip(face.iter().cycle().skip(1)) {
                if extra.contains(&a) || extra.contains(&b) {
                    links.entry(a).or_default().insert(b);
                    links.entry(b).or_default().insert(a);
                }
            }
        }
        // A lone extension beyond a corner would create a spike.
        for &id in &extra {
            let count = links[&id]
                .iter()
                .filter(|v| vertices.contains(v) || extra.contains(v))
                .count();
            if count >= 2 {
                vertices.insert(id);
            }
        }
    }
    let mut pending = vec![*vertices.first().unwrap()];
    let mut seen = BTreeSet::new();
    let mut sides = BTreeSet::new();
    let mut offsets = Vec::new();
    let mut floor = 0;
    while let Some(id) = pending.pop() {
        if !seen.insert(id) {
            continue;
        }
        let p = mesh.vertices[&id];
        let mut delta = [0.0; 3];
        let mut rim = false;
        for &other in links.get(&id).ok_or("isolated footprint vertex")? {
            if vertices.contains(&other) {
                pending.push(other);
                continue;
            }
            let q = mesh.vertices[&other];
            // Fit each crossing edge to its dominant projected axis.
            let span = plane.map(|k| (q[k] - p[k]).abs());
            let i = usize::from(span[1] > span[0]);
            let k = plane[i];
            let distance = q[k] - rect.center[i];
            if distance.abs() <= half[i] {
                return Err(
                    "footprint wraps around the object or crosses an irregular grid".into(),
                );
            }
            sides.insert((i, distance > 0.0));
            delta[k] = rect.center[i] + distance.signum() * half[i] - p[k];
            rim = true;
        }
        if !rim {
            let margin = (0..2)
                .map(|i| half[i] - (p[plane[i]] - rect.center[i]).abs())
                .fold(f64::INFINITY, f64::min);
            let weight = if transition > 0.0 {
                (margin / transition).min(1.0)
            } else {
                1.0
            };
            delta[axis] = -sign * depth * weight;
            if weight == 1.0 {
                floor += 1;
            }
        }
        offsets.push(json!({"vertex":id,"delta":delta}));
    }
    if seen.len() != vertices.len() || sides.len() != 4 || floor == 0 {
        return Err(
            "need one connected patch with four supported sides and room for a floor".into(),
        );
    }
    let edit = json!({"object":request["object"],"offsets":offsets,"validate_faces":true});
    let mut result = move_vertices(mesh, &edit)?;
    result["floor_vertices"] = json!(floor);
    result["depth"] = json!(depth);
    result["size"] = json!(rect.size);
    Ok(result)
}
