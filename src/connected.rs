mod routing;
mod roll;
use crate::{Mesh, geometry::*, normals, patches, topology};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

pub(super) fn strip_sections(mesh: &mut Mesh, request: &Value) -> Result<Value, String> {
    for field in ["contours", "loops", "interpolation", "side_faces", "side_diagonal", "cap_start", "cap_end"] {
        if request.get(field).is_some() {
            return Err(format!("quad_strip sections cannot be combined with {field}"));
        }
    }
    let sections = request["sections"].as_array().filter(|rows| (2..=256).contains(&rows.len()))
        .ok_or("quad_strip sections requires 2..256 ordered point rows")?;
    let first = sections[0].as_array().ok_or("section must be an array")?;
    let mut points = Vec::new();
    let closed = request.get("closed").map_or(Ok(false), |value| {
        value.as_bool().ok_or("closed must be boolean")
    })?;
    let count = first.len();
    let minimum = if closed { 3 } else { 2 };
    if !(minimum..=4096).contains(&count) {
        return Err("quad_strip sections must have the same number of points (2..4096, at least 3 if closed)".into());
    }

    if sections.len() * count > 16384 {
        return Err("quad_strip sections exceeds 16384 points".into());
    }

    for section in sections {
        let row = section.as_array().ok_or("section must be an array")?;
        if row.len() != count {
            return Err("quad_strip sections must have the same number of points".into());
        }
        points.extend(row.iter().cloned());
    }

    let mut polygons = Vec::new();
    for row in 0..sections.len() - 1 {
        let start = row * count;
        polygons.extend(crate::layout::row_quads(count, closed, |i| start + i, |i| start + count + i));
    }
    if let Some(limit) = request.get("face_budget") {
        let budget = limit.as_u64().ok_or("face_budget must be an integer")?;
        let previous = request["object"].as_u64().and_then(|id| mesh.objects.get(&id)).map_or(0, |object| {
            mesh.faces.values().filter(|face| object.vertices.contains(&face[0])).count()
        });
        let total = previous + polygons.len();
        if total as u64 > budget {
            return Err(format!("strip requires {total} total faces, budget {budget}"));
        }
    }
    let mut surface = request.clone();
    // Construction already removed the replaced region before dispatching the strip.
    if surface["mode"] == "replace_region" {
        surface["mode"] = json!("append");
    }
    surface["points"] = json!(points);
    surface["polygons"] = json!(polygons);
    let mut result = patches::add_surface(mesh, &surface)?;
    let vertices = result["vertices"].as_array().unwrap();
    let rings: Vec<_> = vertices.chunks_exact(count).collect();
    result["rings"] = json!(rings);
    result["closed"] = json!(closed);
    Ok(result)
}

fn guide_sections(mesh: &mut Mesh, request: &Value) -> Result<Value, String> {
    for field in ["sections", "guides", "route", "roll", "envelope_guide", "guide_sampling", "segments", "reductions", "snap_object"] {
        if request.get(field).is_some() {
            return Err(format!("section_guides cannot be combined with {field}"));
        }
    }
    let names = request["section_guides"].as_array().filter(|rows| (2..=256).contains(&rows.len()))
        .ok_or("section_guides requires 2..256 named form guides")?;
    let axis = match request.get("mirror_axis").map(Value::as_str) {
        None => None,
        Some(Some("x")) => Some(0),
        Some(Some("y")) => Some(1),
        Some(Some("z")) => Some(2),
        _ => return Err("mirror_axis must be x, y or z".into()),
    };

    let mut rows = Vec::with_capacity(names.len());
    let mut side = 0.0;
    for name in names {
        let key = name.as_str().ok_or("section_guides entries must be names")?;
        let guide = mesh.form_guides.get(key).ok_or_else(|| format!("unknown guide {key}"))?;
        if guide.closed || request["closed"] == true {
            return Err("section_guides requires open rows".into());
        }
        let points = &guide.points;
        let count = if axis.is_some() { points.len() * 2 - 1 } else { points.len() };
        if count > 4096 || count * names.len() > 16384 {
            return Err("section_guides exceeds strip vertex limits".into());
        }

        let mut row = Vec::with_capacity(count);
        if let Some(axis) = axis {
            if points[0][axis] != 0.0 {
                return Err(format!("{key} must start on the mirror plane"));
            }
            for mut point in points[1..].iter().rev().copied() {
                if side == 0.0 {
                    side = point[axis].signum();
                }
                if point[axis] * side <= 0.0 {
                    return Err("all off-seam landmarks must lie on the same side".into());
                }
                point[axis] = -point[axis];
                row.push(point);
            }
        }
        row.extend_from_slice(points);
        rows.push(row);
    }
    let mut expanded = request.clone();
    expanded["sections"] = json!(rows);
    strip_sections(mesh, &expanded)
}

