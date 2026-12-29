#[path = "fabric.rs"]
mod fabric;
use super::{Result, Tree};
use crate::{Document, Mesh, selections::Selection};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

type Point = [f64; 3];

fn number(input: &str) -> Result<f64> {
    let value = input.parse::<f64>()?;
    if !value.is_finite() {
        return Err("expected a finite number".into());
    }
    Ok(value)
}

fn axis(value: &str) -> Result<usize> {
    match value {
        "x" => Ok(0),
        "y" => Ok(1),
        "z" => Ok(2),
        _ => Err("choose x, y or z".into()),
    }
}

pub(super) fn valid_name(name: &str) -> bool {
    if name.is_empty() || name.len() > 64 {
        return false;
    }
    if !name
        .bytes()
        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
    {
        return false;
    }
    !matches!(name, "con" | "prn" | "aux" | "nul")
        && !((name.starts_with("com") || name.starts_with("lpt"))
            && name.len() == 4
            && name.as_bytes()[3].is_ascii_digit())
}

pub(super) fn bounds(mesh: &Mesh, vertices: &[u64]) -> [Point; 2] {
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    for id in vertices {
        let point = mesh.vertices[id];
        for i in 0..3 {
            min[i] = min[i].min(point[i]);
            max[i] = max[i].max(point[i]);
        }
    }
    [min, max]
}

impl Tree<'_> {
    pub(super) fn selections(
        &mut self,
        dir: &str,
        mesh: &Mesh,
        members: &BTreeSet<u64>,
    ) -> Result<()> {
        let prefix = format!("tree/{dir}/");
        for (key, selection) in mesh.named_selections.range(prefix.clone()..) {
            let Some(name) = key.strip_prefix(&prefix) else {
                break;
            };
            let Some((folder,name)) = name.split_once('/') else { continue };
            if !matches!(folder,"selections" | "sections") { continue; }
            let ids = super::modeling::ids(mesh, selection);
            let vertices = &ids;
            if !valid_name(name) || !vertices.iter().all(|id| members.contains(id)) {
                continue;
            }

            let path = format!("{dir}/{folder}/{name}");
            if !matches!(selection, Selection::Vertices { .. }) {
                self.read_only(&format!("{path}/membership.toml"), toml::to_string(selection)?)?;
            }
            let [min, max] = bounds(mesh, vertices);
            let size: Point = std::array::from_fn(|i| max[i] - min[i]);
            let info = json!({"count":vertices.len(),"min":min,"max":max,"size":size});
            self.read_only(&format!("{path}/bounds.toml"), toml::to_string(&info)?)?;
            let mut rows = String::from("id\tx\ty\tz\n");
            for id in vertices {
                let [x, y, z] = mesh.vertices[id];
                rows.push_str(&format!("{id}\t{x}\t{y}\t{z}\n"));
            }
            self.read_only(&format!("{path}/vertices.tsv"), rows)?;
        }
        Ok(())
    }
}

// A through-wall strip has two parallel depth edges per quad. Follow only those edges.
fn wall(mesh: &Mesh, members: &BTreeSet<u64>, seed: u64, depth: usize) -> Result<Vec<u64>> {
    let mut by_edge = BTreeMap::new();
    let mut by_face = BTreeMap::new();
    for (&face, ids) in &mesh.faces {
        if !members.contains(&ids[0]) {
            continue;
        }
        let mut edges = Vec::new();
        for (&a, &b) in ids.iter().zip(ids.iter().cycle().skip(1)) {
            let p = mesh.vertices[&a];
            let q = mesh.vertices[&b];
            if p[depth] == q[depth] {
                continue;
            }
            if (0..3).any(|i| i != depth && (p[i] - q[i]).abs() > 1e-9) {
                continue;
            }
            let edge = (a.min(b), a.max(b));
            by_edge.entry(edge).or_insert_with(Vec::new).push(face);
            edges.push(edge);
        }
        if ids.len() == 4 && edges.len() == 2 {
            by_face.insert(face, edges);
        }
    }

    let mut pending = vec![seed];
    let mut faces = BTreeSet::new();
    let mut vertices = BTreeSet::new();
    while let Some(face) = pending.pop() {
        if !faces.insert(face) {
            continue;
        }
        let edges = by_face
            .get(&face)
            .ok_or("expected a closed strip of quads parallel to the depth axis")?;
        for &(a, b) in edges {
            let adjacent = &by_edge[&(a, b)];
            if adjacent.len() != 2 {
                return Err("open or non-manifold wall".into());
            }
            pending.extend(adjacent);
            vertices.extend([a, b]);
        }
    }
    if faces.len() < 3 || vertices.len() != 2 * faces.len() {
        return Err("expected two distinct wall rims".into());
    }
    Ok(vertices.into_iter().collect())
}

