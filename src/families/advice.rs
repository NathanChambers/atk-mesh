//! Public action help is derived from the same routes and schemas as execution.
use crate::{Mesh, construction, geometry, regions};
use serde_json::{Value, json};
use std::collections::BTreeSet;

pub(super) fn hint(native: &str) -> Option<&'static str> {
    Some(match native {
        "shape_section" => {
            "Bend selected stations with object, vertices (IDs), origin, normal (original axis), width_axis (bend direction), bend:{length,angle_degrees,roll_degrees}. For a sampled guide use path instead of angle_degrees inside bend. Path starts at origin. Positive angles turn toward width_axis."
        }
        "taper" => {
            "Select the vertices first. object is a guard, not a selector. Use uppercase axis X, Y or Z, center [x,y,z] and profile [[position,scale1,scale2], ...]. Positions increase relative to center along axis. Scale axes are Y/Z for X, Z/X for Y, X/Y for Z. Equal scales give a circular taper. Outside the profile interval nothing moves."
        }
        "sculpt_grab" => {
            "Use object and dabs:[{center:[x,y,z],radii:[rx,ry,rz],delta:[dx,dy,dz]}]. Use pick hit.position for center. Radii are positive world distances. Every shell in the ellipsoid can move."
        }
        "conform_surface" => {
            "Use object, reference (a frozen surface name) and max_move in world units. Omit faces for the whole object or use faces for a patch. Use pinned for fixed vertices. A vertex list does not define the fitting surface. Inspect both sides of thin layers."
        }
        "quad_strip" => {
            "For a rolled aperture, use sections:[base IDs,margin XYZ], roll:{axis,thickness,rows,max_move,sphere:{center,radius}} and preview constraints:{sphere:{center,radius},subdivide:true}. Use sections for equal rows mixing shared vertex IDs and new XYZ points. For mode append and object, use route transition with loops:[fine,coarse] (2:1) or route branch with loops:[trunk,outletA,outletB] (2:1:1). For free coordinates only, preview with compare_layouts:true to measure alternative layouts at the same face count. Resample the original curves if needed, never renumber occupied boundaries."
        }
        "bridge_loops" => {
            "Use object and loops:[first,second] from two pick boundary paths. Rings must be disjoint and equally sized. Check seam orientation before changing offset."
        }
        "subdivision_surface" => {
            "Use source and levels (1..6). Append creates a separate object. Inspect the new object in isolation to avoid reporting overlap with its source."
        }
        "preview_patch" | "reroute_edge_flow" => {
            "Select a disk with pick rect or polygon. Supply anchor_pixels in guide order and pass the returned faces, anchors and rows with object and guide. Review the perimeter and resolution before applying."
        }
        _ => return None,
    })
}

pub(super) fn context(mesh: &Mesh, r: &Value, revision: u64) -> Result<Value, String> {
    let object = r
        .get("object")
        .map(|id| {
            id.as_u64()
                .and_then(|n| mesh.objects.get(&n))
                .ok_or("unknown object")
        })
        .transpose()?;
    if r.get("vertices").is_some() && r.get("faces").is_some() {
        return Err("choose either vertices or faces to measure".into());
    }
    let ids: BTreeSet<u64> = if let Some(vertices) = r.get("vertices") {
        serde_json::from_value(vertices.clone()).map_err(|_| "vertices must be IDs")?
    } else if r.get("faces").is_some() {
        construction::vertices(mesh, &regions::selection(mesh, r)?)
    } else if r["region"] == "selection" {
        mesh.selection.clone()
    } else {
        object
            .ok_or("provide object, faces, vertices or region selection")?
            .vertices
            .clone()
    };
    if ids.is_empty()
        || ids.iter().any(|id| {
            !mesh.vertices.contains_key(id) || object.is_some_and(|o| !o.vertices.contains(id))
        })
    {
        return Err("empty, unknown or out-of-scope measurement vertices".into());
    }
    let [min, max] = construction::bounds_points(mesh, &ids).unwrap();
    let span: [f64; 3] = std::array::from_fn(|i| max[i] - min[i]);
    let midpoint: [f64; 3] = std::array::from_fn(|i| min[i] + span[i] * 0.5);
    let mut lengths = Vec::new();
    let mut incident = 0;
    for f in mesh.faces.values() {
        if f.iter().any(|id| ids.contains(id)) {
            incident += 1
        }
        for (&a, &b) in f.iter().zip(f.iter().cycle().skip(1)) {
            if ids.contains(&a) || ids.contains(&b) {
                lengths.push(geometry::length(geometry::sub(
                    mesh.vertices[&a],
                    mesh.vertices[&b],
                )))
            }
        }
    }
    lengths.sort_by(f64::total_cmp);
    let mut result = json!({"revision":revision,"vertices":ids.len(),"incident_faces":incident,"bounds":{"min":min,"max":max},"span":span,"bounds_center":midpoint,"median_incident_side":lengths.get(lengths.len()/2),"active_vertices":mesh.selection.len(),"active_in_scope":mesh.selection.intersection(&ids).count()});
    if r["family"] == "deform" && r["action"] == "taper" {
        let longest = span.iter().copied().fold(0., f64::max);
        let axes: Vec<_> = ["X", "Y", "Z"]
            .into_iter()
            .enumerate()
            .filter(|(i, _)| span[*i] == longest)
            .map(|(_, axis)| axis)
            .collect();
        result["longest_axes"] = json!(axes);
        result["selection_matches_scope"] = json!(ids == mesh.selection);
        result["note"] = json!(
            "Longest world bounds are a clue only. Confirm the intended axis and pivot. A nonzero center shifts the profile coordinates."
        );
    }
    if r["family"] == "fit" && r["action"] == "reference" {
        result["references"] = json!(mesh.surfaces.reference_names());
    }
    Ok(result)
}

