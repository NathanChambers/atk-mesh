use crate::{Mesh, cleanup, geometry::*, normals, shaping, surface_ops, vector};
use serde_json::{Value, json};
use spade::{ConstrainedDelaunayTriangulation, Point2, Triangulation};
use std::collections::{BTreeMap, BTreeSet};

type Point = [f64; 3];
type Edge = (u64, u64);
type Net = ConstrainedDelaunayTriangulation<Point2<f64>>;

pub(super) fn validate_normals(mesh: &Mesh) -> Result<(), String> {
    for (id, values) in &mesh.panel_normals {
        let face = mesh.faces.get(id).ok_or("unknown panel shading face")?;
        if face.len() != values.len() || mesh.flat_faces.contains(id) {
            return Err("invalid panel shading corners".into());
        }
        if values.iter().any(|&n| (length(n) - 1.).abs() > 1e-6) {
            return Err("panel shading normals must be unit length".into());
        }
    }
    Ok(())
}

pub(super) fn reconcile(previous: &Mesh, mesh: &mut Mesh) {
    if mesh.panel_normals.is_empty() {
        return;
    }
    let mut changed = BTreeSet::new();
    for (id, obj) in &mesh.objects {
        if let Some(old) = previous.objects.get(id) {
            if obj.smooth_angle != old.smooth_angle || obj.area_weighted != old.area_weighted {
                changed.extend(obj.vertices.iter().copied());
            }
        }
    }
    mesh.panel_normals.retain(|id, _| {
        let Some(face) = mesh.faces.get(id) else {
            return false;
        };
        if mesh.flat_faces.contains(id) {
            return false;
        }
        if !previous.panel_normals.contains_key(id) {
            return true;
        }
        if previous.faces.get(id) != Some(face) {
            return false;
        }
        !face
            .iter()
            .any(|v| changed.contains(v) || previous.vertices.get(v) != mesh.vertices.get(v))
    });
}

fn edge(a: u64, b: u64) -> Edge {
    (a.min(b), a.max(b))
}

struct Frame {
    x: Point,
    y: Point,
    normal: Point,
}

impl Frame {
    fn new(panel: &Value) -> Result<Self, String> {
        let normal = normals::unit(vector(&panel["normal"])?);
        if normal == [0.; 3] {
            return Err("panel normal must be nonzero".into());
        }
        let up = if normal[1].abs() < 0.9 {
            [0., 1., 0.]
        } else {
            [0., 0., 1.]
        };
        let x = normals::unit(cross(up, normal));
        Ok(Self {
            x,
            y: cross(normal, x),
            normal,
        })
    }

    fn project(&self, point: Point) -> Point {
        [dot(point, self.x), dot(point, self.y), 0.]
    }
}

struct Triangle {
    ids: [u64; 3],
    corners: [usize; 3],
    points: [Point; 3],
    normal: Point,
    area: f64,
}

impl Triangle {
    fn weights(&self, p: Point) -> Point {
        let [a, b, c] = self.points;
        let u = cross(sub(b, p), sub(c, p))[2] / self.area;
        let v = cross(sub(c, p), sub(a, p))[2] / self.area;
        [u, v, 1. - u - v]
    }

    fn clip(&self, a: Point, b: Point) -> Option<(f64, f64)> {
        let mut lo = 0_f64;
        let mut hi = 1_f64;
        for (u, v) in self.weights(a).into_iter().zip(self.weights(b)) {
            if u < 0. && v < 0. {
                return None;
            }
            if u < 0. {
                lo = lo.max(u / (u - v));
            }
            if v < 0. {
                hi = hi.min(u / (u - v));
            }
        }
        (hi - lo > 1e-10).then_some((lo, hi))
    }
}

fn validate_outline(points: &[Point]) -> Result<(), String> {
    let path: Vec<_> = points.iter().map(|p| [p[0], p[1]]).collect();
    shaping::polygon_triangles(&path).map_err(|e| format!("invalid panel outline: {e}"))?;
    Ok(())
}