fn resize(mesh: &Mesh, ids: &[u64], plane: &str, width: &str, height: &str) -> Result<Vec<Value>> {
    let axes = match plane {
        "xy" => [0, 1],
        "xz" => [0, 2],
        "yz" => [1, 2],
        _ => return Err("choose xy, xz or yz".into()),
    };
    let [min, max] = bounds(mesh, ids);
    let mut shift = [0.0; 3];
    let center: Point = std::array::from_fn(|i| (min[i] + max[i]) * 0.5);
    for (i, target) in axes.into_iter().zip([number(width)?, number(height)?]) {
        if target <= 0.0 || max[i] <= min[i] {
            return Err("resize needs positive dimensions and nonzero spans".into());
        }
        shift[i] = (target - (max[i] - min[i])) * 0.5;
    }

    let mut offsets = Vec::new();
    for &id in ids {
        let mut delta = [0.0; 3];
        for i in axes {
            let distance = mesh.vertices[&id][i] - center[i];
            if distance.abs() <= 1e-12 {
                continue;
            }
            if distance.abs() + shift[i] <= 0.0 {
                return Err("resize would collapse or invert part of the selection".into());
            }
            delta[i] = shift[i] * distance.signum();
        }
        offsets.push(json!({"vertex":id,"delta":delta}));
    }
    Ok(offsets)
}

pub(super) fn topology_action(action: &str) -> bool {
    matches!(action, "split-edge" | "split-face" | "inset" | "extrude")
}

