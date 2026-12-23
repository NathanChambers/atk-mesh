use crate::{Mesh, construction, geometry::{cross, dot, sub}, normals, objects, topology, vector};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

type PatchLayout = (Vec<[f64; 3]>, Vec<Vec<usize>>);
mod opening;
mod ridges;
pub(crate) use ridges::fit_sheet;

pub(super) fn boundary<'a>(faces: impl IntoIterator<Item = &'a Vec<u64>>) -> Result<Vec<u64>, String> {
    let mut edges = BTreeMap::<_, Vec<_>>::new();
    let mut vertices = BTreeSet::new();
    let mut neighbors = Vec::<Vec<usize>>::new();
    for (index, face) in faces.into_iter().enumerate() {
        neighbors.push(vec![]);
        vertices.extend(face.iter().copied());
        for (i, &a) in face.iter().enumerate() {
            let b = face[(i + 1) % face.len()];
            edges
                .entry((a.min(b), a.max(b)))
                .or_default()
                .push((a, b, index));
        }
    }

    let mut next = BTreeMap::new();
    for uses in edges.values() {
        match uses.as_slice() {
            [(a, b, _)] => {
                if next.insert(*a, *b).is_some() {
                    return Err("patch boundary branches".into());
                }
            }
            [(a, b, first), (c, d, second)] if a == d && b == c => {
                neighbors[*first].push(*second);
                neighbors[*second].push(*first);
            }
            _ => {
                return Err("patch edges must have consistent winding and at most two faces".into());
            }
        }
    }
    let start = *next
        .keys()
        .next()
        .ok_or("patch requires an open perimeter")?;
    let mut ordered = vec![start];
    let mut cursor = next[&start];
    while cursor != start {
        if ordered.len() == next.len() {
            return Err("patch perimeter does not form a simple loop".into());
        }
        ordered.push(cursor);
        cursor = *next.get(&cursor).ok_or("patch perimeter is open")?;
    }
    if ordered.len() != next.len() || vertices.len() + neighbors.len() != edges.len() + 1 {
        return Err("patch must be a disk with exactly one boundary".into());
    }

    let mut visited = BTreeSet::new();
    let mut pending = vec![0];
    while let Some(index) = pending.pop() {
        if visited.insert(index) {
            pending.extend(neighbors[index].iter().copied());
        }
    }
    if visited.len() != neighbors.len() {
        return Err("patch faces must be connected by edges".into());
    }
    Ok(ordered)
}

pub(super) fn source(mesh: &Mesh, request: &Value) -> Result<(u64, BTreeSet<u64>, Vec<u64>), String> {
    let object = crate::surface_ops::object(mesh, request)?;
    let faces = crate::regions::selection(mesh, request)?;
    let perimeter = boundary(faces.iter().map(|id| &mesh.faces[id]))?;
    Ok((object, faces, perimeter))
}

pub(super) fn inspect(mesh: &Mesh, request: &Value, revision: u64) -> Result<Value, String> {
    let (object, faces, perimeter) = source(mesh, request)?;
    let positions: Vec<_> = perimeter.iter().map(|id| mesh.vertices[id]).collect();
    Ok(
        json!({"revision":revision,"object":object,"faces":faces,"boundary":perimeter,"boundary_positions":positions}),
    )
}

pub(super) fn add_surface(mesh: &mut Mesh, request: &Value) -> Result<Value, String> {
    if request.get("flow").is_some() {
        return crate::structure::add_flow(mesh, request);
    }
    write_surface(mesh, request, |index| format!("polygon {index}"))
}