fn offsets(
    frame: &Frame,
    triangles: &[Triangle],
    mut path: Vec<Point>,
    gap: f64,
    open: bool,
) -> Result<[Vec<Point>; 2], String> {
    validate_outline(&path)?;
    let n = path.len();
    let area: f64 = (0..n).map(|i| cross(path[i], path[(i + 1) % n])[2]).sum();
    if area < 0. {
        path.reverse();
    }
    let mut rings = [Vec::with_capacity(n), Vec::with_capacity(n)];
    for (i, &p) in path.iter().enumerate() {
        let facet = triangles
            .iter()
            .find(|t| {
                dot(t.normal, frame.normal) >= 0.05 && t.weights(p).iter().all(|&v| v >= -1e-9)
            })
            .map(|t| t.normal);
        let normal = match facet {
            Some(normal) => normal,
            None if open => frame.normal,
            None => return Err("panel guide misses the front-facing surface".into()),
        };
        // Lift each projected tangent into the facet before offsetting in metres.
        let inward = |direction| {
            let slope = dot(direction, normal) / dot(frame.normal, normal);
            let tangent = sub(direction, mul(frame.normal, slope));
            normals::unit(cross(normal, tangent))
        };
        let world = |q: Point| add(mul(frame.x, q[0]), mul(frame.y, q[1]));
        let a = inward(world(sub(p, path[(i + n - 1) % n])));
        let b = inward(world(sub(path[(i + 1) % n], p)));
        let (a, b) = if open && i == 0 {
            (b, b)
        } else if open && i + 1 == n {
            (a, a)
        } else {
            (a, b)
        };
        let divisor = 1. + dot(a, b);
        if divisor < 0.1 {
            return Err("panel corner too sharp for a stable offset".into());
        }
        let shift = frame.project(mul(add(a, b), 0.5 * gap / divisor));
        rings[0].push(add(p, shift));
        rings[1].push(sub(p, shift));
    }
    for ring in &rings {
        validate_outline(ring)?;
    }
    Ok(rings)
}

#[derive(Default)]
struct Rim {
    // A guide sample or a crossing of a particular guide segment and mesh edge.
    crossings: BTreeMap<(usize, Edge), u64>,
    next: BTreeMap<u64, u64>,
}

impl Rim {
    fn point(
        &mut self,
        mesh: &mut Mesh,
        t: &Triangle,
        p: Point,
        segment: usize,
        sample: Option<usize>,
    ) -> Result<u64, String> {
        let w = t.weights(p);
        for (i, &weight) in w.iter().enumerate() {
            if weight >= 1. - 1e-10 {
                return Ok(t.ids[i]);
            }
        }
        let key = if let Some(index) = sample {
            (index, (0, 0))
        } else {
            let i = w
                .iter()
                .position(|v| v.abs() < 1e-8)
                .ok_or("unstable edge crossing")?;
            (segment, edge(t.ids[(i + 1) % 3], t.ids[(i + 2) % 3]))
        };
        let mut position = [0.; 3];
        for (id, weight) in t.ids.iter().zip(w) {
            position = add(position, mul(mesh.vertices[id], weight));
        }
        if let Some(&id) = self.crossings.get(&key) {
            if length(sub(position, mesh.vertices[&id])) > 1e-8 {
                return Err("panel projection hits multiple surface layers".into());
            }
            return Ok(id);
        }
        let id = mesh.add_vertex(position)?;
        self.crossings.insert(key, id);
        Ok(id)
    }

    fn ordered(&self, open: bool) -> Result<Vec<u64>, String> {
        if open {
            let targets: BTreeSet<_> = self.next.values().copied().collect();
            let mut current = *self
                .next
                .keys()
                .find(|id| !targets.contains(id))
                .ok_or("expected an open cut")?;
            let mut path = vec![current];
            for _ in 0..self.next.len() {
                current = *self
                    .next
                    .get(&current)
                    .ok_or("disconnected panel boundary")?;
                path.push(current);
            }
            if self.next.contains_key(&current) {
                return Err("cyclic panel boundary".into());
            }
            return Ok(path);
        }
        let start = *self.next.keys().next().ok_or("empty cut")?;
        let mut path = vec![];
        let mut current = start;
        for _ in 0..self.next.len() {
            path.push(current);
            current = *self
                .next
                .get(&current)
                .ok_or("panel crosses an opening or silhouette")?;
            if current == start {
                break;
            }
        }
        if current != start || path.len() != self.next.len() {
            return Err("expected one closed cut per rim".into());
        }
        Ok(path)
    }
}

