//! Filesystem modeling commands. Membership lives in the native selection registry.
use super::{Document, Result, operations::valid_name};
use crate::{
    Mesh,
    geometry::{add, closest_triangle, cross, dot, length, segment_triangle, sub},
    selections::Selection,
};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap as Map, BTreeSet as Set},
    fs,
};
type P = [f64; 3];
type Ids = Set<u64>;
type Edge = [u64; 2];
type Points = Map<u64, P>;
fn mul(p: P, k: f64) -> P {
    p.map(|x| x * k)
}
fn unit(p: P) -> P {
    mul(p, 1. / length(p).max(1e-14))
}
fn mean(it: impl Iterator<Item = P>) -> P {
    let mut n = 0;
    let sum = it.inspect(|_| n += 1).fold([0.; 3], add);
    mul(sum, 1. / n.max(1) as f64)
}
fn edge(a: u64, b: u64) -> Edge {
    [a.min(b), a.max(b)]
}
fn axis(s: &str) -> Result<usize> {
    Ok(match s {
        "x" => 0,
        "y" => 1,
        "z" => 2,
        _ => return Err("axis must be x, y or z".into()),
    })
}
fn parse(s: &str) -> Result<Value> {
    if let Some(path) = s.strip_prefix('@') {
        return Ok(serde_json::from_slice(&fs::read(path)?)?);
    }
    for (suffix, k) in [("mm", 0.001), ("cm", 0.01)] {
        if let Some(num) = s.strip_suffix(suffix)
            && let Ok(x) = num.parse::<f64>()
        {
            return Ok(json!(x * k));
        }
    }
    Ok(serde_json::from_str(s).unwrap_or_else(|_| json!(s)))
}
fn options(mut args: &[&str]) -> Result<Value> {
    let mut v = json!({});
    if let Some((first, rest)) = args.split_first()
        && !first.starts_with("--")
    {
        v = parse(first)?;
        if !v.is_object() {
            return Err("expected JSON options or --key value".into());
        }
        args = rest;
    }
    while let Some((key, rest)) = args.split_first() {
        let name = key
            .strip_prefix("--")
            .ok_or("expected --option")?
            .replace('-', "_");
        if v.get(&name).is_some() {
            return Err(format!("duplicate option {key}").into());
        }
        if let Some((val, tail)) = rest.split_first()
            && !val.starts_with("--")
        {
            v[name] = parse(val)?;
            args = tail
        } else {
            v[name] = json!(true);
            args = rest
        }
    }
    Ok(v)
}
fn num(v: &Value, key: &str, default: f64) -> Result<f64> {
    Ok(match v.get(key) {
        None => default,
        Some(x) => x
            .as_f64()
            .ok_or_else(|| format!("expected numeric --{key}"))?,
    })
}
fn count(v: &Value, key: &str, default: u64) -> Result<u64> {
    let n = v
        .get(key)
        .map_or(Some(default), Value::as_u64)
        .ok_or("expected integer")?;
    if n > 1000 {
        return Err("iteration limit exceeded".into());
    }
    Ok(n)
}
fn point(v: &Value) -> Result<P> {
    Ok(serde_json::from_value(v.clone())?)
}
pub(super) fn ids(mesh: &Mesh, s: &Selection) -> Vec<u64> {
    match s {
        Selection::Edges { edges } => edges
            .iter()
            .flatten()
            .copied()
            .collect::<Ids>()
            .into_iter()
            .collect(),
        Selection::Faces { faces } => faces
            .iter()
            .flat_map(|f| mesh.faces[f].iter().copied())
            .collect::<Ids>()
            .into_iter()
            .collect(),
        Selection::Vertices { vertices }
        | Selection::Path { vertices, .. }
        | Selection::Weighted { vertices, .. } => vertices.clone(),
    }
}
struct Graph<'a> {
    mesh: &'a Mesh,
    object: u64,
    members: &'a Ids,
    adj: Map<u64, Ids>,
    edges: Map<Edge, Vec<u64>>,
    boundary: Ids,
}
impl<'a> Graph<'a> {
    fn new(mesh: &'a Mesh, object: u64) -> Result<Self> {
        let members = &mesh.objects.get(&object).ok_or("unknown object")?.vertices;
        let mut adj: Map<_, _> = members.iter().map(|&i| (i, Ids::new())).collect();
        let mut edges: Map<Edge, Vec<u64>> = Map::new();
        for (&f, row) in &mesh.faces {
            if !members.contains(&row[0]) {
                continue;
            }
            for (&a, &b) in row.iter().zip(row.iter().cycle().skip(1)) {
                adj.get_mut(&a).ok_or("foreign vertex")?.insert(b);
                adj.get_mut(&b).ok_or("foreign vertex")?.insert(a);
                edges.entry(edge(a, b)).or_default().push(f);
            }
        }
        let boundary = edges
            .iter()
            .filter(|(_, v)| v.len() == 1)
            .flat_map(|(e, _)| *e)
            .collect();
        Ok(Self {
            mesh,
            object,
            members,
            adj,
            edges,
            boundary,
        })
    }
    fn resolve(&self, path: &str) -> Result<Vec<u64>> {
        if path == format!("objects/{}", self.object) {
            return Ok(self.members.iter().copied().collect());
        }
        let sel = self
            .mesh
            .named_selections
            .get(&format!("tree/{path}"))
            .ok_or("unknown selection path")?;
        let list = ids(self.mesh, sel);
        if !list.iter().all(|i| self.members.contains(i)) {
            return Err("foreign selection".into());
        }
        Ok(list)
    }
    fn normals(&self, p: &Points) -> Points {
        let mut sums: Points = self.members.iter().map(|&i| (i, [0.; 3])).collect();
        for face in self
            .mesh
            .faces
            .values()
            .filter(|f| self.members.contains(&f[0]))
        {
            let n = face
                .iter()
                .zip(face.iter().cycle().skip(1))
                .map(|(i, j)| cross(sub(p[i], p[&face[0]]), sub(p[j], p[&face[0]])))
                .fold([0.; 3], add);
            for i in face {
                sums.insert(*i, add(sums[i], n));
            }
        }
        sums.into_iter().map(|(i, n)| (i, unit(n))).collect()
    }
    fn reflected(&self, i: u64, a: usize, tol: f64) -> Result<u64> {
        let p = &self.mesh.vertices;
        let mut q = p[&i];
        q[a] *= -1.;
        self.members
            .iter()
            .map(|&j| (j, length(sub(p[&j], q))))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .filter(|x| x.1 <= tol)
            .map(|x| x.0)
            .ok_or_else(|| format!("no mirror match for {i}").into())
    }
    fn weights(&self, list: &[u64], path: &str, v: &Value) -> Result<Map<u64, f64>> {
        let mut w: Map<_, _> = list.iter().map(|&i| (i, 1.)).collect();
        if let Some(Selection::Weighted { weights, .. }) =
            self.mesh.named_selections.get(&format!("tree/{path}"))
        {
            w = list.iter().copied().zip(weights.iter().copied()).collect();
        }
        let radius = num(v, "falloff", 0.)?;
        if radius < 0. {
            return Err("negative falloff".into());
        }
        let p = &self.mesh.vertices;
        if radius > 0. {
            for &j in self.members {
                if w.contains_key(&j) {
                    continue;
                }
                let t = list
                    .iter()
                    .map(|i| 1. - length(sub(p[i], p[&j])) / radius)
                    .fold(0., f64::max);
                if t > 0. {
                    w.insert(j, t * t * (3. - 2. * t));
                }
            }
        }
        let steps = count(v, "blend", 0)?;
        for k in 1..=steps {
            let near: Ids = w.keys().flat_map(|i| self.adj[i].iter().copied()).collect();
            for i in near {
                w.entry(i).or_insert(1. - k as f64 / (steps + 1) as f64);
            }
        }
        Ok(w)
    }
}
fn save(doc: &mut Document, object: u64, folder: &str, name: &str, mut v: Value) -> Result<Value> {
    if !valid_name(name) {
        return Err("invalid selection name".into());
    }
    let path = format!("objects/{object}/{folder}/{name}");
    v["command"] = json!("selection_define");
    v["name"] = json!(format!("tree/{path}"));
    doc.execute_with_inspection(v, false)?;
    let list = Graph::new(&doc.mesh, object)?.resolve(&path)?;
    Ok(json!({"selection":path,"vertices":list.len()}))
}
fn select(g: &Graph, action: &str, list: &[u64], path: &str, v: &Value) -> Result<Value> {
    let p = &g.mesh.vertices;
    let mut set: Ids = list.iter().copied().collect();
    let a = axis(v["axis"].as_str().unwrap_or("x"))?;
    let tol = num(v, "tolerance", 1e-6)?;
    match action {
        "select-vertices" | "select-edges" | "select-faces" | "select-path" => {
            let mut s = v.clone();
            if action == "select-path" && s.get("closed").is_none() {
                s["closed"] = json!(false);
            }
            s["kind"] = json!(&action[7..]);
            return Ok(s);
        }
        "select-ring" | "select-loop" => {
            let [i, j]: Edge = serde_json::from_value(v["edge"].clone())?;
            if !g.edges.contains_key(&edge(i, j)) {
                return Err("seed edge missing".into());
            }
            if action == "select-ring" {
                let mut found = Set::new();
                let mut todo = vec![edge(i, j)];
                while let Some(e) = todo.pop() {
                    if !found.insert(e) {
                        continue;
                    }
                    for f in &g.edges[&e] {
                        let row = &g.mesh.faces[f];
                        if row.len() == 4 {
                            let r: Vec<_> = row.iter().filter(|x| !e.contains(x)).collect();
                            todo.push(edge(*r[0], *r[1]));
                        }
                    }
                }
                return Ok(json!({"kind":"edges","edges":found}));
            }
            let mut line = vec![i, j];
            let mut closed = false;
            for _ in 0..2 {
                loop {
                    let b = line[line.len() - 1];
                    let prev = line[line.len() - 2];
                    let faces = &g.edges[&edge(prev, b)];
                    let next: Vec<_> = g.adj[&b]
                        .iter()
                        .filter(|&&c| g.edges[&edge(b, c)].iter().all(|f| !faces.contains(f)))
                        .copied()
                        .collect();
                    if next.len() != 1 {
                        break;
                    }
                    if line.contains(&next[0]) {
                        closed = next[0] == line[0];
                        break;
                    }
                    line.push(next[0]);
                }
                if closed {
                    break;
                }
                line.reverse();
            }
            return Ok(json!({"kind":"path","vertices":line,"closed":closed}));
        }
        "select-connected" | "select-grow" | "select-shrink" => {
            if let Some(i) = v["seed"].as_u64() {
                if !g.members.contains(&i) {
                    return Err("unknown seed".into());
                }
                set = Ids::from([i]);
            }
            let mut frontier = set.clone();
            for _ in 0..if action == "select-connected" {
                g.members.len()
            } else {
                count(v, "steps", 1)? as usize
            } {
                if action == "select-shrink" {
                    let old = set.clone();
                    set.retain(|i| g.adj[i].is_subset(&old));
                    continue;
                }
                frontier = frontier
                    .iter()
                    .flat_map(|i| g.adj[i].iter().copied())
                    .filter(|j| !set.contains(j))
                    .collect();
                if frontier.is_empty() {
                    break;
                }
                set.extend(&frontier);
            }
        }
        "select-boundary" => {
            set.retain(|i| g.boundary.contains(i) || g.adj[i].iter().any(|j| !list.contains(j)))
        }
        "select-combine" => {
            let other: Ids = g
                .resolve(v["other"].as_str().ok_or("need --other")?)?
                .into_iter()
                .collect();
            match v["mode"].as_str().unwrap_or("union") {
                "union" => set.extend(other),
                "intersection" => set.retain(|i| other.contains(i)),
                "subtraction" => set.retain(|i| !other.contains(i)),
                _ => return Err("invalid combine mode".into()),
            }
        }
        "select-mirror" => {
            set = list
                .iter()
                .map(|&i| g.reflected(i, a, tol))
                .collect::<Result<_>>()?
        }
        "select-near" => {
            let q = point(&v["point"])?;
            let r = num(v, "radius", tol)?;
            set.retain(|i| length(sub(p[i], q)) <= r)
        }
        "section" => {
            let t = num(v, "at", 0.)?;
            set.retain(|i| (p[i][a] - t).abs() <= tol)
        }
        "select-normal" | "select-curvature" => {
            let n = g.normals(p);
            let lo = num(v, "min", -1.)?;
            let hi = num(v, "max", 1.)?;
            let dir = if action == "select-normal" {
                unit(point(&v["normal"])?)
            } else {
                [0.; 3]
            };
            set.retain(|i| {
                let x = if action == "select-normal" {
                    dot(dir, n[i])
                } else {
                    curvature(g, &n, *i)
                };
                x >= lo && x <= hi
            });
        }
        "select-falloff" => {
            let w = g.weights(list, path, v)?;
            return Ok(
                json!({"kind":"weighted","vertices":w.keys().collect::<Vec<_>>(),"weights":w.values().collect::<Vec<_>>()}),
            );
        }
        _ => return Err("unknown selection command".into()),
    }
    Ok(json!({"kind":"vertices","vertices":set}))
}
fn curvature(g: &Graph, n: &Points, i: u64) -> f64 {
    g.adj[&i].iter().map(|j| 1. - dot(n[&i], n[j])).sum::<f64>() / g.adj[&i].len().max(1) as f64
}
fn triangles(mesh: &Mesh, obj: u64) -> Result<Vec<[P; 3]>> {
    let members = &mesh.objects.get(&obj).ok_or("unknown target")?.vertices;
    let mut out = vec![];
    for (&id, f) in &mesh.faces {
        if members.contains(&f[0]) {
            for t in crate::diagnostics::triangle_indices(mesh, id, f)? {
                out.push(t.map(|k| mesh.vertices[&f[k]]));
            }
        }
    }
    if out.is_empty() {
        return Err("target has no faces".into());
    }
    Ok(out)
}
fn fit_plane(list: &[u64], p: &Points, c: P) -> Result<P> {
    let mut m = [[0.; 3]; 3];
    for i in list {
        let d = sub(p[i], c);
        for j in 0..3 {
            m[j] = add(m[j], mul(d, d[j]));
        }
    }
    let n = (0..3)
        .map(|j| cross(m[j], m[(j + 1) % 3]))
        .max_by(|a, b| length(*a).total_cmp(&length(*b)))
        .unwrap();
    if length(n) < 1e-24 {
        return Err("plane needs non-collinear points".into());
    }
    Ok(mul(n, 1. / length(n)))
}
fn deform(g: &Graph, op: &str, path: &str, list: &[u64], v: &Value) -> Result<Value> {
    for key in v.as_object().unwrap().keys() {
        if !matches!(
            key.as_str(),
            "strength"
                | "axis"
                | "iterations"
                | "pivot"
                | "space"
                | "distance"
                | "delta"
                | "factor"
                | "angle"
                | "limit"
                | "radius"
                | "width"
                | "height"
                | "profile"
                | "target"
                | "pin"
                | "mirror"
                | "blend"
                | "falloff"
                | "preserve_uv"
                | "preserve_boundary"
                | "preserve_volume"
                | "tolerance"
        ) {
            return Err(format!("unknown deformation option {key}").into());
        }
    }
    if v["preserve_volume"] == true && !matches!(op, "relax" | "smooth" | "fair") {
        return Err("volume preservation applies to smoothing only".into());
    }
    if matches!(op, "straighten" | "distribute" | "slide-loop")
        && !matches!(
            g.mesh.named_selections.get(&format!("tree/{path}")),
            Some(Selection::Path { .. })
        )
    {
        return Err("use a named path for this operation".into());
    }
    let mut weights = g.weights(list, path, v)?;
    let base = &g.mesh.vertices;
    let mut p = base.clone();
    let a = axis(v["axis"].as_str().unwrap_or("x"))?;
    let b = (a + 1) % 3;
    let h = (a + 2) % 3;
    let mut dir = [0.; 3];
    dir[a] = 1.;
    let mut pins = Ids::new();
    if let Some(key) = v["pin"].as_str() {
        if key == "endpoints" {
            pins.extend([list[0], list[list.len() - 1]])
        } else {
            pins.extend(g.resolve(key)?)
        }
    }
    if v["preserve_boundary"] == true {
        pins.extend(g.boundary.iter().copied());
        pins.extend(
            list.iter()
                .copied()
                .filter(|i| g.adj[i].iter().any(|j| !weights.contains_key(j))),
        )
    }
    let mut reflected = Map::new();
    if let Some(s) = v["mirror"].as_str() {
        let m = axis(s)?;
        for &i in weights.keys() {
            let j = g.reflected(i, m, num(v, "tolerance", 1e-6)?)?;
            reflected.insert(i, (j, m));
            if pins.contains(&j) || pins.contains(&i) {
                pins.extend([i, j]);
            }
        }
    }
    weights.retain(|i, _| !pins.contains(i));
    let c = if v.get("pivot").is_some() {
        point(&v["pivot"])?
    } else {
        mean(list.iter().map(|i| p[i]))
    };
    let lo: P = std::array::from_fn(|k| list.iter().map(|i| p[i][k]).fold(f64::INFINITY, f64::min));
    let hi: P = std::array::from_fn(|k| {
        list.iter()
            .map(|i| p[i][k])
            .fold(f64::NEG_INFINITY, f64::max)
    });
    let span = sub(hi, lo);
    let radius = num(
        v,
        "radius",
        list.iter().map(|i| length(sub(p[i], c))).sum::<f64>() / list.len() as f64,
    )?;
    let plane = if op == "flatten" && v.get("axis").is_none() {
        fit_plane(list, &p, c)?
    } else {
        dir
    };
    let strength = num(
        v,
        "strength",
        if matches!(op, "smooth" | "fair" | "relax" | "pinch" | "crease") {
            0.35
        } else {
            1.
        },
    )?;
    let distance = num(v, "distance", 0.)?;
    let angle = num(v, "angle", 0.)?.to_radians();
    let factor = num(v, "factor", 1.)?;
    let limit = num(v, "limit", f64::MAX)?;
    if limit < 0. || !(0.0..=1.0).contains(&strength) {
        return Err("invalid limit or strength".into());
    }
    let delta = if let Some(d) = v.get("delta") {
        point(d)?
    } else {
        mul(dir, distance)
    };
    let target = if matches!(op, "project" | "shrinkwrap") {
        triangles(
            g.mesh,
            v["target"].as_u64().ok_or("need --target object ID")?,
        )?
    } else {
        vec![]
    };
    let profile: Vec<P> = if matches!(op, "reshape" | "fit-profile") {
        let rows: Vec<P> = serde_json::from_value(v["profile"].clone())?;
        if rows.len() < 2
            || rows.windows(2).any(|pair| pair[0][0] >= pair[1][0])
            || rows.iter().any(|r| r[1] <= 0. || r[2] <= 0.)
        {
            return Err("expected increasing [station,width,height] rows".into());
        }
        rows
    } else {
        vec![]
    };
    let order: Map<_, _> = list.iter().enumerate().map(|(k, &i)| (i, k)).collect();
    if matches!(op, "straighten" | "distribute")
        && (list.len() < 2 || weights.keys().any(|i| !order.contains_key(i)))
    {
        return Err("need ordered line without expansion".into());
    }
    let iterations = count(v, "iterations", 1)?;
    for _ in 0..iterations {
        let n = g.normals(&p);
        let mut changes = Points::new();
        for (&i, &weight) in &weights {
            let x = p[&i];
            let d = sub(x, c);
            let mut radial = d;
            radial[a] = 0.;
            let t = (x[a] - lo[a]) / span[a].max(1e-12);
            let tangent = |u: P| sub(u, mul(n[&i], dot(u, n[&i])));
            let change = match op {
                "grab" | "section-move" => delta,
                "inflate" => mul(n[&i], distance),
                "bulge" => mul(
                    n[&i],
                    distance * (1. - dot(radial, radial) / radius.max(1e-12).powi(2)).max(0.),
                ),
                "slide" => tangent(delta),
                "slide-loop" => {
                    let neighbors: Vec<_> = g.adj[&i]
                        .iter()
                        .filter(|j| !order.contains_key(j))
                        .collect();
                    let j = neighbors
                        .into_iter()
                        .max_by(|j, k| {
                            ((p[j][a] - x[a]) * factor.signum())
                                .total_cmp(&((p[k][a] - x[a]) * factor.signum()))
                        })
                        .ok_or("no transverse edge")?;
                    if factor.abs() >= 1. || (p[j][a] - x[a]) * factor <= 0. {
                        return Err("need signed factor within (-1,1) and transverse axis".into());
                    }
                    mul(sub(p[j], x), factor.abs())
                }
                "smooth" | "fair" | "relax" => {
                    if g.adj[&i].is_empty() {
                        continue;
                    }
                    let lap = sub(mean(g.adj[&i].iter().map(|j| p[j])), x);
                    if op == "relax" || v["preserve_volume"] == true {
                        tangent(lap)
                    } else if op == "fair" {
                        mul(n[&i], dot(lap, n[&i]))
                    } else {
                        lap
                    }
                }
                "flatten" | "align" => mul(plane, -dot(d, plane)),
                "pinch" => mul(radial, -1.),
                "crease" => sub(mul(dir, -d[a]), mul(n[&i], distance)),
                "round" => sub(mul(unit(d), radius), d),
                "stretch" => mul(dir, d[a] * (factor - 1.)),
                "taper" => mul(radial, t * (factor - 1.)),
                "twist" | "wrap" | "bend" => {
                    let mut q = d;
                    let (u, z, theta, r) = if op == "twist" {
                        (b, h, angle * t, 0.)
                    } else {
                        let r = if op == "wrap" {
                            radius
                        } else {
                            span[a] / angle
                        };
                        if !r.is_finite() || r.abs() < 1e-12 {
                            return Err("need radius or bend angle and extent".into());
                        }
                        (a, b, d[a] / r, r)
                    };
                    let (sin, cos) = theta.sin_cos();
                    let along = if op == "twist" { d[u] } else { 0. };
                    q[u] = along * cos - (d[z] - r) * sin;
                    q[z] = along * sin + (d[z] - r) * cos + r;
                    sub(q, d)
                }
                "section-resize" | "section-shape" | "reshape" | "fit-profile" => {
                    if span[b] * span[h] <= 0. {
                        return Err("section has no transverse span".into());
                    }
                    let (width, height) = if profile.is_empty() {
                        (num(v, "width", span[b])?, num(v, "height", span[h])?)
                    } else {
                        let k = profile
                            .partition_point(|r| r[0] < x[a])
                            .clamp(1, profile.len() - 1);
                        let (l, r) = (profile[k - 1], profile[k]);
                        let f = ((x[a] - l[0]) / (r[0] - l[0])).clamp(0., 1.);
                        (l[1] + f * (r[1] - l[1]), l[2] + f * (r[2] - l[2]))
                    };
                    if width <= 0. || height <= 0. {
                        return Err("positive dimensions required".into());
                    }
                    let mut q = d;
                    if matches!(op, "section-shape" | "fit-profile") {
                        let u = unit(radial);
                        q[b] = u[b] * width / 2.;
                        q[h] = u[h] * height / 2.;
                    } else {
                        q[b] *= width / span[b];
                        q[h] *= height / span[h];
                    }
                    sub(q, d)
                }
                "straighten" | "distribute" => {
                    let start = p[&list[0]];
                    let line = sub(p[&list[list.len() - 1]], start);
                    let f = if op == "distribute" {
                        order[&i] as f64 / (list.len() - 1) as f64
                    } else {
                        dot(sub(x, start), line) / dot(line, line).max(1e-16)
                    };
                    sub(add(start, mul(line, f)), x)
                }
                "project" | "shrinkwrap" => {
                    let nearest = target
                        .iter()
                        .filter_map(|&tri| {
                            if op == "project" {
                                segment_triangle(
                                    sub(x, mul(dir, 1e5)),
                                    add(x, mul(dir, 1e5)),
                                    tri,
                                    1e-10,
                                )
                            } else {
                                Some(closest_triangle(x, tri))
                            }
                        })
                        .map(|q| sub(q, x))
                        .min_by(|u, v| length(*u).total_cmp(&length(*v)))
                        .ok_or("projection missed target")?;
                    add(nearest, mul(n[&i], distance))
                }
                _ => return Err(format!("unknown modeling command {op}").into()),
            };
            changes.insert(i, mul(change, strength * weight));
        }
        let original = changes.clone();
        for (&i, &(j, m)) in &reflected {
            if let Some(&d) = original.get(&i) {
                let mut q = d;
                q[m] *= -1.;
                if let Some(&other) = original.get(&j) {
                    q = mul(add(q, other), 0.5)
                }
                changes.insert(j, q);
            }
        }
        for (i, d) in changes {
            let diff = sub(add(p[&i], d), base[&i]);
            p.insert(
                i,
                add(
                    base[&i],
                    mul(diff, (limit / length(diff).max(1e-16)).min(1.)),
                ),
            );
        }
    }
    let offsets: Vec<_> = g
        .members
        .iter()
        .filter(|i| p[i] != base[i])
        .map(|i| json!({"vertex":i,"delta":sub(p[i],base[i])}))
        .collect();
    if offsets.is_empty() {
        return Err("no vertices changed".into());
    }
    Ok(json!({"command":"move_vertices","object":g.object,"offsets":offsets,"validate_faces":true}))
}
fn measure(g: &Graph, op: &str, list: &[u64], v: &Value) -> Result<(Value, Vec<u64>)> {
    let p = &g.mesh.vertices;
    let n = g.normals(p);
    let a = axis(v["axis"].as_str().unwrap_or("x"))?;
    let low = num(v, "min", f64::NEG_INFINITY)?;
    let high = num(v, "max", f64::INFINITY)?;
    let mut rows = vec![];
    let mut chosen = vec![];
    let target = if op == "inspect-deviation" {
        triangles(g.mesh, v["target"].as_u64().ok_or("need target ID")?)?
    } else {
        vec![]
    };
    let mut max = f64::NEG_INFINITY;
    let mut min = f64::INFINITY;
    for &i in list {
        let near = &g.adj[&i];
        let score = match op {
            "inspect-curvature" => curvature(g, &n, i),
            "inspect-continuity" => near
                .iter()
                .map(|j| dot(n[&i], n[j]).clamp(-1., 1.).acos().to_degrees())
                .fold(0., f64::max),
            "inspect-density" => {
                near.iter().map(|j| length(sub(p[j], p[&i]))).sum::<f64>()
                    / near.len().max(1) as f64
            }
            "inspect-flow" => near.len() as f64,
            "inspect-symmetry" => {
                let mut q = p[&i];
                q[a] *= -1.;
                g.members
                    .iter()
                    .map(|j| length(sub(q, p[j])))
                    .fold(f64::INFINITY, f64::min)
            }
            "inspect-silhouette" => {
                if !g.boundary.contains(&i) && !near.iter().any(|j| n[&i][a] * n[j][a] <= 0.) {
                    continue;
                }
                n[&i][a]
            }
            "inspect-deviation" => target
                .iter()
                .map(|&tri| length(sub(p[&i], closest_triangle(p[&i], tri))))
                .fold(f64::INFINITY, f64::min),
            _ => return Err("unknown inspection".into()),
        };
        if score >= low && score <= high {
            chosen.push(i);
            max = max.max(score);
            min = min.min(score);
            if rows.len() < v["limit"].as_u64().unwrap_or(100) as usize {
                rows.push(json!({"vertex":i,"value":score,"point":p[&i]}))
            }
        }
    }
    Ok((
        json!({"metric":op,"min":min,"max":max,"count":chosen.len(),"items":rows}),
        chosen,
    ))
}
pub(super) fn command(doc: &mut Document, op: &str, path: &str, args: &[&str]) -> Result<Value> {
    if matches!(op,"join"|"decimate"|"inspect-budget"|"material-consolidate"|"atlas-bake"|"pivot-set"|"parent"|"clip-create"|"keyframe"|"clip-sample"|"inspect-motion") {
        let mut v=options(args)?;
        if matches!(op,"join"|"pivot-set"|"parent"|"keyframe"|"inspect-motion") || (op=="decimate"&&path!="objects"){
            let id=path.strip_prefix("objects/").ok_or("expected objects/ID")?.parse::<u64>()?;
            v["id"]=json!(id);
        }else if path!="objects"{return Err("expected objects".into())}
        if matches!(op,"inspect-budget"|"clip-sample"|"inspect-motion"){
            let mut result=crate::production::query(&doc.mesh,op,&v)?;
            if op=="clip-sample" && v["render"].is_object(){
                let mut view=v["render"].clone();
                view["clip"]=v["clip"].clone();
                view["time"]=v["time"].clone();
                result["png_base64"]=doc.capture(&view)?["png_base64"].take();
            }
            return Ok(result)
        }
        if op=="atlas-bake" && let Some(tiles)=v["tiles"].as_array_mut(){
            for tile in tiles{
                if let Some(file)=tile.get("normal_png").and_then(Value::as_str){
                    if tile.get("normal_rgba").is_some() || tile.get("source").is_some() {
                        return Err("normal_png cannot be combined with normal_rgba or source".into());
                    }
                    let image=crate::uv::import_png(&fs::read(file)?)?;
                    if image.width!=image.height{return Err("need a square normal map".into())}
                    tile.as_object_mut().unwrap().remove("normal_png");
                    tile["normal_rgba"]=json!(image.rgba_base64);
                }
            }
        }
        let request=if op=="join"{json!({"command":"object_join","target":v["id"],"objects":v["objects"]})}else{json!({"command":"production_edit","op":op,"options":v})};
        return Ok(doc.execute_with_inspection(request,false)?["operation"].clone())
    }
    if op == "set-guide" && path == "guides" {
        let mut v = options(args)?;
        v["command"] = json!("form_guide_set");
        return Ok(doc.execute_with_inspection(v, false)?["operation"].clone());
    }
    if matches!(op, "loft" | "sweep" | "extrude-polygon" | "revolve" | "uv-unwrap" | "uv-pack") && path == "objects" {
        let mut v = options(args)?;
        v["command"] = json!(op.replace('-', "_"));
        return Ok(doc.execute_with_inspection(v, false)?["operation"].clone());
    }
    let object = path
        .strip_prefix("objects/")
        .and_then(|s| s.split('/').next())
        .ok_or("expected objects/ID")?
        .parse::<u64>()?;
    let g = Graph::new(&doc.mesh, object)?;
    let list = g.resolve(path)?;
    if list.is_empty() {
        return Err("empty selection".into());
    }
    if op.starts_with("select-") || op == "section" {
        let (name, rest) = args.split_first().ok_or("need selection name")?;
        let selection = select(&g, op, &list, path, &options(rest)?)?;
        return save(
            doc,
            object,
            if op == "section" {
                "sections"
            } else {
                "selections"
            },
            name,
            selection,
        );
    }
    let mut v = options(args)?;
    let direct = match op {
        "inspect-surface-region" => Some("surface_region"),
        "extract-surface" => Some("extract_surface"),
        "profile-perimeter" => Some("profile_perimeter"),
        "cut-panel" => Some("object_separate_faces"),
        "delete-object" => Some("object_delete"),
        "sculpt-profile" => Some("sculpt_profile"),
        "shade-smooth" => Some("shade_smooth"),
        "duplicate" => Some("object_duplicate"),
        "rotate-object" => Some("object_rotate"),
        "color" => Some("vertex_color_set"),
        "subdivision" => Some("subdivision_surface"),
        "uv-project" => Some("uv_project"),
        _ => None,
    };
    if let Some(command) = direct {
        if path != format!("objects/{object}") {
            return Err("expected a whole object path".into());
        }
        if op == "cut-panel" && !v["panel"].is_object() {
            return Err("cut-panel requires --panel".into());
        }
        if op == "delete-object" && !args.is_empty() {
            return Err("delete-object takes only an object path".into());
        }
        if op == "subdivision" {
            v["source"] = json!(object);
        } else {
            v["object"] = json!(object);
        }
        v["command"] = json!(command);
        let result = doc.execute_with_inspection(v, false)?;
        return if op == "inspect-surface-region" { Ok(result) } else { Ok(result["operation"].clone()) };
    }
    if op.starts_with("inspect-") {
        let save_as = v.as_object_mut().unwrap().remove("save");
        let (mut report, chosen) = match op {
            "inspect-clearance" => {
                let scope = match doc.mesh.named_selections.get(&format!("tree/{path}")) {
                    Some(Selection::Faces { faces }) => json!({"faces":faces}),
                    Some(_) => return Err("clearance requires an object or face set".into()),
                    None => json!({"object":object}),
                };
                let target = v["target"].as_u64().ok_or("need target ID")?;
                (
                    doc.execute_with_inspection(
                        json!({"command":"measure_clearance","a":scope,"b":{"object":target}}),
                        false,
                    )?,
                    vec![],
                )
            }
            "inspect-intersections" | "inspect-section" | "inspect-flow"
                if op != "inspect-flow" || v.get("guide").is_some() =>
            {
                if path != format!("objects/{object}") {
                    return Err("native inspection requires an object path".into());
                }
                v["object"] = json!(object);
                v["command"] = json!(match op {
                    "inspect-intersections" => {
                        v["spatial"] = json!(true);
                        "inspect_defects"
                    }
                    "inspect-section" => "inspect_section",
                    _ => "inspect_edge_flow",
                });
                (doc.execute_with_inspection(v, false)?, vec![])
            }
            _ => measure(&g, op, &list, &v)?,
        };
        if let Some(name) = save_as {
            if chosen.is_empty() {
                return Err("inspection produced no selectable vertices".into());
            }
            report["saved"] = save(
                doc,
                object,
                "selections",
                name.as_str().ok_or("need save name")?,
                json!({"kind":"vertices","vertices":chosen}),
            )?;
        }
        return Ok(report);
    }
    let command = match op {
        "bridge" | "bridge-loops" => "bridge_loops",
        "insert-loop" => "insert_edge_loop",
        "dissolve" => "dissolve_edges",
        "bevel" => "bevel_edges",
        "extrude-region" => "extrude",
        "inset-region" => "inset_region",
        "fill" => "create_face",
        "replace-region" => "replace_patch",
        "create-opening" => "delete_faces",
        "reroute-flow" => "reroute_edge_flow",
        "thicken" => "thicken",
        "weld" => "weld_coincident",
        "loft" => "loft",
        "sweep" => "sweep",
        _ => {
            if v["space"].as_str().is_some_and(|s| s != "object") {
                return Err("only object space supported".into());
            }
            let request = deform(&g, op, path, &list, &v)?;
            let max_delta = request["offsets"]
                .as_array()
                .unwrap()
                .iter()
                .map(|o| point(&o["delta"]).map(length))
                .collect::<Result<Vec<_>>>()?
                .into_iter()
                .fold(0., f64::max);
            let result = doc.execute_with_inspection(request, false)?;
            return Ok(
                json!({"operation":op,"selection":path,"moved":result["operation"]["moved_vertices"],"max_delta":max_delta}),
            );
        }
    };
    if let Some(sel) = doc.mesh.named_selections.get(&format!("tree/{path}")) {
        match (op, sel) {
            ("insert-loop", Selection::Edges { edges }) => v["edge"] = json!(edges[0]),
            ("bevel" | "dissolve", Selection::Edges { edges }) => v["edges"] = json!(edges),
            ("fill", Selection::Path { .. }) => v["vertices"] = json!(list),
            ("bridge" | "bridge-loops" | "loft", Selection::Path { .. }) => {
                let other = g.resolve(v["other"].as_str().ok_or("need --other")?)?;
                v.as_object_mut().unwrap().remove("other");
                v["loops"] = json!([list, other]);
            }
            ("sweep", Selection::Path { .. }) => {
                v["path"] = json!(
                    list.iter()
                        .map(|i| doc.mesh.vertices[i])
                        .collect::<Vec<_>>()
                )
            }
            (
                "extrude-region" | "inset-region" | "create-opening" | "replace-region"
                | "reroute-flow",
                Selection::Faces { faces },
            ) => v["faces"] = json!(faces),
            _ => return Err("incompatible selection kind for topology operation".into()),
        }
    }
    if op == "create-opening" && v.get("remove_orphan_vertices").is_none() {
        v["remove_orphan_vertices"] = json!(true)
    }
    if op != "sweep" {
        v["object"] = json!(object)
    }
    v["command"] = json!(command);
    Ok(doc.execute_with_inspection(v, false)?["operation"].clone())
}

// Only selected points move. Their incident faces and one-ring neighbors are in the route index.
pub(super) fn local_deform(op: &str, args: &[String]) -> bool {
    matches!(
        op,
        "grab"
            | "inflate"
            | "relax"
            | "smooth"
            | "fair"
            | "flatten"
            | "pinch"
            | "crease"
            | "bulge"
            | "round"
            | "slide"
            | "align"
            | "section-resize"
            | "section-shape"
            | "section-move"
            | "stretch"
            | "twist"
            | "bend"
            | "taper"
            | "wrap"
            | "reshape"
            | "fit-profile"
    ) && args.first().is_none_or(|s| s.starts_with("--"))
        && !args
            .iter()
            .any(|s| matches!(s.as_str(), "--pin" | "--mirror" | "--blend" | "--falloff"))
}