pub(crate) fn write_surface(mesh: &mut Mesh, request: &Value, location: impl Fn(usize) -> String) -> Result<Value, String> {
    let points = request["points"].as_array().filter(|points| (3..=16384).contains(&points.len()))
        .ok_or("points must contain 3..16384 positions or existing vertex IDs")?;
    let polygons: Vec<Vec<usize>> = serde_json::from_value(request["polygons"].clone())
        .map_err(|_| "polygons must contain zero-based point indices")?;
    if polygons.is_empty() || polygons.len() > 16384 {
        return Err("surface requires 1..16384 polygons".into());
    }
    let existing = request.get("object").is_some();
    if existing && request["mode"] != "append" {
        return Err("adding a surface to an existing object requires mode: append".into());
    }

    let object = objects::destination_object(mesh, request)?;
    let mut vertices = Vec::with_capacity(points.len());
    let mut created_vertices = Vec::new();
    let mut unique = BTreeSet::new();
    for point in points {
        let vertex = if let Some(id) = point.as_u64() {
            if !mesh.objects[&object].vertices.contains(&id) {
                return Err(format!("vertex {id} must belong to the destination object"));
            }
            id
        } else {
            let id = mesh.add_vertex(vector(point)?)?;
            created_vertices.push(id);
            id
        };
        if !unique.insert(vertex) {
            return Err(format!("vertex {vertex} appears more than once in points"));
        }
        vertices.push(vertex);
    }

    let mut created_faces = Vec::with_capacity(polygons.len());
    let mut used = BTreeSet::new();
    let mut triangles = 0;
    for (index, polygon) in polygons.into_iter().enumerate() {
        if !(3..=4).contains(&polygon.len()) {
            return Err(format!("polygon {index} must have three or four corners"));
        }
        let face: Vec<_> = polygon.into_iter().map(|corner| {
            vertices.get(corner).copied().ok_or_else(|| format!("polygon {index} point index {corner} is out of range"))
        }).collect::<Result<_, _>>()?;
        validate_surface_face(mesh, &face).map_err(|why| format!("{} {why}", location(index)))?;
        used.extend(face.iter().copied());
        triangles += face.len() - 2;
        created_faces.push(mesh.add_face(face)?);
    }
    if used.len() != vertices.len() {
        return Err("every surface point must be used by at least one polygon".into());
    }

    mesh.objects.get_mut(&object).unwrap().vertices.extend(created_vertices.iter().copied());
    mesh.selection = created_vertices.iter().copied().collect();
    topology::validate_topology(mesh)?;
    Ok(json!({"object":object,"vertices":vertices,"created_vertices":created_vertices,"created_faces":created_faces,"triangle_count":triangles}))
}

pub(super) fn validate_surface_face(mesh: &Mesh, face: &[u64]) -> Result<(), String> {
    let normal = normals::face(mesh, face);
    for i in 0..face.len() {
        let a = mesh.vertices[&face[i]];
        let b = mesh.vertices[&face[(i + 1) % face.len()]];
        let c = mesh.vertices[&face[(i + 2) % face.len()]];
        let turn = dot(cross(sub(b, a), sub(c, b)), normal);
        if !turn.is_finite() || turn <= 0.0 {
            return Err("must have distinct corners and be convex in projection".into());
        }
    }
    Ok(())
}

pub(super) fn named_boundary(mesh: &Mesh, name: &str) -> Result<Vec<u64>, String> {
    let id = construction::named(mesh, name)?;
    boundary(
        mesh.components[&id]
            .faces
            .iter()
            .filter_map(|face| mesh.faces.get(face)),
    )
}