fn affected(mesh: &Mesh, other: &Mesh) -> Value {
    let faces: BTreeSet<_> = mesh
        .faces
        .iter()
        .filter_map(|(&id, face)| {
            let changed = other.faces.get(&id) != Some(face)
                || face
                    .iter()
                    .any(|v| mesh.vertices.get(v) != other.vertices.get(v));
            changed.then_some(id)
        })
        .collect();
    if faces.is_empty() {
        return json!({"faces":0});
    }
    let ids = construction::vertices(mesh, &faces);
    let mut report =
        json!({"faces":faces.len(),"vertices":ids.len(),"bounds":construction::bounds(mesh,&ids)});
    match crate::surface_intent::preview_quality(mesh, &faces) {
        Ok(q) => {
            for key in [
                "quads",
                "aspect_p95",
                "angle_error_p95",
                "normal_jump_p95",
                "worst_face",
            ] {
                report[key] = q[key].clone()
            }
        }
        Err(err) => report["quality_unavailable"] = json!(err),
    }
    report
}

// Compare legal integer factorizations of the original face budget. Only the
// author knows the source curve, so never replace or interpolate its samples.
fn sampling(q: &Value) -> Option<Value> {
    let points: Vec<Vec<[f64; 3]>> = serde_json::from_value(q.get("sections")?.clone()).ok()?;
    let closed = q["closed"] == true;
    let rows = points.len().checked_sub(1)?;
    let cols = points.first()?.len().checked_sub(usize::from(!closed))?;
    if rows == 0 || cols == 0 {
        return None;
    }
    let width = points[0].len();
    let dist = |a, b| geometry::length(geometry::sub(a, b));
    let across = points
        .iter()
        .map(|row| {
            (0..cols)
                .map(|i| dist(row[i], row[(i + 1) % width]))
                .sum::<f64>()
        })
        .sum::<f64>()
        / points.len() as f64;
    let along = points
        .windows(2)
        .map(|pair| {
            pair[0]
                .iter()
                .zip(&pair[1])
                .map(|(&a, &b)| dist(a, b))
                .sum::<f64>()
        })
        .sum::<f64>()
        / width as f64;
    if !(across > 0. && along > 0.) {
        return None;
    }
    let budget = cols * rows;
    let ratio = |r: usize, c: usize| {
        let spacing = (across / c as f64) / (along / r as f64);
        spacing.max(1. / spacing)
    };
    let mut best = (rows, cols, ratio(rows, cols));
    for r in 1..=255 {
        if budget % r != 0 {
            continue;
        }
        let c = budget / r;
        let count = c + usize::from(!closed);
        if count > 4096 || (closed && count < 3) || (r + 1) * count > 16384 {
            continue;
        }
        let score = ratio(r, c);
        if score < best.2 {
            best = (r, c, score)
        }
    }
    Some(
        json!({"face_budget":budget,"current":{"rows":rows,"columns":cols,"spacing_ratio":ratio(rows,cols)},
 "suggested":{"rows":best.0,"columns":best.1,"section_count":best.0+1,"points_per_section":best.1+usize::from(!closed),"estimated_spacing_ratio":best.2},
 "basis":"Mean polyline lengths. Rows run between sections, columns within each section. Re-sample only if the source allows, then compare aspect, angle and silhouette. No geometry was resampled."}),
    )
}

pub(super) fn preview(before: &Mesh, after: &Mesh, q: &Value) -> Value {
    let mut result = json!({"scope":"Added, removed, rewired or moved-vertex incident faces on each side.","before":affected(before,after),"after":affected(after,before)});
    if q["command"] == "connect" && q["action"] == "strip" {
        if let Some(data) = sampling(q) {
            result["sampling"] = data
        }
    }
    result
}