fn split_triangle(
    mesh: &mut Mesh,
    frame: &Frame,
    t: &Triangle,
    rings: &[Vec<Point>; 2],
    rims: &mut [Rim; 2],
    open: bool,
) -> Result<Option<Vec<[u64; 3]>>, String> {
    let mut cuts = Vec::new();
    for (path, rim) in rings.iter().zip(rims) {
        for (i, &a) in path.iter().enumerate().take(path.len() - usize::from(open)) {
            let j = (i + 1) % path.len();
            let b = path[j];
            let Some((lo, hi)) = t.clip(a, b) else {
                continue;
            };
            let u = rim.point(mesh, t, lerp(a, b, lo), i, (lo < 1e-10).then_some(i))?;
            let v = rim.point(mesh, t, lerp(a, b, hi), i, (hi > 1. - 1e-10).then_some(j))?;
            if u == v {
                continue;
            }
            if rim.next.insert(u, v).is_some_and(|other| other != v) {
                return Err("branching cut; use a single visible sheet".into());
            }
            cuts.push((u, v));
        }
    }

    if cuts.is_empty() {
        return Ok(None);
    }
    let mut net = Net::new();
    let mut ids = Vec::new();
    let mut handles = BTreeMap::new();
    let vertices = t
        .ids
        .into_iter()
        .chain(cuts.iter().flat_map(|&(a, b)| [a, b]));
    for id in vertices {
        if handles.contains_key(&id) {
            continue;
        }
        let p = frame.project(mesh.vertices[&id]);
        let handle = net
            .insert(Point2::new(p[0], p[1]))
            .map_err(|_| "invalid panel coordinates")?;
        if handle.index() != ids.len() {
            return Err("overlapping panel cuts".into());
        }
        handles.insert(id, handle);
        ids.push(id);
    }
    for (a, b) in cuts {
        let (u, v) = (handles[&a], handles[&b]);
        if !net.can_add_constraint(u, v) {
            return Err("panel gap overlaps itself".into());
        }
        net.add_constraint(u, v);
        if !net.exists_constraint(u, v) {
            return Err("unresolved panel constraint".into());
        }
    }
    let mut fragments = Vec::new();
    for cell in net.inner_faces() {
        let vertices = cell.vertices().map(|v| ids[v.index()]);
        let [a, b, c] = vertices.map(|id| mesh.vertices[&id]);
        let area = dot(cross(sub(b, a), sub(c, a)), frame.normal);
        // Collinear points along the old triangle edge can round outside its hull.
        if area > t.area * 1e-12 {
            fragments.push(vertices);
        }
    }
    Ok(Some(fragments))
}

type Edges = BTreeMap<Edge, Vec<(u64, u64, u64)>>;

fn interior(
    mesh: &Mesh,
    edges: &Edges,
    rim: &Rim,
    path: &[u64],
    open: bool,
) -> Result<BTreeSet<u64>, String> {
    let mut boundary = Rim::default();
    let mut pending = Vec::new();
    let mut outside = Vec::new();
    for (&a, &b) in &rim.next {
        let pair = edges
            .get(&edge(a, b))
            .filter(|v| v.len() == 2)
            .ok_or("cut must lie inside a single sheet")?;
        for &(id, start, _) in pair {
            if start == a {
                pending.push(id);
            } else {
                outside.push(id);
            }
        }
    }
    let mut seen = BTreeSet::new();
    while let Some(id) = pending.pop() {
        if !seen.insert(id) {
            continue;
        }
        let face = &mesh.faces[&id];
        for (i, &a) in face.iter().enumerate() {
            let b = face[(i + 1) % face.len()];
            if rim.next.get(&a) == Some(&b) {
                continue;
            }
            let pair = &edges[&edge(a, b)];
            if open && pair.len() == 1 {
                if boundary.next.insert(a, b).is_some() {
                    return Err("branching sheet boundary".into());
                }
                continue;
            }
            if pair.len() != 2 {
                return Err("panel includes an open boundary".into());
            }
            pending.extend(pair.iter().map(|v| v.0).filter(|&f| f != id));
        }
    }
    if seen.is_empty() || outside.iter().any(|id| seen.contains(id)) {
        return Err("cut does not enclose a panel".into());
    }
    if open {
        let free = boundary.ordered(true)?;
        if free.first() != path.last() || free.last() != path.first() {
            return Err("panel must terminate on one continuous sheet boundary".into());
        }
    }
    Ok(seen)
}

