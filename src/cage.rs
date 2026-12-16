use crate::{
    Mesh,
    command_catalog::tool,
    geometry::{add, mul, sub},
    topology,
};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

pub(super) fn tools() -> [Value; 3] {
    let id = json!({"type":"integer"});
    let edge = json!({"type":"array","items":id,"minItems":2,"maxItems":2});
    let xyz = json!({"type":"array","items":{"type":"number"},"minItems":3,"maxItems":3});
    [
        tool(
            "insert_edge_loop",
            "Cut a strip of quads from one directed edge on a bare cage. Factor measured from the first endpoint.",
            json!({"type":"object","properties":{"object":id,"revision":id,"edge":edge,"factor":{"type":"number","exclusiveMinimum":0,"exclusiveMaximum":1}},"required":["object","edge"]}),
        ),
        tool(
            "extrude_cage",
            "Move and scale a connected disk of faces, adding quad walls on a bare cage. Preserve cap IDs. seam_x skips open centre edges on X=0. fixed_edge leaves a boundary edge hinged.",
            json!({"type":"object","properties":{"object":id,"revision":id,"faces":{"type":"array","items":id,"minItems":1},"delta":xyz,"scale":xyz,"center":xyz,"seam_x":{"type":"boolean"},"fixed_edge":edge},"required":["object","faces"]}),
        ),
        tool(
            "mirror_weld",
            "Reflect a bare half cage over X=0, sharing centreline IDs. Undo after capture for a temporary proxy.",
            json!({"type":"object","properties":{"object":id,"revision":id},"required":["object"]}),
        ),
    ]
}

type Edge = [u64; 2];
fn key(a: u64, b: u64) -> Edge {
    [a.min(b), a.max(b)]
}

pub(super) fn edit(mesh: &mut Mesh, req: &Value, command: &str) -> Result<Value, String> {
    let id = crate::surface_ops::object(mesh, req)?;
    let object = &mesh.objects[&id];
    let ids = &object.vertices;
    let painted = ids.iter().any(|v| mesh.vertex_colors.contains_key(v));
    let skinned = mesh
        .rig
        .as_ref()
        .is_some_and(|r| ids.iter().any(|v| r.weights.contains_key(v)));
    if painted || skinned {
        return Err("use cage edits before painting or skinning".into());
    }
    let mut edges: BTreeMap<Edge, Vec<u64>> = BTreeMap::new();
    for (&f, ring) in &mesh.faces {
        if !ids.contains(&ring[0]) {
            continue;
        }
        if mesh.uvs.contains_key(&f)
            || mesh.face_textures.contains_key(&f)
            || mesh.flat_faces.contains(&f)
        {
            return Err("use a cage without UVs, textures or flat face overrides".into());
        }
        for (&a, &b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
            edges.entry(key(a, b)).or_default().push(f);
        }
    }
    let result = match command {
        "insert_edge_loop" => cut(mesh, id, req, &edges)?,
        "extrude_cage" => extrude(mesh, id, req, &edges)?,
        "mirror_weld" => mirror(mesh, id, &edges)?,
        _ => return Err("unknown cage operation".into()),
    };
    topology::validate_topology(mesh)?;
    Ok(result)
}

fn vertex(mesh: &mut Mesh, id: u64, p: [f64; 3]) -> Result<u64, String> {
    let v = mesh.add_vertex(p)?;
    mesh.objects.get_mut(&id).unwrap().vertices.insert(v);
    Ok(v)
}

fn child(mesh: &mut Mesh, parent: u64, ring: Vec<u64>) -> Result<u64, String> {
    let f = mesh.add_face(ring)?;
    for region in mesh.components.values_mut() {
        if region.faces.contains(&parent) {
            region.faces.insert(f);
        }
    }
    Ok(f)
}

fn cut(
    mesh: &mut Mesh,
    id: u64,
    r: &Value,
    edges: &BTreeMap<Edge, Vec<u64>>,
) -> Result<Value, String> {
    let seed: Edge = serde_json::from_value(r["edge"].clone()).map_err(|_| "provide edge [a,b]")?;
    let t = r
        .get("factor")
        .map_or(Some(0.5), Value::as_f64)
        .filter(|t| *t > 0. && *t < 1.)
        .ok_or("factor must be between zero and one")?;
    let mut pending = vec![seed];
    let mut mids = BTreeMap::new();
    let mut cuts = BTreeMap::new();
    while let Some([a, b]) = pending.pop() {
        let e = key(a, b);
        if mids.contains_key(&e) {
            continue;
        }
        let incident = edges.get(&e).ok_or("edge not on object")?;
        let point = add(
            mesh.vertices[&a],
            mul(sub(mesh.vertices[&b], mesh.vertices[&a]), t),
        );
        mids.insert(e, vertex(mesh, id, point)?);
        for &f in incident {
            let mut q = mesh.faces[&f].clone();
            if q.len() != 4 {
                return Err(format!("loop reaches non-quad {f}"));
            }
            let i = (0..4).find(|i| key(q[*i], q[(i + 1) % 4]) == e).unwrap();
            q.rotate_left(i);
            if let Some(old) = cuts.get(&f) {
                let old: &Vec<u64> = old;
                if key(old[2], old[3]) != e {
                    return Err("loop crosses itself".into());
                }
                continue;
            }
            pending.push(if q[0] == a {
                [q[3], q[2]]
            } else {
                [q[2], q[3]]
            });
            cuts.insert(f, q);
        }
    }
    let mut created = Vec::new();
    for (f, q) in cuts {
        let a = mids[&key(q[0], q[1])];
        let b = mids[&key(q[2], q[3])];
        mesh.faces.insert(f, vec![q[0], a, b, q[3]]);
        created.push(child(mesh, f, vec![a, q[1], q[2], b])?);
    }
    Ok(
        json!({"created_faces":created,"splits":mids.into_iter().map(|(edge,v)|json!({"edge":edge,"vertex":v})).collect::<Vec<_>>()}),
    )
}

