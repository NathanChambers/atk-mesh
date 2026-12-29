use super::{Mesh, Point, Result, axis, number};
use crate::{diagnostics, geometry::segment_triangle};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

fn offset(vertex: u64, axis: usize, distance: f64) -> Value {
    let mut delta = [0.; 3];
    delta[axis] = distance;
    json!({"vertex":vertex,"delta":delta})
}

// The two projected coordinates follow cyclic order, e.g. X,Y for displacement along Z.
pub(super) fn fold(mesh: &Mesh, ids: &[u64], args: &[&str]) -> Result<Vec<Value>> {
    let [direction, x, y, u, v, width, height] = args else {
        return Err("fold PATH AXIS X0 Y0 X1 Y1 WIDTH HEIGHT".into());
    };
    let a = axis(direction)?;
    let (x, y) = (number(x)?, number(y)?);
    let (dx, dy) = (number(u)? - x, number(v)? - y);
    let (w, h) = (number(width)?, number(height)?);
    let len = dx.hypot(dy);
    if len <= 0. || w <= 0. || !len.is_finite() {
        return Err("fold needs a nonzero segment and positive width".into());
    }
    let mut offsets = Vec::new();
    for &id in ids {
        let p = mesh.vertices[&id];
        let (s, t) = (p[(a + 1) % 3] - x, p[(a + 2) % 3] - y);
        let along = (s * dx + t * dy) / (len * len);
        let across = (s * dy - t * dx) / (w * len);
        if (0.0..1.0).contains(&along) && across.abs() < 4. {
            let r = across * across;
            let taper = (std::f64::consts::PI * along).sin().powi(2);
            offsets.push(offset(id, a, h * taper * (1. - r) * (-0.5 * r).exp()));
        }
    }
    if offsets.is_empty() {
        return Err("fold misses selection".into());
    }
    Ok(offsets)
}

// Jacobi iterations over real edges. Neighbours outside the selection remain pinned.
pub(super) fn tension(mesh: &Mesh, ids: &[u64], args: &[&str]) -> Result<Vec<Value>> {
    let [direction, strength, passes] = args else {
        return Err("tension PATH AXIS STRENGTH PASSES".into());
    };
    let a = axis(direction)?;
    let strength = number(strength)?;
    let passes = passes.parse::<usize>()?;
    if !(0. < strength && strength <= 1.) || !(1..=64).contains(&passes) {
        return Err("expected strength in (0,1] and 1..64 passes".into());
    }
    let mut edges: BTreeMap<_, BTreeSet<u64>> = ids.iter().map(|&i| (i, BTreeSet::new())).collect();
    for ring in mesh.faces.values() {
        for (&i, &j) in ring.iter().zip(ring.iter().cycle().skip(1)) {
            if let Some(row) = edges.get_mut(&i) {
                row.insert(j);
            }
            if let Some(row) = edges.get_mut(&j) {
                row.insert(i);
            }
        }
    }
    let mut values: BTreeMap<_, _> = ids.iter().map(|&i| (i, mesh.vertices[&i][a])).collect();
    for _ in 0..passes {
        let mut next = values.clone();
        for (&i, row) in &edges {
            if row.is_empty() {
                continue;
            }
            let avg = row
                .iter()
                .map(|j| values.get(j).copied().unwrap_or(mesh.vertices[j][a]))
                .sum::<f64>()
                / row.len() as f64;
            next.insert(i, values[&i] + strength * (avg - values[&i]));
        }
        values = next;
    }
    Ok(values
        .into_iter()
        .map(|(i, v)| offset(i, a, v - mesh.vertices[&i][a]))
        .collect())
}

// Translate each column from a common datum so a layered strip keeps its thickness.
pub(super) fn conform(mesh: &Mesh, object: u64, ids: &[u64], args: &[&str]) -> Result<Vec<Value>> {
    let [target, direction, datum, gap] = args else {
        return Err("conform PATH objects/ID AXIS DATUM GAP".into());
    };
    let target = target
        .strip_prefix("objects/")
        .ok_or("expected objects/ID")?
        .parse::<u64>()?;
    if target == object {
        return Err("choose a separate target".into());
    }
    let members = &mesh.objects.get(&target).ok_or("unknown target")?.vertices;
    let faces = mesh
        .faces
        .iter()
        .filter_map(|(&id, f)| members.contains(&f[0]).then_some(id))
        .collect();
    let tris = diagnostics::triangles(mesh, &faces)?;
    let a = axis(direction.trim_start_matches('-'))?;
    let sign = if direction.starts_with('-') { -1. } else { 1. };
    let datum = number(datum)?;
    let gap = number(gap)?;
    let low = tris.iter().map(|t| t.min[a]).fold(f64::INFINITY, f64::min);
    let high = tris
        .iter()
        .map(|t| t.max[a])
        .fold(f64::NEG_INFINITY, f64::max);
    let mut offsets = Vec::new();
    for &id in ids {
        let mut start: Point = mesh.vertices[&id];
        let mut end = start;
        start[a] = low - 1.;
        end[a] = high + 1.;
        let hit = tris
            .iter()
            .filter(|t| (0..3).all(|k| k == a || (start[k] >= t.min[k] && start[k] <= t.max[k])))
            .filter_map(|t| segment_triangle(start, end, t.points, 1e-10))
            .map(|p| sign * p[a])
            .max_by(f64::total_cmp)
            .ok_or_else(|| format!("vertex {id} misses target"))?;
        offsets.push(offset(id, a, sign * (hit + gap) - datum));
    }
    Ok(offsets)
}