fn elliptical_loft(mesh: &mut Mesh, request: &Value, spec: &Value) -> Result<Value, String> {
    for key in ["contours", "loops", "sections", "section_guides", "mirror_axis", "interpolation"] {
        if request.get(key).is_some() {
            return Err(format!("ellipses cannot be combined with {key}"));
        }
    }
    if request.get("closed").is_some_and(|closed| closed != true) {
        return Err("ellipses require closed rings".into());
    }
    let axis = match spec["axis"].as_str() {
        Some("X") => 0,
        Some("Y") => 1,
        Some("Z") => 2,
        _ => return Err("ellipses axis must be X, Y or Z".into()),
    };
    let stations = spec["stations"].as_array().filter(|s| (2..=256).contains(&s.len()))
        .ok_or("ellipses require 2..256 stations")?;
    let mut contours = Vec::with_capacity(stations.len());
    let mut previous = f64::NEG_INFINITY;
    for (index, station) in stations.iter().enumerate() {
        let [x, y, z, u, v]: [f64; 5] = serde_json::from_value(station.clone())
            .map_err(|_| format!("station {index} needs [x,y,z,radius_u,radius_v]"))?;
        let center = [x, y, z];
        if center[axis] <= previous {
            return Err(format!("station {index} must advance along the positive axis"));
        }
        previous = center[axis];
        let profile = crate::sweep::ellipse_profile(&json!({"sides":spec["sides"],"radii":[u,v]}))
            .map_err(|error| format!("station {index}: {error}"))?;
        let ring: Vec<_> = profile.into_iter().map(|[du, dv]| {
            let mut point = center;
            point[(axis + 1) % 3] += du;
            point[(axis + 2) % 3] += dv;
            point
        }).collect();
        contours.push(ring);
    }
    let mut expanded = request.clone();
    expanded.as_object_mut().unwrap().remove("ellipses");
    expanded["contours"] = json!(contours);
    // Changing aspect ratio twists the spans between matching samples.
    if expanded.get("side_faces").is_none() {
        expanded["side_faces"] = json!("triangles");
    }
    loft(mesh, &expanded, false)
}