fn grid(mesh: &Mesh, perimeter: &[u64], request: &Value) -> Result<PatchLayout, String> {
    let corners: [u64; 4] = serde_json::from_value(request["grid_corners"].clone())
        .map_err(|_| "grid_corners must contain four boundary vertex IDs")?;
    let mut indices = [0; 4];
    for (index, vertex) in corners.iter().enumerate() {
        indices[index] = perimeter
            .iter()
            .position(|id| id == vertex)
            .ok_or("grid corners must belong to the patch boundary")?;
    }
    let size = perimeter.len();
    let spans: [usize; 4] =
        std::array::from_fn(|i| (indices[(i + 1) % 4] + size - indices[i]) % size);
    let [columns, rows, opposite_columns, opposite_rows] = spans;
    if spans.contains(&0) || spans.iter().sum::<usize>() != size {
        return Err("grid corners must be distinct and follow boundary winding".into());
    }
    if columns != opposite_columns || rows != opposite_rows {
        return Err("opposing grid sides must have matching edge counts".into());
    }
    let faces_per_cell = match request.get("grid_faces").map(Value::as_str) {
        None | Some(Some("quads")) => 1,
        Some(Some("triangles")) => 2,
        _ => return Err("grid_faces must be quads or triangles".into()),
    };
    if columns.saturating_mul(rows).saturating_mul(faces_per_cell) > 4096 {
        return Err("grid exceeds the patch face budget (4096)".into());
    }

    let interior_count = (columns - 1) * (rows - 1);
    let supplied_interior: Option<Vec<[f64; 3]>> = request
        .get("grid_interior")
        .map(|value| serde_json::from_value(value.clone()))
        .transpose()
        .map_err(|_| "grid_interior must be an array of 3D points")?;
    if supplied_interior.as_ref().is_some_and(|points| points.len() != interior_count) {
        return Err(format!("grid_interior requires {interior_count} points in row-major order"));
    }

    let at = |corner: usize, step: usize| (indices[corner] + step) % size;
    let point = |index: usize| mesh.vertices[&perimeter[index]];
    let corners = indices.map(point);
    let mut interior = Vec::new();
    let mut lattice = vec![vec![0; columns + 1]; rows + 1];
    for (row, column_indices) in lattice.iter_mut().enumerate() {
        for (column, index) in column_indices.iter_mut().enumerate() {
            *index = match (row, column) {
                (0, _) => at(0, column),
                (r, _) if r == rows => at(2, columns - column),
                (_, 0) => at(3, rows - row),
                (_, c) if c == columns => at(1, row),
                _ => {
                    let index = size + interior.len();
                    let position = if let Some(points) = &supplied_interior {
                        points[interior.len()]
                    } else {
                        let u = column as f64 / columns as f64;
                        let v = row as f64 / rows as f64;
                        let bottom = point(at(0, column));
                        let right = point(at(1, row));
                        let top = point(at(2, columns - column));
                        let left = point(at(3, rows - row));
                        std::array::from_fn(|axis| {
                            let corner_blend = (1.0 - u)
                                * ((1.0 - v) * corners[0][axis] + v * corners[3][axis])
                                + u * ((1.0 - v) * corners[1][axis] + v * corners[2][axis]);
                            (1.0 - u) * left[axis]
                                + u * right[axis]
                                + (1.0 - v) * bottom[axis]
                                + v * top[axis]
                                - corner_blend
                        })
                    };
                    interior.push(position);
                    index
                }
            };
        }
    }
    let mut polygons = Vec::new();
    for pair in lattice.windows(2) {
        for column in 0..columns {
            let [a, b, c, d] = [
                pair[0][column],
                pair[0][column + 1],
                pair[1][column + 1],
                pair[1][column],
            ];
            if faces_per_cell == 2 {
                polygons.push(vec![a, b, c]);
                polygons.push(vec![a, c, d]);
            } else {
                polygons.push(vec![a, b, c, d]);
            }
        }
    }
    Ok((interior, polygons))
}


#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PanelInset {
    polygon: usize,
    margin: f64,
    depth: f64,
}

