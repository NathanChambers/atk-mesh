use crate::{Mesh, diagnostics, geometry::*, patches, vector};
use serde_json::{Value, json};
use std::collections::BTreeSet;

type Point = [f64; 3];

fn sample_row(mut path: Vec<Point>, segments: usize, closed: bool) -> Result<Vec<Value>, String> {
    if closed {
        path.push(path[0]);
    }
    let mut lengths = vec![0.0];
    for pair in path.windows(2) {
        lengths.push(lengths.last().unwrap() + length(sub(pair[1], pair[0])));
    }
    let total = *lengths.last().unwrap();
    if !total.is_finite() || total <= 0.0 {
        return Err("guide must have positive finite length".into());
    }
    let mut row = Vec::new();
    for i in 0..segments + usize::from(!closed) {
        if i == segments {
            row.push(json!(path.last().unwrap()));
            break;
        }
        let distance = total * (i as f64 / segments as f64);
        let end = lengths
            .partition_point(|value| *value <= distance)
            .min(path.len() - 1);
        let fraction = (distance - lengths[end - 1]) / (lengths[end] - lengths[end - 1]);
        row.push(json!(lerp(path[end - 1], path[end], fraction)));
    }
    Ok(row)
}

fn position(mesh: &Mesh, entry: &Value) -> Result<Point, String> {
    if let Some(id) = entry.as_u64() {
        return mesh
            .vertices
            .get(&id)
            .copied()
            .ok_or_else(|| format!("unknown boundary vertex {id}"));
    }
    vector(entry)
}

fn project(mesh: &Mesh, target: u64, points: &mut [Value]) -> Result<(), String> {
    let object = mesh.objects.get(&target).ok_or("unknown snap_object")?;
    let faces = mesh
        .faces
        .iter()
        .filter(|(_, f)| object.vertices.contains(&f[0]))
        .map(|(id, _)| *id)
        .collect();
    let triangles = diagnostics::triangles(mesh, &faces)?;
    let queries = points.iter().filter(|v| !v.is_u64()).count();
    if triangles.is_empty() || queries.saturating_mul(triangles.len()) > 32_000_000 {
        return Err(
            "snap_object needs triangles within the 32 million point/triangle comparison budget"
                .into(),
        );
    }
    for entry in points.iter_mut().filter(|v| !v.is_u64()) {
        let p = vector(entry)?;
        let nearest = triangles
            .iter()
            .map(|tri| closest_triangle(p, tri.points))
            .min_by(|a, b| {
                let da = sub(*a, p);
                let db = sub(*b, p);
                dot(da, da).total_cmp(&dot(db, db))
            })
            .unwrap();
        *entry = json!(nearest);
    }
    Ok(())
}

