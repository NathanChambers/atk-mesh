use crate::{
    Mesh,
    command_catalog::tool,
    diagnostics::{self, Triangle},
    geometry::*,
    rig::Influence,
};
use manifold_rust::{
    manifold::Manifold,
    types::{Box as Bounds, Error},
};
use rstar::{AABB, RTree};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

pub(super) fn tools() -> [Value; 1] {
    [tool(
        "remesh_surface",
        "Replace a closed, untextured object before UV work. simplify uses tolerance, voxel fuses overlapping volumes at spacing. Use preview:true for a read-only plan with a revision-guarded apply. max_faces limits output triangles. All source IDs are replaced.",
        json!({"type":"object","properties":{"object":{"type":"integer"},"method":{"enum":["simplify","voxel"]},"preview":{"type":"boolean"},"max_faces":{"type":"integer","minimum":1},"tolerance":{"type":"number"},"spacing":{"type":"number"},"revision":{"type":"integer"}},"required":["object","method"]}),
    )]
}

fn positive(r: &Value, k: &str) -> Result<f64, String> {
    r[k].as_f64()
        .filter(|x| *x > 0.)
        .ok_or_else(|| format!("positive {k} required"))
}

// Collapse disjoint one-rings only. The two common neighbours are the
// opposite vertices of the two incident triangles on a closed manifold.
fn reduce(source: &Manifold, limit: f64, rounds: usize) -> Result<Manifold, String> {
    let input = source.get_mesh_gl64(-1);
    let mut points: Vec<_> = (0..input.num_vert())
        .map(|i| input.get_vert_pos(i))
        .collect();
    let mut tris: Vec<_> = (0..input.num_tri())
        .map(|i| input.get_tri_verts(i).map(|v| v as usize))
        .collect();
    for _ in 0..rounds {
        let mut rings = vec![BTreeSet::new(); points.len()];
        let mut incident = vec![vec![]; points.len()];
        for (i, t) in tris.iter().enumerate() {
            for &v in t {
                incident[v].push(i);
                rings[v].extend(t.iter().copied().filter(|x| *x != v));
            }
        }
        let mut short = Vec::new();
        for (a, ring) in rings.iter().enumerate() {
            for &b in ring.range(a + 1..) {
                let len = length(sub(points[a], points[b]));
                if len <= limit {
                    short.push((len, a, b))
                }
            }
        }
        short.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut blocked = BTreeSet::<usize>::new();
        let mut edits = 0;
        for (_, a, b) in short {
            if blocked.contains(&a) || blocked.contains(&b) {
                continue;
            }
            if rings[a].intersection(&rings[b]).count() != 2 {
                continue;
            }
            if rings[a].len() == 3 && rings[b].len() == 3 {
                continue;
            }
            let p = lerp(points[a], points[b], 0.5);
            let valid = incident[a].iter().chain(&incident[b]).all(|&i| {
                let t = tris[i];
                if t.contains(&a) && t.contains(&b) {
                    return true;
                }
                let [x, y, z] = t.map(|v| points[v]);
                let old = cross(sub(y, x), sub(z, x));
                let [x, y, z] = t.map(|v| if v == a || v == b { p } else { points[v] });
                let new = cross(sub(y, x), sub(z, x));
                dot(old, new) > 0.35 * length(old) * length(new)
            });
            if !valid {
                continue;
            }
            blocked.extend(&rings[a]);
            blocked.extend(&rings[b]);
            points[a] = p;
            for &i in &incident[b] {
                tris[i] = tris[i].map(|v| if v == b { a } else { v });
            }
            edits += 1;
        }
        if edits == 0 {
            break;
        }
        tris.retain(|[a, b, c]| a != b && b != c && c != a);
    }
    let mut output = manifold_rust::types::MeshGL64 {
        num_prop: 3,
        ..Default::default()
    };
    let mut indices = BTreeMap::new();
    for vertex in tris.into_iter().flatten() {
        let next = indices.len() as u64;
        let index = indices.entry(vertex).or_insert_with(|| {
            output.vert_properties.extend(points[vertex]);
            next
        });
        output.tri_verts.push(*index);
    }
    Ok(Manifold::from_mesh_gl64(&output))
}