pub(super) fn loft(mesh: &mut Mesh, request: &Value, strip: bool) -> Result<Value, String> {
    if let Some(spec) = request.get("ellipses") {
        if strip {
            return Err("ellipses require connect loft".into());
        }
        return elliptical_loft(mesh, request, spec);
    }
    if request.get("section_guides").is_some() || request.get("mirror_axis").is_some() {
        if !strip {
            return Err("section_guides requires quad_strip".into());
        }
        return guide_sections(mesh, request);
    }
    if strip && request.get("roll").is_some() {
        if request.get("route").is_some(){return Err("choose roll or route".into());}
        return roll::build(mesh,request);
    }
    if strip && request.get("route").is_some() {
        return routing::build(mesh, request);
    }
    if strip && request.get("face_budget").is_some() && request.get("sections").is_none() {
        return Err("face_budget needs sections or a boundary route".into());
    }
    if strip && request.get("envelope_guide").is_some() {
        return crate::guide_strips::envelope(mesh, request);
    }
    if strip && request.get("guides").is_some() {
        return crate::guide_strips::build(mesh, request);
    }
    if strip && request.get("sections").is_some() {
        return strip_sections(mesh, request);
    }
    if request.get("contours").is_some() == request.get("loops").is_some() {
        return Err(
            "provide exactly one of contours (3D points) or loops (existing vertex IDs)".into(),
        );
    }
    let existing: Option<Vec<Vec<u64>>> = request
        .get("loops")
        .map(|v| {
            serde_json::from_value(v.clone())
                .map_err(|_| "loops must be ordered arrays of existing vertex IDs")
        })
        .transpose()?;
    let mut contours: Vec<Vec<[f64; 3]>> = if let Some(loops) = &existing {
        let object = crate::surface_ops::object(mesh, request)?;
        let mut seen = BTreeSet::new();
        let mut contours = vec![];
        for ring in loops {
            let mut points = vec![];
            for id in ring {
                if !mesh.objects[&object].vertices.contains(id) || !seen.insert(*id) {
                    return Err("existing loops must have distinct vertices within object".into());
                }
                points.push(mesh.vertices[id]);
            }
            contours.push(points);
        }
        contours
    } else {
        serde_json::from_value(request["contours"].clone())
            .map_err(|_| "contours must be equally sized arrays of 3D points")?
    };
    let closed = request
        .get("closed")
        .map_or(Ok(!strip), |v| v.as_bool().ok_or("closed must be boolean"))?;
    let count = contours.first().map_or(0, Vec::len);
    if contours.len() < 2
        || contours.len() > 256
        || count < if closed { 3 } else { 2 }
        || count > 4096
        || contours.len() * count > 150000
        || contours
            .iter()
            .any(|c| c.len() != count || c.iter().flatten().any(|v| !v.is_finite()))
    {
        return Err("loft needs 2..256 compatible contours within 150000 vertices".into());
    }
    if strip && contours.len() != 2 {
        return Err("quad_strip requires exactly two paired contours".into());
    }
    if let Some(interpolation) = request.get("interpolation") {
        if strip || existing.is_some() || contours.len() != 2 {
            return Err("loft interpolation requires exactly two explicit contours".into());
        }
        let segments = interpolation["segments"]
            .as_u64()
            .filter(|segments| (1..=255).contains(segments))
            .ok_or("loft interpolation segments must be 1..255")? as usize;
        if (segments + 1) * count > 150000 {
            return Err("loft interpolation exceeds the 150000 vertex budget".into());
        }
        let smooth = match interpolation["type"].as_str() {
            Some("linear") => false,
            Some("smoothstep") => true,
            _ => return Err("loft interpolation type must be linear or smoothstep".into()),
        };
        let end = contours.pop().unwrap();
        let start = contours.pop().unwrap();
        contours.push(start);
        for i in 1..segments {
            let mut t = i as f64 / segments as f64;
            if smooth {
                t = t * t * (3.0 - 2.0 * t);
            }
            let section = contours[0]
                .iter()
                .zip(&end)
                .map(|(a, b)| std::array::from_fn(|axis| a[axis] * (1.0 - t) + b[axis] * t))
                .collect();
            contours.push(section);
        }
        contours.push(end);
    }
    let cap_start = request.get("cap_start").map_or(Ok(false), |v| {
        v.as_bool().ok_or("cap_start must be boolean")
    })?;
    let cap_end = request
        .get("cap_end")
        .map_or(Ok(false), |v| v.as_bool().ok_or("cap_end must be boolean"))?;
    if !closed && (cap_start || cap_end) {
        return Err("open contours cannot have end caps".into());
    }
    if strip && (request.get("side_faces").is_some() || request.get("side_diagonal").is_some()) {
        return Err("side_faces and side_diagonal are only available on loft".into());
    }
    let side_faces = request.get("side_faces").map(|value| value.as_str().unwrap_or("")).unwrap_or("quads");
    if !matches!(side_faces, "quads" | "warped_quads" | "triangles") {
        return Err("side_faces must be quads, warped_quads or triangles".into());
    }
    let diagonal = request.get("side_diagonal").map(|value| value.as_str().unwrap_or("")).unwrap_or("forward");
    if request.get("side_diagonal").is_some() && (side_faces != "triangles" || !matches!(diagonal, "forward" | "backward")) {
        return Err("side_diagonal must be forward or backward and requires side_faces: triangles".into());
    }
    let object = crate::objects::destination_object(mesh, request)?;
    let mut rings = vec![];
    if let Some(existing) = existing {
        rings = existing;
    } else {
        for contour in contours {
            let mut ring = vec![];
            for point in contour {
                ring.push(mesh.add_vertex(point)?);
            }
            rings.push(ring);
        }
    }
    let command = if strip { "quad_strip" } else { "loft" };
    let allow_warp = !strip && request.get("side_faces").is_none();
    let mut used_warp = false;
    let mut faces = vec![];
    for (section, pair) in rings.windows(2).enumerate() {
        let next_section = section + 1;
        let spans = crate::layout::row_quads(count, closed, |i| pair[0][i], |i| pair[1][i]);
        for (i, [a, b, c, d]) in spans.enumerate() {
            let j = (i + 1) % count;
            let side_error = |error| {
                format!(
                    "{command} side between sections {section} and {next_section}, span {i} (vertex indices {i} and {j}, zero-based): {error}"
                )
            };
            if side_faces == "triangles" {
                let triangles = if diagonal == "forward" { [[a, b, c], [a, c, d]] } else { [[a, b, d], [b, c, d]] };
                for triangle in triangles {
                    topology::convex_face(mesh, &triangle).map_err(side_error)?;
                    faces.push(mesh.add_face(triangle.to_vec()).map_err(side_error)?);
                }
            } else {
                let quad = vec![a, b, c, d];
                if side_faces == "warped_quads" {
                    patches::validate_surface_face(mesh, &quad).map_err(side_error)?;
                } else if let Err(error) = topology::convex_face(mesh, &quad) {
                    if !allow_warp {
                        return Err(side_error(error));
                    }
                    // Preserve row correspondence without accepting a folded or collapsed span.
                    patches::validate_surface_face(mesh, &quad).map_err(side_error)?;
                    used_warp = true;
                }
                faces.push(mesh.add_face(quad).map_err(side_error)?);
            }
        }
    }
    for (enabled, section, cap_name, reverse) in [
        (cap_start, 0, "start", true),
        (cap_end, rings.len() - 1, "end", false),
    ] {
        if enabled {
            let mut cap = rings[section].clone();
            if reverse {
                cap.reverse();
            }
            let normal = normals::face(mesh, &cap);
            let origin = mesh.vertices[&cap[0]];
            let axis = (0..3)
                .max_by(|a, b| normal[*a].abs().total_cmp(&normal[*b].abs()))
                .unwrap();
            if cap
                .iter()
                .any(|id| dot(sub(mesh.vertices[id], origin), normal).abs() > 1e-8)
            {
                return Err(format!(
                    "{command} {cap_name} cap at section {section} must be planar"
                ));
            }
            let points: Vec<_> = cap
                .iter()
                .map(|id| {
                    [
                        mesh.vertices[id][(axis + 1) % 3],
                        mesh.vertices[id][(axis + 2) % 3],
                    ]
                })
                .collect();
            let cap_error =
                |error| format!("{command} {cap_name} cap at section {section}: {error}");
            for triangle in crate::shaping::polygon_triangles(&points).map_err(cap_error)? {
                let vertices = triangle.map(|i| cap[i]).to_vec();
                faces.push(mesh.add_face(vertices).map_err(cap_error)?);
            }
        }
    }
    mesh.objects
        .get_mut(&object)
        .unwrap()
        .vertices
        .extend(rings.iter().flatten());
    mesh.selection = rings.last().unwrap().iter().copied().collect();
    let mut result = json!({"object":object,"rings":rings,"created_faces":faces,"closed":closed,"cap_start":cap_start,"cap_end":cap_end,"correspondence":"contour index order; no inferred rotation or reversal"});
    if used_warp {
        result["side_faces"] = json!("warped_quads");
    } else if side_faces != "quads" {
        result["side_faces"] = json!(side_faces);
    }
    if side_faces == "triangles" {
        result["side_diagonal"] = json!(diagonal);
    }
    Ok(result)
}

