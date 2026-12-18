use crate::{Mesh, diagnostics};
use serde_json::json;
use std::collections::BTreeSet;

/// Match equal-width rows without choosing their alignment or creating vertices.
pub(crate) fn row_quads<T>(
    width: usize,
    closed: bool,
    lower: impl Fn(usize) -> T,
    upper: impl Fn(usize) -> T,
) -> impl Iterator<Item = [T; 4]> {
    let spans = if closed {
        width
    } else {
        width.saturating_sub(1)
    };
    (0..spans).map(move |i| {
        let j = (i + 1) % width;
        [lower(i), lower(j), upper(j), upper(i)]
    })
}

pub(crate) fn strip(quads: &mut Vec<[usize; 4]>, a: &[usize], b: &[usize]) {
    debug_assert_eq!(a.len(), b.len());
    quads.extend(row_quads(a.len(), false, |i| a[i], |i| b[i]));
}

pub(crate) fn reduction(a: impl Fn(usize) -> usize, b: impl Fn(usize) -> usize) -> [[usize;4];3] {
    [
        [a(0), a(1), a(2), b(0)],
        [a(2), a(3), b(1), b(0)],
        [a(3), a(4), b(2), b(1)],
    ]
}

pub(crate) fn check(mesh: &Mesh, object: u64, stage: &str) -> Result<(), String> {
    let report = diagnostics::full_report(mesh, &json!({"object":object,"max_pairs":2000000}), 0)?;
    if report["complete"] != true || report["total"] != 0 {
        return Err(format!(
            "{stage} check failed near {}. Refine spacing or adjust guides",
            report["items"][0]
        ));
    }
    Ok(())
}

pub(crate) fn check_subdivision(mesh: &Mesh, object: u64) -> Result<(), String> {
    let mut scratch = mesh.clone();
    let preview = crate::subdivision::generate(
        &mut scratch,
        &json!({"source":object,"name":"Check","levels":1}),
    )?;
    let id = preview["object"]
        .as_u64()
        .ok_or("missing subdivision object")?;
    check(&scratch, id, "subdivision")
}

pub(crate) fn claim(
    mesh: &Mesh,
    faces: &BTreeSet<u64>,
    movable: &BTreeSet<u64>,
    current: Option<&str>,
) -> Result<(), String> {
    if let Some(name) = mesh.surfaces.conflict(faces, movable, current) {
        return Err(format!(
            "detach feature {name} with forget_surface before rebinding"
        ));
    }
    for (name, model) in &mesh.structures {
        if model.conflicts(faces, movable) {
            return Err(format!(
                "detach structure {name} with forget_structure before rebinding"
            ));
        }
    }
    Ok(())
}