fn mirror(mesh: &mut Mesh, id: u64, edges: &BTreeMap<Edge, Vec<u64>>) -> Result<Value, String> {
    let mut map = BTreeMap::new();
    let mut side = 0.;
    let mut seam = 0;
    for &v in &mesh.objects[&id].vertices.clone() {
        let [x, y, z] = mesh.vertices[&v];
        if x == 0. {
            map.insert(v, v);
            seam += 1;
            continue;
        }
        if x * side < 0. {
            return Err("object spans both sides of X=0".into());
        }
        side = x;
        map.insert(v, vertex(mesh, id, [-x, y, z])?);
    }
    if seam < 2 || side == 0. {
        return Err("need a half cage with an X=0 seam".into());
    }
    let faces: BTreeSet<_> = edges.values().flatten().copied().collect();
    for &f in &faces {
        let ring = mesh.faces[&f].iter().rev().map(|v| map[v]).collect();
        child(mesh, f, ring)?;
    }
    Ok(json!({"shared_vertices":seam,"added_faces":faces.len()}))
}

fn extrude(
    mesh: &mut Mesh,
    id: u64,
    r: &Value,
    edges: &BTreeMap<Edge, Vec<u64>>,
) -> Result<Value, String> {
    if r["faces"].as_array().is_none_or(Vec::is_empty) {
        return Err("select a disk of faces".into());
    }
    let (_, faces, perimeter) = crate::patches::source(mesh, r)?;
    let seam = r
        .get("seam_x")
        .map_or(Some(false), Value::as_bool)
        .ok_or("seam_x must be boolean")?;
    let hinge: Option<Edge> = r
        .get("fixed_edge")
        .map(|v| serde_json::from_value(v.clone()))
        .transpose()
        .map_err(|_| "expected fixed_edge [a,b]")?;
    let fixed = hinge.map(|[a, b]| key(a, b));
    let mut walls = Vec::new();
    let mut duplicate = BTreeSet::new();
    let mut found = false;
    for (&a, &b) in perimeter.iter().zip(perimeter.iter().cycle().skip(1)) {
        let edge = key(a, b);
        if Some(edge) == fixed {
            found = true;
            continue;
        }
        if seam && mesh.vertices[&a][0] == 0. && mesh.vertices[&b][0] == 0. {
            if edges[&edge].len() != 1 {
                return Err("centre edge must be open".into());
            }
            continue;
        }
        walls.push((a, b));
        duplicate.extend([a, b]);
    }
    if fixed.is_some() && !found {
        return Err("fixed_edge must be on the perimeter".into());
    }
    let points = crate::construction::vertices(mesh, &faces);
    let delta = r
        .get("delta")
        .map(crate::vector)
        .transpose()?
        .unwrap_or([0.; 3]);
    let scale = r
        .get("scale")
        .map(crate::vector)
        .transpose()?
        .unwrap_or([1.; 3]);
    if scale.iter().any(|x| *x <= 0.) {
        return Err("scale must be positive".into());
    }
    let sum = points.iter().map(|v| mesh.vertices[v]).fold([0.; 3], add);
    let mut center = r
        .get("center")
        .map(crate::vector)
        .transpose()?
        .unwrap_or(mul(sum, 1. / points.len() as f64));
    if seam {
        center[0] = 0.;
    }
    let mut map = BTreeMap::new();
    for v in points {
        let point = mesh.vertices[&v];
        let mut p =
            std::array::from_fn(|i| center[i] + (point[i] - center[i]) * scale[i] + delta[i]);
        if seam && point[0] == 0. {
            p[0] = 0.;
        }
        let target = if fixed.is_some_and(|e| e.contains(&v)) {
            v
        } else if duplicate.contains(&v) {
            vertex(mesh, id, p)?
        } else {
            mesh.vertices.insert(v, p);
            v
        };
        map.insert(v, target);
    }
    for f in &faces {
        for v in mesh.faces.get_mut(f).unwrap() {
            *v = map[v];
        }
    }
    let mut sides = Vec::new();
    for (a, b) in walls {
        let mut side = vec![a, b];
        if b != map[&b] {
            side.push(map[&b]);
        }
        if a != map[&a] {
            side.push(map[&a]);
        }
        sides.push(mesh.add_face(side)?);
    }
    Ok(json!({"caps":faces,"walls":sides,"vertices":map}))
}
