use super::*;
type Tri = [u64; 3];
fn normal(m: &Mesh, t: Tri) -> Point {
    let [a, b, c] = t.map(|i| m.vertices[&i]);
    let n = cross(sub(b, a), sub(c, a));
    mul(n, 1. / length(n).max(1e-20))
}

fn split(m: &mut Mesh, ids: &Set<u64>) -> Result<Set<u64>> {
    let mut out = ids.clone();
    for &id in ids {
        let face = m.faces[&id].clone();
        if face.len() == 3 {
            continue;
        }
        let tris = diagnostics::triangle_indices(m, id, &face)?;
        let uv = m.uvs.get(&id).cloned();
        for (i, tri) in tris.into_iter().enumerate() {
            let points = tri.map(|x| face[x]);
            let f = if i == 0 {
                id
            } else {
                m.add_face(points.to_vec())?
            };
            m.faces.insert(f, points.to_vec());
            if let Some(attrs) = &uv {
                m.uvs.insert(
                    f,
                    points
                        .iter()
                        .filter_map(|v| Some((*v, *attrs.get(v)?)))
                        .collect(),
                );
            }
            if let Some(tex) = m.face_textures.get(&id).cloned() {
                m.face_textures.insert(f, tex);
            }
            if m.flat_faces.contains(&id) {
                m.flat_faces.insert(f);
            }
            out.insert(f);
        }
    }
    Ok(out)
}
fn area(uv: [[f64; 2]; 3]) -> f64 {
    let [a, b, c] = uv;
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

// Collapse only onto existing endpoints. Rebuild adjacency after disjoint edits
// so the link, seam and normal tests always describe the current one-ring.
fn pass(m: &mut Mesh, ids: &mut Set<u64>, target: usize, cos: f64) -> Result<usize> {
    let mut rings = Map::<u64, Vec<u64>>::new();
    let mut adj = Map::<u64, Set<u64>>::new();
    let mut edges = Map::<[u64; 2], Vec<u64>>::new();
    let mut normals = Map::new();
    let mut coords = Map::new();
    let mut locked = Set::new();
    let mut tris = Map::new();
    for &f in ids.iter() {
        let tri: Tri = m.faces[&f]
            .as_slice()
            .try_into()
            .map_err(|_| "expected triangle")?;
        tris.insert(f, tri);
        normals.insert(f, normal(m, tri));
        for (i, &a) in tri.iter().enumerate() {
            let b = tri[(i + 1) % 3];
            edges.entry([a.min(b), a.max(b)]).or_default().push(f);
            rings.entry(a).or_default().push(f);
            adj.entry(a).or_default().insert(b);
            adj.entry(b).or_default().insert(a);
            let uv = m.uvs.get(&f).and_then(|u| u.get(&a)).copied();
            if coords.insert(a, uv).is_some_and(|old| old != uv) {
                locked.insert(a);
            }
        }
    }
    for (edge, faces) in &edges {
        if faces.len() != 2
            || dot(normals[&faces[0]], normals[&faces[1]]) < cos
            || m.face_textures.get(&faces[0]) != m.face_textures.get(&faces[1])
        {
            locked.extend(*edge);
        }
    }
    let mut candidates = vec![];
    for &[a, b] in edges.keys() {
        if locked.contains(&a) && locked.contains(&b) {
            continue;
        }
        if adj[&a].intersection(&adj[&b]).count() != 2 {
            continue;
        }
        for (from, to) in [(a, b), (b, a)] {
            if locked.contains(&from)
                || adj[&from].len() <= 3
                || m.vertex_colors.get(&from) != m.vertex_colors.get(&to)
            {
                continue;
            }
            let d = sub(m.vertices[&to], m.vertices[&from]);
            let mut cost = dot(d, d) * 0.002;
            let ok = rings[&from].iter().all(|f| {
                let tri = tris[f];
                cost += dot(normals[f], d).powi(2);
                if tri.contains(&to) {
                    return true;
                }
                let next = tri.map(|x| if x == from { to } else { x });
                if dot(normals[f], normal(m, next)) < 0.75 || crate::face_is_degenerate(m, &next) {
                    return false;
                }
                if let Some(u) = m.uvs.get(f) {
                    if u.len() != 3 {
                        return false;
                    }
                    let Some(dest) = coords[&to] else {
                        return false;
                    };
                    let old = area(tri.map(|x| u[&x]));
                    let new = area(tri.map(|x| if x == from { dest } else { u[&x] }));
                    if old * new <= 0. {
                        return false;
                    }
                }
                true
            });
            if ok {
                candidates.push((cost, from, to))
            }
        }
    }
    use rstar::{
        AABB, RTree,
        primitives::{GeomWithData, Rectangle},
    };
    let owners: Map<_, _> = m
        .objects
        .iter()
        .flat_map(|(&id, o)| o.vertices.iter().map(move |&v| (v, id)))
        .collect();
    let triangle = |face: u64, t: Tri| {
        let points = t.map(|v| m.vertices[&v]);
        let bounds = AABB::from_points(&points);
        diagnostics::Triangle {
            face,
            object: owners[&t[0]],
            points,
            min: bounds.lower(),
            max: bounds.upper(),
        }
    };
    let entry = |t: &diagnostics::Triangle| {
        GeomWithData::new(Rectangle::from_corners(t.min, t.max), t.face)
    };
    let mut spatial =
        RTree::bulk_load(tris.iter().map(|(&f, &t)| entry(&triangle(f, t))).collect());
    candidates.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut changed = Set::<u64>::new();
    let mut count = 0;
    for (_, a, b) in candidates {
        if ids.len() <= target + 1 {
            break;
        }
        if changed.contains(&a) || changed.contains(&b) {
            continue;
        }
        let replacements: Vec<_> = rings[&a]
            .iter()
            .filter(|f| !tris[f].contains(&b))
            .map(|&f| (f, tris[&f].map(|x| if x == a { b } else { x })))
            .collect();
        if replacements.iter().any(|&(f, t)| {
            let next = triangle(f, t);
            spatial
                .locate_in_envelope_intersecting(AABB::from_corners(next.min, next.max))
                .any(|item| {
                    let other = tris[&item.data];
                    !other.contains(&a)
                        && !other.iter().any(|x| t.contains(x))
                        && owners[&other[0]] == next.object
                        && diagnostics::contact(&next, &triangle(item.data, other), 1e-8).is_some()
                })
        }) {
            continue;
        }
        for f in &rings[&a] {
            spatial.remove(&entry(&triangle(*f, tris[f])));
            if tris[f].contains(&b) {
                ids.remove(f);
                m.faces.remove(f);
                m.uvs.remove(f);
                m.face_textures.remove(f);
            } else {
                for x in m.faces.get_mut(f).unwrap() {
                    if *x == a {
                        *x = b
                    }
                }
                if let Some(u) = m.uvs.get_mut(f) {
                    u.remove(&a);
                    u.insert(b, coords[&b].unwrap());
                }
            }
        }
        for (f, t) in replacements {
            spatial.insert(entry(&triangle(f, t)));
            tris.insert(f, t);
        }
        changed.extend(&adj[&a]);
        changed.extend(&adj[&b]);
        m.selection.remove(&a);
        count += 1;
    }
    let retained: Set<_> = ids.iter().flat_map(|f| tris[f]).collect();
    for a in rings.keys() {
        if !retained.contains(a) {
            m.vertices.remove(a);
        }
    }
    Ok(count)
}
pub(super) fn decimate(m: &mut Mesh, v: &Value) -> Result<Value> {
    let target: usize = field(v, "target")?;
    if target == 0 || m.rig.is_some() || m.objects.values().any(|o| o.instance.is_some()) {
        return Err("need positive target and unskinned, independent objects".into());
    }
    let angle = v["sharp"].as_f64().unwrap_or(55.);
    if !(0.0..=180.).contains(&angle) {
        return Err("sharp must be 0..180 degrees".into());
    }
    let protect: Set<u64> = if v.get("protect").is_some() {
        field(v, "protect")?
    } else {
        Set::new()
    };
    if protect.iter().any(|id| !m.objects.contains_key(id)) {
        return Err("unknown protected object".into());
    }
    let mut vertices = Set::new();
    for (&id, o) in &m.objects {
        if v["id"].as_u64().is_none_or(|x| x == id) && !protect.contains(&id) {
            vertices.extend(o.vertices.iter().copied());
        }
    }
    if vertices.is_empty() {
        return Err("no eligible objects".into());
    }
    let scope: Set<_> = m
        .faces
        .iter()
        .filter_map(|(&id, f)| vertices.contains(&f[0]).then_some(id))
        .collect();
    if m.panel_normals.keys().any(|id| scope.contains(id)) {
        return Err("protect panels with custom normals".into());
    }
    let fixed: usize = if v.get("id").is_none() {
        m.faces
            .iter()
            .filter(|(id, _)| !scope.contains(id))
            .map(|(_, f)| f.len() - 2)
            .sum()
    } else {
        0
    };
    let before: usize = scope.iter().map(|i| m.faces[i].len() - 2).sum::<usize>() + fixed;
    if target >= before {
        return Ok(json!({"before":before,"triangles":before,"target":target}));
    }
    let mut ids = split(m, &scope)?;
    let mut collapsed = 0;
    while ids.len() + fixed > target + 1 {
        let n = pass(
            m,
            &mut ids,
            target.saturating_sub(fixed),
            angle.to_radians().cos(),
        )?;
        if n == 0 {
            break;
        }
        collapsed += n;
    }
    for o in m.objects.values_mut() {
        o.vertices.retain(|id| m.vertices.contains_key(id));
    }
    let after = ids.len() + fixed;
    Ok(
        json!({"before":before,"triangles":after,"target":target,"collapsed":collapsed,"limited":after>target+1}),
    )
}