fn spacing(mesh: &Mesh, paths: [&[u64]; 2], open: bool) -> Result<Value, String> {
    // Use ordered IDs so this works both before and after thickening remaps the insert.
    let counts = paths.map(|path| path.len() - usize::from(open));
    let edges = paths.map(|path| {
        let count = path.len() - usize::from(open);
        path.iter().copied().zip(path.iter().copied().cycle().skip(1)).take(count)
    });
    if counts[0].saturating_mul(counts[1]) > 4_000_000 {
        return Err("panel clearance exceeds four million edge pairs".into());
    }
    let mut minimum = f64::INFINITY;
    let mut maximum = 0_f64;
    for (i, path) in paths.iter().enumerate() {
        for (index, &a) in path.iter().enumerate() {
            let p = mesh.vertices[&a];
            let mut nearest = f64::INFINITY;
            for (c, d) in edges[1 - i].clone() {
                let start = mesh.vertices[&c];
                let end = mesh.vertices[&d];
                if i == 0 && index < counts[0] {
                    let b = path[(index + 1) % path.len()];
                    let (u, v) = closest_segments(p, mesh.vertices[&b], start, end);
                    minimum = minimum.min(length(sub(u, v)));
                }
                let line = sub(end, start);
                let t = (dot(sub(p, start), line) / dot(line, line)).clamp(0., 1.);
                nearest = nearest.min(length(sub(p, lerp(start, end, t))));
            }
            maximum = maximum.max(nearest);
        }
    }
    Ok(json!({"minimum":minimum,"max_vertex_to_opposite_rim":maximum}))
}

