use crate::geometry::{add, cross, dot, length, lerp, mul, sub};
use crate::{Mesh, normals, surface, vector};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

type Point = [f64; 3];
type Node = (u64, u64);
type Segment = (Node, Node);

struct Frame {
    origin: Point,
    normal: Point,
    width: Point,
    depth: Point,
}

fn unit(point: Point) -> Result<Point, String> {
    let magnitude = length(point);
    if !magnitude.is_finite() || magnitude <= 1e-12 {
        return Err("section axes must be finite and nonzero".into());
    }
    Ok(point.map(|component| component / magnitude))
}

impl Frame {
    fn parse(mesh: &Mesh, request: &Value) -> Result<Self, String> {
        let origin = match (request.get("origin"), request.get("landmark")) {
            (Some(origin), None) => vector(origin)?,
            (None, Some(landmark)) => crate::landmarks::resolve(mesh, landmark)?,
            _ => return Err("provide either origin or landmark".into()),
        };
        let normal = unit(vector(&request["normal"])?)?;
        let hint = unit(vector(&request["width_axis"])?)?;
        let depth =
            unit(cross(normal, hint)).map_err(|_| "width_axis must differ from the normal")?;
        let width = cross(depth, normal);
        Ok(Self {
            origin,
            normal,
            width,
            depth,
        })
    }

    fn project(&self, point: Point) -> [f64; 2] {
        let relative = sub(point, self.origin);
        [dot(relative, self.width), dot(relative, self.depth)]
    }
}

fn edge<T: Ord + Copy>(a: T, b: T) -> (T, T) {
    (a.min(b), a.max(b))
}

fn trace(segments: BTreeSet<Segment>) -> Vec<(Vec<Node>, bool)> {
    let mut neighbors = BTreeMap::<Node, BTreeSet<Node>>::new();
    for (a, b) in segments {
        neighbors.entry(a).or_default().insert(b);
        neighbors.entry(b).or_default().insert(a);
    }

    let mut paths = Vec::new();
    let mut remaining = BTreeSet::new();
    let mut endpoints = BTreeSet::new();
    for (&node, adjacent) in &neighbors {
        remaining.insert(node);
        if adjacent.len() != 2 {
            endpoints.insert(node);
        }
    }

    while let Some(&start) = endpoints.first().or_else(|| remaining.first()) {
        let mut path = vec![start];
        let mut current = start;
        let mut closed = false;
        while let Some(next) = neighbors.get_mut(&current).unwrap().pop_first() {
            neighbors.get_mut(&next).unwrap().remove(&current);
            for node in [current, next] {
                if neighbors[&node].is_empty() {
                    remaining.remove(&node);
                    endpoints.remove(&node);
                }
            }

            if next == start {
                closed = true;
                break;
            }
            path.push(next);
            if endpoints.contains(&next) {
                break;
            }
            current = next;
        }
        paths.push((path, closed));
    }
    paths
}