pub(super) fn build(mesh: &mut Mesh, request: &Value) -> Result<Value, String> {
    for key in [
        "sections",
        "contours",
        "loops",
        "interpolation",
        "side_faces",
        "side_diagonal",
        "cap_start",
        "cap_end",
    ] {
        if request.get(key).is_some() {
            return Err(format!("guide strip cannot be combined with {key}"));
        }
    }
    let guides: &[Value] = request["guides"]
        .as_array()
        .filter(|v| v.len() == 2)
        .ok_or("guides needs two named guides or a guide and an existing row")?;
    let segments: [usize; 2] = if let Some(n) = request["segments"].as_u64() {
        [usize::try_from(n).map_err(|_| "invalid segments")?; 2]
    } else {
        serde_json::from_value(request["segments"].clone())
            .map_err(|_| "segments must be a count or a pair of counts")?
    };
    let guide_name = guides
        .iter()
        .find_map(Value::as_str)
        .ok_or("at least one row must name a form guide")?;
    let closed = mesh
        .form_guides
        .get(guide_name)
        .ok_or("unknown form guide")?
        .closed;
    if request
        .get("closed")
        .is_some_and(|v| v.as_bool() != Some(closed))
    {
        return Err("closed must match the form guide".into());
    }
    let mut rows = Vec::new();
    for (guide, n) in guides.iter().zip(segments) {
        let min_segments = if closed { 3 } else { 1 };
        if !(min_segments..=4096 - usize::from(!closed)).contains(&n) {
            return Err("guide row count outside supported range".into());
        }
        if let Some(name) = guide.as_str() {
            let guide = mesh
                .form_guides
                .get(name)
                .ok_or_else(|| format!("unknown guide {name}"))?;
            if guide.closed != closed {
                return Err("guide closure must match".into());
            }
            rows.push(sample_row(guide.samples(), n, closed)?);
        } else {
            let ids = guide
                .as_array()
                .filter(|ids| {
                    ids.len() == n + usize::from(!closed) && ids.iter().all(Value::is_u64)
                })
                .ok_or("boundary row must contain matching existing vertex IDs")?;
            let object = request["object"]
                .as_u64()
                .filter(|id| mesh.objects.contains_key(id))
                .ok_or("a shared row needs an existing destination object")?;
            let edges = crate::surface_ops::edges(mesh, Some(object));
            for i in 0..n {
                let a = ids[i].as_u64().unwrap();
                let b = ids[(i + 1) % ids.len()].as_u64().unwrap();
                if !edges
                    .get(&(a.min(b), a.max(b)))
                    .is_some_and(|faces| faces.len() == 1)
                {
                    return Err("shared row must follow consecutive boundary edges".into());
                }
            }
            rows.push(ids.clone());
        }
    }
    let starts: Vec<usize> =
        serde_json::from_value(request.get("reductions").cloned().unwrap_or(json!([])))
            .map_err(|_| "reductions must contain dense-row span indices")?;
    let reductions: BTreeSet<_> = starts.iter().copied().collect();
    let reverse = segments[0] < segments[1];
    let dense = usize::from(reverse);
    let fine = segments[dense];
    let coarse = segments[1 - dense];
    if starts.len() != reductions.len()
        || fine - coarse != 2 * reductions.len()
        || starts.iter().any(|&i| i > fine.saturating_sub(3))
        || reductions
            .iter()
            .zip(reductions.iter().skip(1))
            .any(|(a, b)| b - a < 3)
    {
        return Err(
            "specify one disjoint three-span reduction for each two excess dense spans".into(),
        );
    }
    let mut points: Vec<Value> = rows.iter().flatten().cloned().collect();
    let offsets = [0, rows[0].len()];
    let id = |row: usize, i: usize| offsets[row] + i % rows[row].len();
    let mut polygons = Vec::new();
    if reductions.is_empty() {
        for i in 0..fine {
            polygons.push(vec![id(0, i), id(0, i + 1), id(1, i + 1), id(1, i)]);
        }
    } else {
        let middle = points.len();
        let mid = |i: usize| middle + i % rows[dense].len();
        let mut i = 0;
        for j in 0..coarse {
            let span = if reductions.contains(&i) { 3 } else { 1 };
            let a = id(1 - dense, j);
            let b = id(1 - dense, j + 1);
            for k in 0..span {
                let outer = lerp(
                    position(mesh, &points[a])?,
                    position(mesh, &points[b])?,
                    k as f64 / span as f64,
                );
                // Pull the third sample inward so the redirect quad has four distinct turns.
                let weight = if k == 2 { 0.32 } else { 0.5 };
                points.push(json!(lerp(
                    position(mesh, &points[id(dense, i + k)])?,
                    outer,
                    weight
                )));
                polygons.push(vec![
                    id(dense, i + k),
                    id(dense, i + k + 1),
                    mid(i + k + 1),
                    mid(i + k),
                ]);
            }
            polygons.push(vec![mid(i), mid(i + 1), b, a]);
            if span == 3 {
                polygons.push(vec![mid(i + 1), mid(i + 2), mid(i + 3), b]);
            }
            i += span;
        }
        if !closed {
            points.push(json!(lerp(
                position(mesh, &points[id(dense, fine)])?,
                position(mesh, &points[id(1 - dense, coarse)])?,
                0.5
            )));
        }
        if reverse {
            for face in &mut polygons {
                face.reverse();
            }
        }
    }
    if let Some(target) = request.get("snap_object") {
        project(
            mesh,
            target.as_u64().ok_or("snap_object must be an object ID")?,
            &mut points,
        )?;
    }
    let mut surface = request.clone();
    surface["points"] = json!(points);
    surface["polygons"] = json!(polygons);
    let mut result = patches::add_surface(mesh, &surface)?;
    let vertices = result["vertices"].as_array().unwrap();
    result["rings"] = json!([
        &vertices[..offsets[1]],
        &vertices[offsets[1]..offsets[1] + rows[1].len()]
    ]);
    result["closed"] = json!(closed);
    Ok(result)
}