pub(super) fn cut(mesh: &mut Mesh, request: &Value) -> Result<Value, String> {
    if request.get("parts").is_some() {
        return Err("choose panel or parts".into());
    }
    let source = surface_ops::object(mesh, request)?;
    let panel = &request["panel"];
    let gap = panel["gap"]
        .as_f64()
        .filter(|v| *v > 0.)
        .ok_or("panel gap must be positive")?;
    let frame = Frame::new(panel)?;
    let name = panel["guide"].as_str().ok_or("panel needs a guide name")?;
    let open = match panel.get("to_boundary") {
        None => false,
        Some(value) => value.as_bool().ok_or("to_boundary must be boolean")?,
    };
    let guide = mesh
        .form_guides
        .get(name)
        .filter(|g| g.closed != open)
        .ok_or(if open {
            "to_boundary needs an open form guide"
        } else {
            "panel needs a closed form guide"
        })?;
    let samples = guide.samples();
    if samples.len() > 1024 {
        return Err("use at most 1024 sampled panel points".into());
    }
    let offset = panel.get("offset").map(vector).transpose()?.unwrap_or([0.;3]);
    let path: Vec<_> = samples.into_iter().map(|p| frame.project(add(p,offset))).collect();
    let object = &mesh.objects[&source];
    if mesh.rig.is_some()
        || object
            .vertices
            .iter()
            .any(|v| mesh.vertex_colors.contains_key(v))
    {
        return Err("cut panels before rigging or vertex painting".into());
    }

    let smooth = object.smooth_angle.is_some_and(|a| a > 0.);
    let mut triangles = Vec::new();
    let mut groups = Vec::new();
    for (&id, face) in &mesh.faces {
        if !object.vertices.contains(&face[0]) {
            continue;
        }
        let start = triangles.len();
        for corners in normals::triangles(mesh, face) {
            let ids = corners.map(|i| face[i]);
            let [a, b, c] = ids.map(|i| mesh.vertices[&i]);
            let area_vector = cross(sub(b, a), sub(c, a));
            let points = ids.map(|i| frame.project(mesh.vertices[&i]));
            triangles.push(Triangle {
                ids,
                corners,
                points,
                normal: normals::unit(area_vector),
                area: dot(area_vector, frame.normal),
            });
        }
        groups.push((id, start..triangles.len()));
    }
    if triangles.len().saturating_mul(path.len()) > 60_000_000 {
        return Err("use fewer panel samples or a smaller source".into());
    }
    let rings = offsets(&frame, &triangles, path, gap, open)?;
    let original_normals = smooth.then(|| normals::corners(mesh));
    let mut touched = BTreeSet::new();
    let mut rims = [Rim::default(), Rim::default()];
    let mut replaced = Vec::new();
    for (id, range) in groups {
        let mut fragments = Vec::new();
        let mut changed = false;
        for t in &triangles[range] {
            if dot(t.normal, frame.normal) < 0.05 {
                fragments.push((t, t.ids));
                continue;
            }
            if let Some(pieces) = split_triangle(mesh, &frame, t, &rings, &mut rims, open)? {
                fragments.extend(pieces.into_iter().map(|piece| (t, piece)));
                changed = true;
            } else {
                fragments.push((t, t.ids));
            }
        }
        if !changed {
            continue;
        }
        if mesh.uvs.contains_key(&id) || mesh.face_textures.contains_key(&id) {
            return Err("cut panels before mapping the affected faces".into());
        }
        replaced.push(id);
        touched.extend(mesh.faces[&id].iter().copied());
        for (parent, triangle) in fragments {
            let new = mesh.add_face(triangle.to_vec())?;
            if mesh.flat_faces.contains(&id) {
                mesh.flat_faces.insert(new);
            } else if let Some(original) = &original_normals {
                let values = triangle.map(|v| {
                    if let Some(i) = parent.ids.iter().position(|&id| id == v) {
                        return original[&id][parent.corners[i]];
                    }
                    let weights = parent.weights(frame.project(mesh.vertices[&v]));
                    let mut normal = [0.; 3];
                    for (index, w) in parent.corners.into_iter().zip(weights) {
                        normal = add(normal, mul(original[&id][index], w));
                    }
                    normals::unit(normal)
                });
                mesh.panel_normals.insert(new, values.to_vec());
            }
        }
    }
    let mut inner = rims[0].ordered(open)?;
    let outer = rims[1].ordered(open)?;
    let vertices = &mut mesh.objects.get_mut(&source).unwrap().vertices;
    vertices.extend(&inner);
    vertices.extend(&outer);
    for id in &replaced {
        mesh.faces.remove(id);
        mesh.flat_faces.remove(id);
        mesh.panel_normals.remove(id);
    }
    if let Some(original) = original_normals {
        for (id, values) in original {
            if let Some(face) = mesh.faces.get(&id) {
                if !mesh.flat_faces.contains(&id) && face.iter().any(|v| touched.contains(v)) {
                    mesh.panel_normals.insert(id, values);
                }
            }
        }
    }
    let edges = surface_ops::edges(mesh, Some(source));
    let inside = interior(mesh, &edges, &rims[0], &inner, open)?;
    let envelope = interior(mesh, &edges, &rims[1], &outer, open)?;
    if !inside.is_subset(&envelope) {
        return Err("panel offsets cross".into());
    }
    let removed: Vec<_> = envelope.difference(&inside).copied().collect();
    for id in &removed {
        mesh.panel_normals.remove(id);
        mesh.flat_faces.remove(id);
    }
    let measured = spacing(mesh, [&inner, &outer], open)?;
    cleanup::delete_faces(
        mesh,
        &json!({"object":source,"faces":removed,"remove_orphan_vertices":true}),
    )?;
    let existing: BTreeSet<_> = mesh.vertices.keys().copied().collect();
    mesh.objects
        .get_mut(&source)
        .unwrap()
        .vertices
        .retain(|id| existing.contains(id));
    let mut part = json!({"name":panel["name"],"faces":inside});
    if let Some(origin) = panel.get("origin") {
        part["origin"] = json!(add(vector(origin)?,offset));
    }
    let mut result = cleanup::separate(mesh, &json!({"object":source,"parts":[part]}))?;
    if let Some(spec) = panel.get("fit") {
        result["fit"] = crate::panel_fit::build(mesh, spec, source, &outer, frame.normal, open)?;
        if let Some(remap) = result["fit"]["thicken"]["vertex_remap"].as_object() {
            for vertex in &mut inner {
                *vertex = remap.get(&vertex.to_string()).and_then(Value::as_u64).ok_or("missing front rim vertex")?;
            }
        }
        result["fit"]["measured"] = if spec["inset"].as_f64().unwrap_or(0.) > 0. {
            spacing(mesh, [&inner, &outer], open)?
        } else {
            measured.clone()
        };
    }
    result["panel"] = json!({"closed":!open,"inner":inner,"outer":outer,"gap":gap,"measured":measured,"guide":name,"split_faces":replaced.len()});
    result["faces_removed"] = json!(removed.len() + replaced.len());
    Ok(result)
}