fn bevel_rim(
    mesh: &mut Mesh,
    object: u64,
    edges: Vec<[u64; 2]>,
    width: f64,
    segments: usize,
) -> Result<Value, String> {
    let edge = |a: u64, b: u64| (a.min(b), a.max(b));
    let selected: BTreeSet<_> = edges.iter().map(|[a, b]| edge(*a, *b)).collect();
    if selected.len() != edges.len() || !(3..=1024).contains(&edges.len()) {
        return Err("rim bevel requires 3..1024 distinct edges of a cap".into());
    }
    let (&cap, ring) = mesh
        .faces
        .iter()
        .find(|(_, face)| {
            mesh.objects[&object].vertices.contains(&face[0])
                && face.len() == selected.len()
                && (0..face.len())
                    .all(|i| selected.contains(&edge(face[i], face[(i + 1) % face.len()])))
        })
        .ok_or("rim edges must form the complete perimeter of one convex planar face")?;
    let ring = ring.clone();
    let n = ring.len();
    let (normal, _) = topology::convex_face(mesh, &ring)?;
    let incidence = crate::surface_ops::edges(mesh, Some(object));
    let mut side_edges: BTreeMap<_, Vec<u64>> = ring.iter().map(|v| (*v, Vec::new())).collect();
    for &(a, b) in incidence.keys().filter(|e| !selected.contains(e)) {
        if let Some(neighbors) = side_edges.get_mut(&a) {
            neighbors.push(b);
        }
        if let Some(neighbors) = side_edges.get_mut(&b) {
            neighbors.push(a);
        }
    }
    let mut sides = BTreeSet::new();
    let mut offsets = Vec::new();
    for (i, &id) in ring.iter().enumerate() {
        let previous = ring[(i + n - 1) % n];
        let next = ring[(i + 1) % n];
        let neighbors = incidence
            .get(&edge(id, next))
            .filter(|pair| pair.len() == 2)
            .ok_or("rim needs a closed side wall")?;
        sides.extend(neighbors.iter().map(|p| p.0).filter(|f| *f != cap));
        let [end] = side_edges[&id].as_slice() else {
            return Err("rim corners must each have exactly three incident edges".into());
        };
        let p = mesh.vertices[&id];
        let down = sub(mesh.vertices[end], p);
        if dot(normals::unit(down), normal) > -1.0 + 1e-10 || length(down) <= width {
            return Err(
                "rim needs perpendicular side edges longer than the requested bevel width".into(),
            );
        }
        let a = cross(normal, normals::unit(sub(p, mesh.vertices[&previous])));
        let b = cross(normal, normals::unit(sub(mesh.vertices[&next], p)));
        let sum = add(a, b);
        let divisor = dot(sum, b);
        if divisor <= 1e-10 {
            return Err("rim corner has a reversing miter".into());
        }
        offsets.push(mul(sum, width / divisor));
    }
    for i in 0..n {
        let j = (i + 1) % n;
        let side = sub(mesh.vertices[&ring[j]], mesh.vertices[&ring[i]]);
        let inset = add(side, sub(offsets[j], offsets[i]));
        if dot(side, inset) <= 0.0 {
            return Err("bevel width collapses the cap; reduce width".into());
        }
    }
    let mut rings = Vec::new();
    for step in 0..segments {
        let angle = std::f64::consts::FRAC_PI_2 * step as f64 / segments as f64;
        let mut section = Vec::new();
        for (i, &id) in ring.iter().enumerate() {
            let offset = add(
                mul(offsets[i], 1.0 - angle.sin()),
                mul(normal, -width * (1.0 - angle.cos())),
            );
            let v = mesh.add_vertex(add(mesh.vertices[&id], offset))?;
            if let Some(color) = mesh.vertex_colors.get(&id).copied() {
                mesh.vertex_colors.insert(v, color);
            }
            if let Some(rig) = &mut mesh.rig
                && let Some(weights) = rig.weights.get(&id).cloned()
            {
                rig.weights.insert(v, weights);
            }
            section.push(v);
        }
        rings.push(section);
    }
    let created: Vec<_> = rings.iter().flatten().copied().collect();
    mesh.objects
        .get_mut(&object)
        .unwrap()
        .vertices
        .extend(&created);
    for id in &ring {
        mesh.vertices
            .insert(*id, sub(mesh.vertices[id], mul(normal, width)));
    }
    let top = &rings[0];
    mesh.faces.insert(cap, top.clone());
    let remap = ring.iter().copied().zip(top.iter().copied()).collect();
    crate::uv::copy_face(mesh, cap, cap, &remap);
    for side in &sides {
        topology::convex_face(mesh, &mesh.faces[side])?;
    }
    topology::convex_face(mesh, top)?;
    rings.push(ring);
    let mut faces = Vec::new();
    for pair in rings.windows(2) {
        for i in 0..n {
            let j = (i + 1) % n;
            let quad = vec![pair[0][j], pair[0][i], pair[1][i], pair[1][j]];
            topology::convex_face(mesh, &quad)?;
            faces.push(mesh.add_face(quad)?);
        }
    }
    for component in mesh.components.values_mut() {
        if component.faces.contains(&cap) && sides.is_subset(&component.faces) {
            component.faces.extend(&faces);
        }
    }
    mesh.selection = created.iter().copied().collect();
    topology::validate_topology(mesh)?;
    Ok(
        json!({"object":object,"cap":cap,"created_vertices":created,"created_faces":faces,"width":width,"segments":segments,"corner_mode":"rim","appearance":"new bevel faces need UVs and material assignment"}),
    )
}

