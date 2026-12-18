use super::{Ids, Mesh, View};
use crate::{image_lasso::Lasso, patches, render};
use serde_json::{Value, json};
use std::collections::BTreeMap;

fn rectangle(q: &Value) -> Result<[f64; 4], String> {
    let r: [f64; 4] = serde_json::from_value(q["rect"].clone())
        .map_err(|_| "rect must be [left, top, right, bottom]")?;
    if r.iter().any(|v| !v.is_finite()) || r[0] > r[2] || r[1] > r[3] {
        return Err("invalid rectangle".into());
    }
    Ok(r)
}

pub(crate) fn rectangle_vertices(
    mesh: &Mesh,
    view: &View,
    q: &Value,
    object: Option<u64>,
) -> Result<Ids, String> {
    let [left, top, right, bottom] = rectangle(q)?;
    let through = q
        .get("through")
        .map_or(Some(false), Value::as_bool)
        .ok_or("through must be boolean")?;
    Ok(view
        .points
        .iter()
        .filter(|(id, p)| {
            p[0] >= left
                && p[0] <= right
                && p[1] >= top
                && p[1] <= bottom
                && object.is_none_or(|o| mesh.objects[&o].vertices.contains(id))
                && (through || crate::visible(**id, view, mesh))
        })
        .map(|(&id, _)| id)
        .collect())
}

pub(super) fn seed(
    mesh: &Mesh,
    view: &View,
    q: &Value,
    object: Option<u64>,
) -> Result<(Ids, Ids), String> {
    let mut request = q.clone();
    if q.get("rect").is_some() {
        let [l, t, r, b] = rectangle(q)?;
        if l < 0. || t < 0. || r > view.camera.width as f64 || b > view.camera.height as f64 {
            return Err("rect must be inside the original capture".into());
        }
        if q["target"] == "vertex" {
            if q.get("min_pixels").is_some() || q.get("min_coverage").is_some() {
                return Err("coverage thresholds require face selection".into());
            }
            let ids = rectangle_vertices(mesh, view, q, object)?;
            if ids.is_empty() {
                return Err("no vertices inside rectangle; enlarge it or change the camera".into());
            }
            return Ok((ids, Ids::new()));
        }
        request["polygon"] = json!([[l, t], [r, t], [r, b], [l, b]]);
    }
    if q.get("target").is_some() && q["target"] != "face" {
        return Err("use target face for a lasso or rect, or vertex with rect".into());
    }
    if q.get("through").is_some() {
        return Err("through is only available for a vertex rectangle".into());
    }
    let lasso = Lasso::parse(mesh, &request, view.camera.width, view.camera.height)?;
    let faces = render::lasso_faces(mesh, view, &lasso)?;
    if faces.is_empty() {
        return Err(
            "no visible faces met coverage thresholds; enlarge the area or reduce min_coverage"
                .into(),
        );
    }
    let vertices = faces
        .iter()
        .flat_map(|id| mesh.faces[id].iter().copied())
        .collect();
    Ok((vertices, faces))
}

// Only suggest a resolution for a regular quad disk with opposite side midpoints.
fn grid_rows(mesh: &Mesh, faces: &Ids, rim: &[u64], start: usize) -> Option<usize> {
    let mut counts = BTreeMap::new();
    for id in faces {
        let face = &mesh.faces[id];
        if face.len() != 4 {
            return None;
        }
        for &v in face {
            *counts.entry(v).or_insert(0) += 1;
        }
    }
    let n = rim.len();
    let mut corners = Vec::new();
    for offset in 0..n {
        match counts.remove(&rim[(start + offset) % n])? {
            1 => corners.push(offset),
            2 => {}
            _ => return None,
        }
    }
    let &[a, b, c, d] = corners.as_slice() else {
        return None;
    };
    if a == 0
        || d != n - a
        || c != n / 2 + a
        || b != n / 2 - a
        || b - a < 2
        || counts.values().any(|&n| n != 4)
    {
        return None;
    }
    let rows = 2 * a;
    (rows * (b - a) == faces.len()).then_some(rows)
}

pub(super) fn anchors(
    mesh: &Mesh,
    view: &View,
    faces: &Ids,
    pixels: &Value,
    radius: f64,
) -> Result<Value, String> {
    let points: [[f64; 2]; 2] = serde_json::from_value(pixels.clone())
        .map_err(|_| "anchor_pixels needs two [x,y] points in guide order")?;
    if faces.is_empty() {
        return Err("anchor_pixels requires a face selection".into());
    }
    let rim = patches::boundary(faces.iter().map(|id| &mesh.faces[id]))?;
    let mut indices = [0; 2];
    for (slot, [x, y]) in points.into_iter().enumerate() {
        if x < 0. || y < 0. || x >= view.camera.width as f64 || y >= view.camera.height as f64 {
            return Err("anchor outside capture".into());
        }
        let mut choices = Vec::new();
        for (i, id) in rim.iter().enumerate() {
            let Some(p) = view.points.get(id) else {
                continue;
            };
            let distance = (p[0] - x).hypot(p[1] - y);
            if distance <= radius
                && p[0] >= 0.
                && p[1] >= 0.
                && p[0] < view.camera.width as f64
                && p[1] < view.camera.height as f64
                && crate::visible(*id, view, mesh)
            {
                choices.push((distance, i))
            }
        }
        choices.sort_by(|a, b| a.0.total_cmp(&b.0));
        let &(best, i) = choices
            .first()
            .ok_or("no visible patch perimeter near anchor; adjust anchor_pixels or radius_px")?;
        if choices.get(1).is_some_and(|(d, _)| d - best < 1.) {
            return Err(
                "ambiguous anchor; zoom in or move the point closer to one perimeter vertex".into(),
            );
        }
        indices[slot] = i;
    }
    if rim.len() % 2 != 0 || indices[0].abs_diff(indices[1]) != rim.len() / 2 {
        return Err(
            "choose two opposite vertices on the selected perimeter, in guide order".into(),
        );
    }
    let mut args = json!({"anchors":indices.map(|i|rim[i])});
    if let Some(rows) = grid_rows(mesh, faces, &rim, indices[0]) {
        args["rows"] = json!(rows)
    }
    Ok(args)
}
