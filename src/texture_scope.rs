use crate::{Mesh, uv};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
pub(super) fn faces(mesh: &Mesh, request: &Value) -> Result<Vec<u64>, String> {
    let candidates = uv::faces(mesh, request)?;
    let Some(expand) = request.get("expand") else {
        if request.get("seed_face").is_some() {
            return Err("seed_face requires expand".into());
        }
        return Ok(candidates);
    };
    let island = match expand.as_str() {
        Some("uv_island") => true,
        Some("connected") => false,
        _ => return Err("expand must be uv_island or connected".into()),
    };
    let seed = request["seed_face"]
        .as_u64()
        .ok_or("expand requires seed_face")?;
    if !candidates.contains(&seed) || (island && !uv::complete(mesh, seed)) {
        return Err("seed_face must be in scope and have complete UVs for uv_island".into());
    }

    let mut edges = BTreeMap::<_, Vec<_>>::new();
    let mut face_edges = BTreeMap::new();
    for face in candidates {
        if island && !uv::complete(mesh, face) {
            continue;
        }
        let vertices = &mesh.faces[&face];
        let mut keys = Vec::new();
        for index in 0..vertices.len() {
            let a = vertices[index];
            let b = vertices[(index + 1) % vertices.len()];
            let key = (a.min(b), a.max(b));
            keys.push(key);
            edges.entry(key).or_default().push(face);
        }
        face_edges.insert(face, keys);
    }

    let mut selected = BTreeSet::from([seed]);
    let mut pending = vec![seed];
    while let Some(face) = pending.pop() {
        for &(a, b) in &face_edges[&face] {
            for &neighbor in &edges[&(a, b)] {
                if selected.contains(&neighbor) {
                    continue;
                }
                let continuous = !island
                    || [a, b].into_iter().all(|id| {
                        let first = mesh.uvs[&face][&id];
                        let second = mesh.uvs[&neighbor][&id];
                        (0..2).all(|axis| (first[axis] - second[axis]).abs() <= 1e-9)
                    });
                if continuous && selected.insert(neighbor) {
                    pending.push(neighbor);
                }
            }
        }
    }
    Ok(selected.into_iter().collect())
}

pub(super) fn query(mesh: &Mesh, request: &Value, revision: u64) -> Result<Value, String> {
    let faces = faces(mesh, request)?;
    let (offset, limit) = crate::responses::page(request)?;
    let total = faces.len();
    let items: Vec<_> = faces.into_iter().skip(offset).take(limit).collect();
    let next = offset.saturating_add(items.len());
    Ok(
        json!({"revision":revision,"faces":items,"total":total,"next_offset":(next < total).then_some(next)}),
    )
}