pub(super) fn bevel(mesh: &mut Mesh, request: &Value) -> Result<Value, String> {
    let object = crate::surface_ops::object(mesh, request)?;
    let edges: Vec<[u64; 2]> = serde_json::from_value(request["edges"].clone())
        .map_err(|_| "edges must contain selected vertex pairs")?;
    let width = request["width"]
        .as_f64()
        .filter(|v| v.is_finite() && *v > 0.0)
        .ok_or("width must be finite and positive")?;
    let segments = request.get("segments").map_or(Ok(1), |v| {
        v.as_u64()
            .filter(|v| *v > 0 && *v <= 32)
            .ok_or("segments must be 1..32")
    })? as usize;
    if request["corner_mode"] == "rim" {
        return bevel_rim(mesh, object, edges, width, segments);
    }
    if request["corner_mode"].as_str() != Some("isolated") {
        return Err("corner_mode must be isolated or rim".into());
    }
    if edges.is_empty() || edges.len() > 128 {
        return Err("provide 1..128 isolated edges".into());
    }
    let mut touched = BTreeSet::new();
    for edge in &edges {
        for id in edge {
            if !mesh.objects[&object].vertices.contains(id) || !touched.insert(*id) {
                return Err("selected edges must be vertex-disjoint within object".into());
            }
        }
    }
    let mut created_faces = vec![];
    let mut created_vertices = vec![];
    for [a, b] in edges {
        let incidence = crate::surface_ops::edges(mesh, Some(object));
        let incident = incidence
            .get(&(a.min(b), a.max(b)))
            .filter(|v| v.len() == 2)
            .ok_or("bevel requires a two-face manifold edge")?;
        let f = incident[0].0;
        let g = incident[1].0;
        let mut rings = vec![];
        let mut third_faces = vec![];
        let direction = normals::unit(sub(mesh.vertices[&b], mesh.vertices[&a]));
        let mut edge_neighbors = BTreeMap::new();
        for vertex in [a, b] {
            let containing: Vec<_> = mesh
                .faces
                .iter()
                .filter(|(_, face)| face.contains(&vertex))
                .map(|(id, _)| *id)
                .collect();
            if containing.len() != 3 {
                return Err("isolated bevel endpoints must each have three incident faces".into());
            }
            let third = *containing.iter().find(|id| **id != f && **id != g).unwrap();
            third_faces.push(third);
            let origin = mesh.vertices[&vertex];
            let mut rays = vec![];
            for face_id in [f, g] {
                let face = &mesh.faces[&face_id];
                topology::convex_face(mesh, face)?;
                let index = face.iter().position(|id| *id == vertex).unwrap();
                let previous = face[(index + face.len() - 1) % face.len()];
                let next = face[(index + 1) % face.len()];
                let other = if [a, b].contains(&previous) {
                    next
                } else {
                    previous
                };
                edge_neighbors.insert((vertex, face_id), other);
                let toward = sub(mesh.vertices[&other], origin);
                let radial = sub(toward, mul(direction, dot(toward, direction)));
                let radial_length = length(radial);
                if radial_length <= width {
                    return Err("bevel width reaches an adjacent edge endpoint".into());
                }
                rays.push(mul(radial, 1.0 / radial_length));
            }
            let cosine = dot(rays[0], rays[1]);
            if cosine <= -0.999999 || cosine >= 0.999999 {
                return Err("bevel requires a nonflat convex edge".into());
            }
            let n_f = normals::face(mesh, &mesh.faces[&f]);
            if dot(n_f, rays[1]) >= -1e-9 {
                return Err("bevel supports convex edges only".into());
            }
            let center = mul(add(rays[0], rays[1]), width / (1.0 + cosine));
            let u = sub(mul(rays[0], width), center);
            let v = sub(mul(rays[1], width), center);
            let radius = length(u);
            let angle = (dot(u, v) / (radius * radius)).clamp(-1.0, 1.0).acos();
            let normal = normals::face(mesh, &mesh.faces[&third]);
            let denominator = dot(direction, normal);
            if denominator.abs() < 1e-8 {
                return Err("bevel endpoint plane is parallel to edge".into());
            }
            let mut ring = vec![];
            for segment in 0..=segments {
                let t = segment as f64 / segments as f64;
                let radial = if segments == 1 {
                    lerp(mul(rays[0], width), mul(rays[1], width), t)
                } else {
                    add(
                        center,
                        add(
                            mul(u, ((1.0 - t) * angle).sin() / angle.sin()),
                            mul(v, (t * angle).sin() / angle.sin()),
                        ),
                    )
                };
                let offset = sub(radial, mul(direction, dot(radial, normal) / denominator));
                let id = mesh.add_vertex(add(origin, offset))?;
                ring.push(id);
                created_vertices.push(id);
                if let Some(color) = mesh.vertex_colors.get(&vertex).copied() {
                    mesh.vertex_colors.insert(id, color);
                }
            }
            rings.push(ring);
        }
        for (endpoint, vertex) in [a, b].into_iter().enumerate() {
            for face_id in [f, g] {
                let index = mesh.faces[&face_id]
                    .iter()
                    .position(|id| *id == vertex)
                    .unwrap();
                let target = if face_id == f {
                    rings[endpoint][0]
                } else {
                    rings[endpoint][segments]
                };
                mesh.faces.get_mut(&face_id).unwrap()[index] = target;
                if let Some(values) = mesh.uvs.get_mut(&face_id) {
                    if let Some(uv) = values.remove(&vertex) {
                        values.insert(target, uv);
                    }
                }
            }
            let third = third_faces[endpoint];
            let face = mesh.faces[&third].clone();
            let index = face.iter().position(|id| *id == vertex).unwrap();
            let previous = face[(index + face.len() - 1) % face.len()];
            let mut replacement = rings[endpoint].clone();
            if previous != edge_neighbors[&(vertex, f)] {
                replacement.reverse();
            }
            let mut updated = face[..index].to_vec();
            updated.extend(&replacement);
            updated.extend(&face[index + 1..]);
            mesh.faces.insert(third, updated);
            if let Some(values) = mesh.uvs.get_mut(&third) {
                if let Some(uv) = values.remove(&vertex) {
                    for id in replacement {
                        values.insert(id, uv);
                    }
                }
            }
        }
        let f_direction = incident[0].1 == a;
        for i in 0..segments {
            let mut quad = vec![rings[0][i], rings[1][i], rings[1][i + 1], rings[0][i + 1]];
            if f_direction {
                quad.reverse();
            }
            topology::convex_face(mesh, &quad)?;
            let id = mesh.add_face(quad)?;
            created_faces.push(id);
        }
        for vertex in [a, b] {
            mesh.vertices.remove(&vertex);
            mesh.selection.remove(&vertex);
        }
        mesh.objects
            .get_mut(&object)
            .unwrap()
            .vertices
            .extend(rings.iter().flatten());
        for component in mesh.components.values_mut() {
            if component.faces.contains(&f) && component.faces.contains(&g) {
                component.faces.extend(&created_faces);
            }
        }
    }
    mesh.selection = created_vertices.iter().copied().collect();
    crate::uv::reconcile(mesh);
    topology::validate_topology(mesh)?;
    Ok(
        json!({"object":object,"created_faces":created_faces,"created_vertices":created_vertices,"width":width,"segments":segments,"corner_mode":"isolated","appearance":"new bevel strips have no UV or texture binding; existing affected UV corners copy endpoint values and should be reviewed"}),
    )
}