pub(super) fn command(doc: &mut Document, args: &[String]) -> Result<Value> {
    let words: Vec<_> = args.iter().map(String::as_str).collect();
    let [action, path, params @ ..] = words.as_slice() else {
        return Err("expected an operation and a tree-relative resource path".into());
    };
    let path = path.replace('\\', "/");
    if !matches!(*action,"refine"|"split-edge"|"split-face"|"inset"|"extrude"|"select-wall"|"select-box"|"fold"|"tension"|"conform"|"resize"|"move") {
        return super::modeling::command(doc, action, &path, params);
    }
    let parts: Vec<_> = path.split('/').collect();
    let ["objects", raw, tail @ ..] = parts.as_slice() else {
        return Err("expected objects/ID or objects/ID/selections/NAME".into());
    };
    let id = raw.parse::<u64>()?;
    let mesh = &doc.mesh;
    let members = &mesh.objects.get(&id).ok_or("unknown object")?.vertices;
    let prefix = format!("objects/{id}/selections");
    if let ("refine", [], [levels]) = (*action, tail, params) {
        let request = json!({"command":"subdivision_surface","source":id,"name":format!("Refined {id}"),"levels":levels.parse::<u64>()?});
        let result = doc.execute_with_inspection(request, false)?;
        return Ok(result["operation"].clone());
    }
    if tail.is_empty() && topology_action(action) {
        let face_id = |raw: &str| -> Result<u64> {
            let face = raw.parse::<u64>()?;
            let ring = mesh.faces.get(&face).ok_or("unknown face")?;
            if !members.contains(&ring[0]) {
                return Err("face outside object".into());
            }
            Ok(face)
        };
        let request = match (*action, params) {
            ("split-edge", [a, b, fraction]) => {
                let edge = [a.parse::<u64>()?, b.parse::<u64>()?];
                if !edge.iter().all(|v| members.contains(v)) {
                    return Err("edge outside object".into());
                }
                json!({"command":"split_edge","object":id,"edge":edge,"fraction":number(fraction)?})
            }
            ("split-face", [face, a, b]) => {
                let vertices = [a.parse::<u64>()?, b.parse::<u64>()?];
                json!({"command":"split_face","object":id,"face":face_id(face)?,"vertices":vertices})
            }
            ("inset", [face, distance]) => {
                json!({"command":"inset","object":id,"face":face_id(face)?,"distance":number(distance)?})
            }
            ("extrude", [face, distance]) => {
                json!({"command":"extrude","object":id,"faces":[face_id(face)?],"distance":number(distance)?})
            }
            _ => return Err("expected split-edge objects/ID A B FRACTION, split-face objects/ID FACE A B, or inset/extrude objects/ID FACE DISTANCE".into()),
        };
        let result = doc.execute_with_inspection(request, false)?;
        return Ok(result["operation"].clone());
    }
    if tail.is_empty() {
        let (name,vertices) = match (*action,params) {
            ("select-wall",[name,depth,seed]) => (*name,wall(mesh,members,seed.parse()?,axis(depth)?)?),
            ("select-box",[name,x,y,z,u,v,w]) => {
                let low=[number(x)?,number(y)?,number(z)?];
                let high=[number(u)?,number(v)?,number(w)?];
                let ids=members.iter().copied().filter(|key| {
                    let p=mesh.vertices[key];
                    (0..3).all(|i| (low[i]..=high[i]).contains(&p[i]))
                }).collect();
                (*name,ids)
            }
            _ => return Err("use select-wall objects/ID NAME AXIS FACE or select-box objects/ID NAME XMIN YMIN ZMIN XMAX YMAX ZMAX".into()),
        };
        if !valid_name(name) {
            return Err(
                "use a non-reserved lowercase selection name with letters, digits, - or _ (1..64)"
                    .into(),
            );
        }
        let resource = format!("{prefix}/{name}");
        let key = format!("tree/{resource}");
        if mesh.named_selections.contains_key(&key) {
            return Err("selection already exists".into());
        }
        if vertices.is_empty() {
            return Err("empty selection".into());
        }
        let count = vertices.len();
        let request =
            json!({"command":"selection_define","kind":"vertices","name":key,"vertices":vertices});
        doc.execute_with_inspection(request, false)?;
        return Ok(json!({"selection":resource,"vertices":count}));
    }

    let ["selections", name] = tail else {
        return Err("expected objects/ID/selections/NAME".into());
    };
    if !valid_name(name) {
        return Err("invalid selection name".into());
    }
    let key = format!("tree/{prefix}/{name}");
    let Some(Selection::Vertices { vertices }) = mesh.named_selections.get(&key) else {
        return Err(format!("unknown tree selection {path}").into());
    };
    let offsets = match (*action, params) {
        ("fold", _) => fabric::fold(mesh, vertices, params)?,
        ("tension", _) => fabric::tension(mesh, vertices, params)?,
        ("conform", _) => fabric::conform(mesh, id, vertices, params)?,
        ("resize", [plane, width, height]) => resize(mesh, vertices, plane, width, height)?,
        ("move", [x, y, z]) => {
            let delta = [number(x)?, number(y)?, number(z)?];
            vertices
                .iter()
                .map(|id| json!({"vertex":id,"delta":delta}))
                .collect()
        }
        _ => return Err("use fold, tension, conform, resize PATH PLANE WIDTH HEIGHT or move PATH DX DY DZ".into()),
    };
    let request =
        json!({"command":"move_vertices","object":id,"offsets":offsets,"validate_faces":true});
    let result = doc.execute_with_inspection(request, false)?;
    Ok(json!({"selection":path,"operation":action,"moved":result["operation"]["moved_vertices"]}))
}