fn voxel(
    mesh: &Mesh,
    object: u64,
    tree: &RTree<Triangle>,
    spacing: f64,
) -> Result<Manifold, String> {
    let bounds = tree.root().envelope();
    let low = sub(bounds.lower(), [spacing * 2.; 3]);
    let high = add(bounds.upper(), [spacing * 2.; 3]);
    let cells = sub(high, low)
        .map(|d| 1. + (d / spacing).ceil())
        .iter()
        .product::<f64>();
    if !cells.is_finite() || cells > 1_000_000. {
        return Err("voxel grid exceeds one million cells, increase spacing".into());
    }
    // Overlapping independent shells are a union even if one shell is wound backwards.
    let components: BTreeMap<_, _> = diagnostics::components(mesh, object)
        .into_iter()
        .enumerate()
        .flat_map(|(i, set)| set.into_iter().map(move |id| (id, i)))
        .collect();
    let mut volumes = BTreeMap::<usize, f64>::new();
    for t in tree.iter() {
        let [a, b, c] = t.points;
        let index = components[&mesh.faces[&t.face][0]];
        *volumes.entry(index).or_default() += dot(a, cross(b, c));
    }
    let sdf = |v: manifold_rust::linalg::Vec3| {
        let p: [f64; 3] = v.into();
        let end = add(p, mul([1., 0.000137, 0.000753], high[0] - p[0] + spacing));
        let mut winding = 0;
        for face in tree.locate_in_envelope_intersecting(AABB::from_corners(p, end)) {
            if segment_triangle(p, end, face.points, 1e-10).is_some() {
                let [a, b, c] = face.points;
                let index = components[&mesh.faces[&face.face][0]];
                winding += if dot(cross(sub(b, a), sub(c, a)), sub(end, p)) * volumes[&index] > 0. {
                    1
                } else {
                    -1
                };
            }
        }
        let t = tree.nearest_neighbor(p).unwrap();
        let distance = length(sub(p, closest_triangle(p, t.points)));
        if winding > 0 { distance } else { -distance }
    };
    let grid = Bounds::from_points(low.into(), high.into());
    Ok(Manifold::from_impl(manifold_rust::sdf::level_set(
        sdf, grid, spacing, 0., -1.,
    )))
}

fn transfer(mesh: &mut Mesh, id: u64, t: &Triangle, p: [f64; 3]) -> Result<f64, String> {
    let [a, b, c] = t.points;
    let q = closest_triangle(p, t.points);
    let n = cross(sub(b, a), sub(c, a));
    let u = dot(cross(sub(b, q), sub(c, q)), n) / dot(n, n);
    let v = dot(cross(sub(c, q), sub(a, q)), n) / dot(n, n);
    let weights = [u, v, 1. - u - v].map(|x| x.clamp(0., 1.));
    let f = &mesh.faces[&t.face];
    let mut rgb = [0.; 3];
    let mut color_total = 0.;
    let mut bones = BTreeMap::new();
    for (i, point) in t.points.iter().enumerate() {
        let vertex = f
            .iter()
            .find(|k| mesh.vertices[k] == *point)
            .ok_or("missing source corner")?;
        if let Some(color) = mesh.vertex_colors.get(vertex) {
            rgb = add(rgb, mul(*color, weights[i]));
            color_total += weights[i];
        }
        if let Some(influences) = mesh.rig.as_ref().and_then(|rig| rig.weights.get(vertex)) {
            for inf in influences {
                *bones.entry(inf.bone.clone()).or_insert(0.) += inf.weight * weights[i];
            }
        }
    }
    if color_total > 0. {
        mesh.vertex_colors
            .insert(id, mul(rgb, 1. / color_total).map(|x| x.clamp(0., 1.)));
    }
    if let Some(rig) = mesh.rig.as_mut() {
        let mut ranked: Vec<_> = bones.into_iter().filter(|(_, w)| *w > 1e-10).collect();
        ranked.sort_by(|a, b| b.1.total_cmp(&a.1));
        ranked.truncate(4);
        let sum = ranked.iter().map(|x| x.1).sum::<f64>();
        if sum > 0. {
            rig.weights.insert(
                id,
                ranked
                    .into_iter()
                    .map(|(bone, w)| Influence {
                        bone,
                        weight: w / sum,
                    })
                    .collect(),
            );
        }
    }
    Ok(length(sub(q, p)))
}