pub(super) fn inspect(mesh: &Mesh, request: &Value, revision: u64) -> Result<Value, String> {
    let id = request["object"].as_u64().ok_or("object must be an ID")?;
    let frame = Frame::parse(mesh, request)?;
    let neighbors: Vec<u64> = request
        .get("neighbors")
        .map(|v| serde_json::from_value(v.clone()))
        .transpose()
        .map_err(|_| "neighbors must be object IDs")?
        .unwrap_or_default();
    if neighbors.len() > 31 {
        return Err("provide at most 31 neighbors".into());
    }
    let explode = request.get("explode").map_or(Ok(0.0), |v| {
        v.as_f64()
            .filter(|x| *x >= 0.0)
            .ok_or("explode must be nonnegative")
    })?;
    let mut layers = BTreeMap::new();
    let mut owners = BTreeMap::new();
    for (index, part) in std::iter::once(id).chain(neighbors).enumerate() {
        let object = mesh.objects.get(&part).ok_or("unknown object")?;
        if layers.insert(part, index).is_some() {
            return Err("section objects must be distinct".into());
        }
        owners.extend(object.vertices.iter().map(|v| (*v, part)));
    }
    let distances: BTreeMap<_, _> = owners
        .keys()
        .map(|&id| {
            let distance = dot(sub(mesh.vertices[&id], frame.origin), frame.normal);
            let snapped = if distance.abs() <= 1e-9 {
                0.0
            } else {
                distance
            };
            (id, snapped)
        })
        .collect();
    if distances.values().any(|distance| !distance.is_finite()) {
        return Err("section distances must be finite".into());
    }

    let mut points = BTreeMap::new();
    let mut segments = BTreeSet::new();
    let mut coplanar = BTreeMap::<Segment, usize>::new();
    for face in mesh
        .faces
        .values()
        .filter(|face| owners.contains_key(&face[0]))
    {
        for triangle in normals::triangles(mesh, face) {
            let vertices = triangle.map(|index| face[index]);
            let depths = vertices.map(|vertex| distances[&vertex]);
            if depths == [0.0; 3] {
                for index in 0..3 {
                    let a = vertices[index];
                    let b = vertices[(index + 1) % 3];
                    points.insert((a, a), frame.project(mesh.vertices[&a]));
                    *coplanar.entry(edge((a, a), (b, b))).or_default() += 1;
                }
                continue;
            }

            let mut hits = Vec::new();
            for index in 0..3 {
                let a = vertices[index];
                let b = vertices[(index + 1) % 3];
                let d = distances[&a];
                let e = distances[&b];
                if d == 0.0 {
                    hits.push((a, a));
                    points
                        .entry((a, a))
                        .or_insert_with(|| frame.project(mesh.vertices[&a]));
                }
                if (d < 0.0 && e > 0.0) || (d > 0.0 && e < 0.0) {
                    let key = edge(a, b);
                    hits.push(key);
                    points.entry(key).or_insert_with(|| {
                        frame.project(lerp(mesh.vertices[&a], mesh.vertices[&b], d / (d - e)))
                    });
                }
            }
            if let [a, b] = hits.as_slice() {
                segments.insert(edge(*a, *b));
            }
        }
    }
    segments.extend(
        coplanar
            .into_iter()
            .filter_map(|(segment, count)| (count == 1).then_some(segment)),
    );

    let paths: Vec<_> = trace(segments)
        .into_iter()
        .map(|(path, closed)| {
            let owner = owners[&path[0].0];
            let contour: Vec<_> = path.into_iter().map(|key| points[&key]).collect();
            (contour, closed, owner)
        })
        .collect();
    let bounds = paths
        .iter()
        .flat_map(|(path, _, _)| path.iter().copied())
        .fold(None, |bounds, point| {
            let [min, max]: [[f64; 2]; 2] = bounds.unwrap_or([point, point]);
            Some([
                std::array::from_fn(|i| min[i].min(point[i])),
                std::array::from_fn(|i| max[i].max(point[i])),
            ])
        });
    let mut result = json!({
        "object":id,"revision":revision,"origin":frame.origin,"normal":frame.normal,
        "width_axis":frame.width,"depth_axis":frame.depth,"bounds":bounds,
        "contours":paths.iter().map(|(points, closed, owner)| json!({"points":points,"closed":closed,"object":owner})).collect::<Vec<_>>(),
    });
    if let Some(value) = request.get("probe") {
        let x = value.as_f64().ok_or("probe must be a width coordinate")?;
        let mut hits = Vec::new();
        let mut coincident = false;
        for (index, (path, closed, owner)) in paths.iter().enumerate() {
            let count = if *closed { path.len() } else { path.len() - 1 };
            for i in 0..count {
                let [a, b] = path[i];
                let [c, d] = path[(i + 1) % path.len()];
                if a == c {
                    coincident |= a == x;
                    continue;
                }
                if x >= a.min(c) && x <= a.max(c) {
                    hits.push((b + (d - b) * ((x - a) / (c - a)), *owner, index));
                }
            }
        }
        hits.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
        hits.dedup_by(|a, b| a.1 == b.1 && a.2 == b.2 && (a.0 - b.0).abs() < 1e-9);
        let crossings: Vec<_> = hits
            .iter()
            .enumerate()
            .map(|(i, &(depth, object, contour))| {
                let spacing = i.checked_sub(1).map(|j| depth - hits[j].0);
                json!({"object":object,"contour":contour,"depth":depth,"spacing":spacing})
            })
            .collect();
        result["probe"] = json!({"width":x,"crossings":crossings,"coincident_edge":coincident});
    }
    if let Some([min, max]) = bounds {
        let width = max[0] - min[0];
        let depth = max[1] - min[1];
        result["width"] = json!(width);
        result["depth"] = json!(depth);
        if request["svg"].as_bool() == Some(true) {
            let pad = width.max(depth) * 0.05;
            let spread = explode * (layers.len() - 1) as f64;
            if !(max[1] + spread + pad).is_finite() {
                return Err("exploded view exceeds numeric range".into());
            }
            let mut svg = format!(
                "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"640\" height=\"480\" viewBox=\"{} {} {} {}\" fill=\"none\" stroke=\"black\" stroke-width=\"{}\">",
                min[0] - pad,
                -max[1] - pad - spread,
                width + 2.0 * pad,
                depth + 2.0 * pad + spread,
                pad * 0.08
            );
            for (path, closed, owner) in paths {
                let layer = layers[&owner];
                let shift = explode * layer as f64;
                if layers.len() > 1 {
                    let hue = layer * 137 % 360;
                    write!(
                        svg,
                        r#"<g stroke="hsl({hue},68%,38%)"><title>Object {owner}</title>"#
                    )
                    .unwrap();
                }
                let element = if closed { "polygon" } else { "polyline" };
                write!(svg, "<{element} points=\"").unwrap();
                for [x, y] in path {
                    write!(svg, "{x},{} ", -y - shift).unwrap();
                }
                svg.push_str("\"/>");
                if layers.len() > 1 {
                    svg.push_str("</g>");
                }
            }
            svg.push_str("</svg>");
            result["svg"] = json!(svg);
        }
    }
    Ok(result)
}