fn apply_panel_insets(
    mesh: &Mesh,
    perimeter: &[u64],
    mut interior: Vec<[f64; 3]>,
    polygons: Vec<Vec<usize>>,
    request: &Value,
) -> Result<(PatchLayout, Vec<Vec<usize>>, Vec<usize>), String> {
    let Some(value) = request.get("panel_insets") else {
        return Ok(((interior, polygons), Vec::new(), Vec::new()));
    };
    let specs: Vec<PanelInset> = serde_json::from_value(value.clone())
        .map_err(|_| "panel_insets needs polygon, margin and depth for each inset")?;
    if specs.is_empty() || specs.len() > 128 {
        return Err("panel_insets needs 1..128 entries".into());
    }
    let mut by_polygon = BTreeMap::new();
    for spec in specs {
        if spec.polygon >= polygons.len() || polygons[spec.polygon].len() != 4
            || !(0.0..0.5).contains(&spec.margin) || spec.margin == 0.0
            || !spec.depth.is_finite() || spec.depth <= 0.0
        {
            return Err("each panel inset requires a quad index, 0 < margin < 0.5 and positive depth".into());
        }
        if by_polygon.insert(spec.polygon, spec).is_some() {
            return Err("duplicate panel inset polygon".into());
        }
    }
    let positions: Vec<_> = perimeter.iter().map(|id| mesh.vertices[id])
        .chain(interior.iter().copied()).collect();
    let mut result = Vec::new();
    let mut recess_polygons = Vec::new();
    let mut skin_polygons = Vec::new();
    for (index, poly) in polygons.into_iter().enumerate() {
        let Some(spec) = by_polygon.remove(&index) else {
            skin_polygons.push(result.len());
            result.push(poly);
            continue;
        };
        let mut p = [[0.0; 3]; 4];
        for (i, corner) in poly.iter().enumerate() {
            p[i] = *positions.get(*corner).ok_or("inset corner index is out of range")?;
        }
        let normal = normals::unit(cross(sub(p[1], p[0]), sub(p[2], p[0])));
        let size = (0..4).map(|i| {
            let v = sub(p[i], p[(i + 1) % 4]); dot(v, v).sqrt()
        }).fold(0.0, f64::max);
        if dot(normal, normal) < 0.5
            || dot(sub(p[3], p[0]), normal).abs() > size * 1e-7
            || (0..4).any(|i| dot(cross(sub(p[(i+1)%4],p[i]),
                sub(p[(i+2)%4],p[(i+1)%4])), normal) <= 0.0)
        {
            return Err("panel inset requires a convex planar quad".into());
        }
        let center: [f64; 3] = std::array::from_fn(|i| p.iter().map(|v| v[i]).sum::<f64>()/4.0);
        let first = perimeter.len() + interior.len();
        let lip: [[f64; 3]; 4] = p.map(|v| std::array::from_fn(|i| v[i] + 2.0 * spec.margin * (center[i] - v[i])));
        interior.extend(lip);
        interior.extend(lip.map(|v| std::array::from_fn(|i| v[i] - spec.depth * normal[i])));
        for (ring, raised) in [(0, true), (1, false)] {
            for i in 0..4 {
                let j = (i+1)%4;
                let face = if ring == 0 {vec![poly[i],poly[j],first+j,first+i]}
                    else {vec![first+i,first+j,first+4+j,first+4+i]};
                if raised {skin_polygons.push(result.len());}
                result.push(face);
            }
        }
        let start = result.len() - 4;
        result.push((first+4..first+8).collect());
        recess_polygons.push((start..=start+4).collect());
    }
    Ok(((interior, result), recess_polygons, skin_polygons))
}
pub(super) fn replace(mesh: &mut Mesh, request: &Value) -> Result<Value, String> {
    if request.get("feature").is_some(){return crate::surface_intent::bind(mesh,request);}
    replace_inner(mesh, request, false)
}