pub(super) fn remesh(mesh: &mut Mesh, r: &Value) -> Result<Value, String> {
    let object = r["object"].as_u64().ok_or("object required")?;
    if [
        "faces",
        "face",
        "vertices",
        "pinned",
        "region",
        "mesh_region",
        "center",
        "radius",
    ]
    .iter()
    .any(|k| r.get(k).is_some())
    {
        return Err(
            "remesh_surface replaces a whole closed object. For fixed patch connectivity use optimize_surface with faces and max_move. For a new layout use preview_patch.".into(),
        );
    }
    let faces = diagnostics::faces(mesh, &json!({"object":object}))?;
    if faces.iter().any(|i| {
        mesh.uvs.contains_key(i)
            || mesh.face_textures.contains_key(i)
            || mesh.flat_faces.contains(i)
    }) {
        return Err("remesh before UVs, material assignment or flat face overrides".into());
    }
    if mesh
        .components
        .values()
        .any(|c| !c.faces.is_disjoint(&faces))
    {
        return Err("remesh would remove component boundaries".into());
    }
    let old = mesh.objects[&object].vertices.clone();
    let tree = RTree::bulk_load(diagnostics::triangles(mesh, &faces)?);
    if tree.size() == 0 {
        return Err("empty source".into());
    }
    let solid = crate::solid::closed(mesh, object)?;
    let out = match r["method"].as_str() {
        Some("simplify") => reduce(&solid, positive(r, "tolerance")? * 1.5, 1)?,
        Some("voxel") => {
            let h = positive(r, "spacing")?;
            let shell = voxel(mesh, object, &tree, h)?;
            if shell.status() != Error::NoError || shell.num_tri() == 0 || shell.num_tri() > 300000
            {
                return Err("invalid or oversized voxel output".into());
            }
            reduce(&shell, h * 0.29, 5)?
        }
        _ => return Err("choose simplify or voxel".into()),
    };
    if out.status() != Error::NoError || out.volume() <= 0. || out.num_tri() > 300000 {
        return Err("invalid, empty or oversized remesh".into());
    }
    let result = out.get_mesh_gl64(-1);
    if r["method"] == "simplify" && result.num_tri() >= tree.size() {
        return Err("no reduction at this tolerance".into());
    }
    if let Some(limit) = r.get("max_faces") {
        let budget = limit
            .as_u64()
            .filter(|&n| n > 0)
            .ok_or("positive max_faces required")?;
        if result.num_tri() as u64 > budget {
            return Err(format!(
                "remesh would produce {} triangles, exceeding max_faces {budget}",
                result.num_tri()
            ));
        }
    }
    let merges: BTreeMap<_, _> = result
        .merge_from_vert
        .iter()
        .copied()
        .zip(result.merge_to_vert.iter().copied())
        .collect();
    let mut ids = Vec::new();
    let mut canonical = BTreeMap::new();
    let mut max_gap = 0.0_f64;
    for i in 0..result.num_vert() {
        let root = merges.get(&(i as u64)).copied().unwrap_or(i as u64);
        if let std::collections::btree_map::Entry::Vacant(entry) = canonical.entry(root) {
            let p = result.get_vert_pos(root as usize);
            let id = mesh.add_vertex(p)?;
            max_gap = max_gap.max(transfer(mesh, id, tree.nearest_neighbor(p).unwrap(), p)?);
            entry.insert(id);
        }
        ids.push(canonical[&root]);
    }
    for f in &faces {
        mesh.faces.remove(f);
    }
    for v in &old {
        mesh.vertices.remove(v);
        mesh.selection.remove(v);
    }
    mesh.objects.get_mut(&object).unwrap().vertices = canonical.values().copied().collect();
    for i in 0..result.num_tri() {
        mesh.add_face(result.get_tri_verts(i).map(|j| ids[j as usize]).to_vec())?;
    }
    let final_faces = diagnostics::faces(mesh, &json!({"object":object}))?;
    let reduced = RTree::bulk_load(diagnostics::triangles(mesh, &final_faces)?);
    for t in tree.iter() {
        for p in t.points {
            let near = reduced.nearest_neighbor(p).ok_or("empty result")?;
            max_gap = max_gap.max(length(sub(p, closest_triangle(p, near.points))));
        }
    }
    if r["method"] == "simplify" && max_gap > positive(r, "tolerance")? + 1e-9 {
        return Err(format!("sampled error {max_gap} exceeds tolerance"));
    }
    Ok(
        json!({"object":object,"old_faces":faces.len(),"replaces_topology":true,"old_triangles":tree.size(),"triangles":result.num_tri(),"max_sampled_error":max_gap,"volume_ratio":out.volume()/solid.volume(),"vertices":canonical.len()}),
    )
}