pub(super) fn shape(mesh: &mut Mesh, request: &Value) -> Result<Value, String> {
    let frame = Frame::parse(mesh, request)?;
    let id = request["object"].as_u64().ok_or("object must be an ID")?;
    let object = mesh.objects.get(&id).ok_or("unknown object")?;
    let vertices: Vec<u64> = serde_json::from_value(request["vertices"].clone())
        .map_err(|_| "vertices must contain vertex IDs")?;
    if let Some(bend) = request.get("bend") {
        for key in ["width_scale", "depth_scale", "depth_offset"] {
            if request.get(key).is_some() {
                return Err(format!("bend preserves sections, remove {key}"));
            }
        }
        return transport(mesh, id, &vertices, frame, bend);
    }
    let parameter = |key: &str, default| {
        request.get(key).map_or(Ok(default), |value| {
            value
                .as_f64()
                .filter(|value| value.is_finite())
                .ok_or_else(|| format!("{key} must be finite"))
        })
    };
    let width_scale = parameter("width_scale", 1.0)?;
    let depth_scale = parameter("depth_scale", 1.0)?;
    let depth_offset = parameter("depth_offset", 0.0)?;
    if width_scale <= 0.0 || depth_scale <= 0.0 {
        return Err("section scales must be positive".into());
    }

    let mut offsets = Vec::with_capacity(vertices.len());
    for vertex in vertices {
        if !object.vertices.contains(&vertex) {
            return Err(format!("vertex {vertex} does not belong to object {id}"));
        }
        let [width, depth] = frame.project(mesh.vertices[&vertex]);
        let delta = add(
            mul(frame.width, width * (width_scale - 1.0)),
            mul(frame.depth, depth * (depth_scale - 1.0) + depth_offset),
        );
        offsets.push(json!({"vertex":vertex,"delta":delta}));
    }
    surface::move_vertices(mesh, &json!({"object":id,"offsets":offsets}))
}

// The shortest rotation between tangents transports the section without axial twist.
fn transport_width(from: Point, to: Point, width: Point) -> Result<Point, String> {
    let k = cross(from, to);
    let divisor = 1. + dot(from, to);
    if divisor < 1e-8 {
        return Err("path reverses direction, add intermediate stations".into());
    }
    let turn = cross(k, width);
    unit(add(add(width, turn), mul(cross(k, turn), 1. / divisor)))
}