pub(super) fn replace_inner(mesh: &mut Mesh, request: &Value, sheet: bool) -> Result<Value, String> {
    topology::validate_topology(mesh)?;
    let (object, faces, perimeter) = source(mesh, request)?;
    if request["boundary"] != json!(perimeter) {
        return Err("boundary must match the ordered IDs from inspect_patch".into());
    }
    if let Some(options) = request.get("ridge_patch") {
        return ridges::build(mesh, request, options, &faces, &perimeter);
    }
    let opening = request.get("opening_guides");
    let mut correspondence = Value::Null;
    let (interior, polygons): PatchLayout = if let Some(guides) = opening {
        for key in ["grid_corners", "grid_faces", "grid_interior", "polygons", "interior", "panel_insets"] {
            if request.get(key).is_some() {
                return Err(format!("opening_guides cannot be combined with {key}"));
            }
        }
        let sampling = request.get("guide_sampling").map_or(Ok("radial"), |v| v.as_str().ok_or("expected guide_sampling string"))?;
        let (layout, report) = opening::layout(mesh, &perimeter, guides, sampling)?;
        correspondence = report;
        layout
    } else if request.get("grid_corners").is_some() {
        if request.get("polygons").is_some() || request.get("interior").is_some() {
            return Err("grid_corners cannot be combined with polygons or interior".into());
        }
        grid(mesh, &perimeter, request)?
    } else {
        if request.get("grid_faces").is_some() || request.get("grid_interior").is_some() {
            return Err("grid_faces and grid_interior require grid_corners".into());
        }
        let points = request.get("interior").map_or(Ok(vec![]), |value| {
            serde_json::from_value(value.clone())
                .map_err(|_| "interior must be an array of 3D points")
        })?;
        let polygons = serde_json::from_value(request["polygons"].clone())
            .map_err(|_| "polygons must contain zero-based corner indices")?;
        (points, polygons)
    };
    let ((interior, polygons), recess_polygons, skin_polygons) =
        apply_panel_insets(mesh, &perimeter, interior, polygons, request)?;
    if interior.len() > 4096 || polygons.is_empty() || polygons.len() > 4096 {
        return Err("patch requires 1..4096 polygons and at most 4096 interior points".into());
    }

    let flat = faces.iter().all(|id| mesh.flat_faces.contains(id));
    let needs_remap = faces.iter().any(|id| mesh.uvs.contains_key(id) || mesh.face_textures.contains_key(id));
    let boundary_vertices: BTreeSet<_> = perimeter.iter().copied().collect();
    let old_vertices = construction::vertices(mesh, &faces);
    let retired_vertices: BTreeSet<_> = old_vertices
        .difference(&boundary_vertices)
        .copied()
        .collect();
    if mesh.faces.iter().any(|(id, polygon)| {
        !faces.contains(id) && polygon.iter().any(|v| retired_vertices.contains(v))
    }) {
        return Err("patch interior is shared by faces outside the patch".into());
    }

    let mut corners = perimeter.clone();
    for point in interior {
        corners.push(mesh.add_vertex(point)?);
    }
    let mut replacement = Vec::new();
    let mut used = BTreeSet::new();
    for polygon in polygons {
        if !(3..=64).contains(&polygon.len()) {
            return Err("each replacement polygon requires 3..64 corners".into());
        }
        let mut face = Vec::new();
        for index in polygon {
            let vertex = *corners
                .get(index)
                .ok_or("patch corner index is out of range")?;
            face.push(vertex);
        }
        if sheet && face.len() == 4 {
            crate::diagnostics::triangle_indices(mesh, 0, &face)
                .map_err(|e| format!("sheet quad {}: {e}",replacement.len()))?;
        } else if face.len() == 4 && (opening.is_some() || request.get("curved_quads").and_then(Value::as_bool) == Some(true)) {
            validate_surface_face(mesh, &face)?;
        } else {
            topology::convex_face(mesh, &face)?;
        }
        used.extend(face.iter().copied());
        replacement.push(face);
    }
    // Close the rim only for the disk connectivity check.
    let rim = opening.map(|_| corners[corners.len()-perimeter.len()..].to_vec());
    let checked = boundary(replacement.iter().chain(rim.iter()))?;
    if used.len() != corners.len() || checked != perimeter {
        return Err("replacement must use every point and preserve the directed boundary".into());
    }

    // Allocate before removing the originals so legacy projects keep the same ID guarantees.
    let mut created = BTreeSet::new();
    let mut created_in_order = Vec::new();
    for face in replacement {
        let id = mesh.add_face(face)?;
        if flat {
            mesh.flat_faces.insert(id);
        }
        created.insert(id);
        created_in_order.push(id);
    }
    for component in mesh.components.values_mut() {
        if faces.is_subset(&component.faces) {
            component.faces.extend(&created);
        }
    }
    mesh.faces.retain(|id, _| !faces.contains(id));
    mesh.projection_regions.retain(|id, _| !faces.contains(id));
    mesh.uvs.retain(|id, _| !faces.contains(id));
    mesh.face_textures.retain(|id, _| !faces.contains(id));
    mesh.flat_faces.retain(|id| !faces.contains(id));
    mesh.vertices.retain(|id, _| !retired_vertices.contains(id));
    let owner = mesh.objects.get_mut(&object).unwrap();
    owner.vertices.retain(|id| !retired_vertices.contains(id));
    owner.vertices.extend(&corners[perimeter.len()..]);
    mesh.selection.retain(|id| !retired_vertices.contains(id));
    crate::uv::reconcile(mesh);
    crate::rig::reconcile(mesh);
    topology::validate_topology(mesh)?;
    let mut result = json!({"object":object,"boundary":perimeter,"boundary_vertices_moved":0,"needs_uv_remap":needs_remap,"created_faces":created,"removed_faces":faces,"created_vertices":&corners[perimeter.len()..],"removed_vertices":retired_vertices});
    if let Some(rim) = rim {
        result["correspondence"] = correspondence;
        result["opening_boundary"] = json!(rim);
        result["rings"] = json!(corners.chunks_exact(perimeter.len()).collect::<Vec<_>>());
    }
    if !recess_polygons.is_empty() {
        result["panel_skin_faces"] = json!(skin_polygons.iter().map(|&i| created_in_order[i]).collect::<Vec<_>>());
        result["panel_recess_faces"] = json!(recess_polygons.iter().map(|ring|
            ring.iter().map(|&i| created_in_order[i]).collect::<Vec<_>>()).collect::<Vec<_>>());
    }
    Ok(result)
}