fn path_frames(frame: &Frame, path: &Value) -> Result<Vec<(f64, Frame)>, String> {
    let points: Vec<Point> =
        serde_json::from_value(path.clone()).map_err(|_| "path requires XYZ stations")?;
    if !(2..=4096).contains(&points.len()) || length(sub(points[0], frame.origin)) > 1e-8 {
        return Err("provide 2..4096 path points starting at the section origin".into());
    }
    let mut stations = Vec::new();
    let mut distance = 0.;
    let mut normal = frame.normal;
    let mut width = frame.width;
    for (i, &origin) in points.iter().enumerate() {
        if i > 0 {
            let delta = sub(origin, points[i - 1]);
            distance += length(delta);
            let mut tangent = unit(delta)?;
            if let Some(&next) = points.get(i + 1) {
                tangent = unit(add(tangent, unit(sub(next, origin))?))?;
            }
            width = transport_width(normal, tangent, width)?;
            normal = tangent;
        }
        stations.push((
            distance,
            Frame {
                origin,
                normal,
                width,
                depth: cross(normal, width),
            },
        ));
    }
    Ok(stations)
}

fn transport(
    mesh: &mut Mesh,
    id: u64,
    vertices: &[u64],
    frame: Frame,
    bend: &Value,
) -> Result<Value, String> {
    let span = bend["length"]
        .as_f64()
        .filter(|s| *s > 1e-12)
        .ok_or("bend.length must be positive")?;
    let radians = |v: &Value| {
        v.as_f64()
            .map(f64::to_radians)
            .ok_or("angles must be numbers")
    };
    let roll = bend
        .get("roll_degrees")
        .map(radians)
        .transpose()?
        .unwrap_or(0.);
    let (angle, stations) = match (bend.get("angle_degrees"), bend.get("path")) {
        (Some(v), None) => (radians(v)?, Vec::new()),
        (None, Some(path)) => (0., path_frames(&frame, path)?),
        _ => return Err("bend needs either angle_degrees or path".into()),
    };
    let mut offsets = Vec::new();
    for vertex in vertices {
        if !mesh.objects[&id].vertices.contains(vertex) {
            return Err("bend vertex outside object".into());
        }
        let p = mesh.vertices[vertex];
        let d = dot(sub(p, frame.origin), frame.normal);
        let u = d / span;
        if !(-1e-8..=1.00000001).contains(&u) {
            return Err("vertex outside bend length".into());
        }
        let (center, width, depth) = if let Some((total, _)) = stations.last() {
            let s = total * u.clamp(0., 1.);
            let i = stations
                .partition_point(|(t, _)| *t < s)
                .clamp(1, stations.len() - 1);
            let (a, start) = &stations[i - 1];
            let (b, end) = &stations[i];
            let t = (s - a) / (b - a);
            let normal = unit(lerp(start.normal, end.normal, t))?;
            let width = transport_width(start.normal, normal, start.width)?;
            (
                lerp(start.origin, end.origin, t),
                width,
                cross(normal, width),
            )
        } else {
            let theta = angle * u;
            let (sin, cos) = theta.sin_cos();
            let (along, across) = if angle.abs() < 1e-10 {
                (d, 0.)
            } else {
                (
                    span * sin / angle,
                    span * 2. * (theta / 2.).sin().powi(2) / angle,
                )
            };
            let center = add(
                frame.origin,
                add(mul(frame.normal, along), mul(frame.width, across)),
            );
            (
                center,
                sub(mul(frame.width, cos), mul(frame.normal, sin)),
                frame.depth,
            )
        };
        let [x, y] = frame.project(p);
        let (s, c) = (roll * u).sin_cos();
        if angle * (c * x - s * y) >= span {
            return Err("section crosses bend center, increase radius".into());
        }
        let target = add(
            center,
            add(mul(width, c * x - s * y), mul(depth, s * x + c * y)),
        );
        let delta = if d == 0. { [0.; 3] } else { sub(target, p) };
        offsets.push(json!({"vertex":vertex,"delta":delta}));
    }
    surface::move_vertices(
        mesh,
        &json!({"object":id,"offsets":offsets,"validate_faces":true}),
    )
}
