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
    let object = mesh.objects.get(&id).ok_or("unknown object")?;
    let frame = Frame::parse(mesh, request)?;
    let distances: BTreeMap<_, _> = object
        .vertices
        .iter()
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
        .filter(|face| object.vertices.contains(&face[0]))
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
            let contour: Vec<_> = path.into_iter().map(|key| points[&key]).collect();
            (contour, closed)
        })
        .collect();
    let bounds = paths
        .iter()
        .flat_map(|(path, _)| path.iter().copied())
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
        "contours":paths.iter().map(|(points, closed)| json!({"points":points,"closed":closed})).collect::<Vec<_>>(),
    });
    if let Some([min, max]) = bounds {
        let width = max[0] - min[0];
        let depth = max[1] - min[1];
        result["width"] = json!(width);
        result["depth"] = json!(depth);
        if request["svg"].as_bool() == Some(true) {
            let pad = width.max(depth) * 0.05;
            let mut svg = format!(
                "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"640\" height=\"480\" viewBox=\"{} {} {} {}\" fill=\"none\" stroke=\"black\" stroke-width=\"{}\">",
                min[0] - pad,
                -max[1] - pad,
                width + 2.0 * pad,
                depth + 2.0 * pad,
                pad * 0.08
            );
            for (path, closed) in paths {
                let element = if closed { "polygon" } else { "polyline" };
                write!(svg, "<{element} points=\"").unwrap();
                for [x, y] in path {
                    write!(svg, "{x},{} ", -y).unwrap();
                }
                svg.push_str("\"/>");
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
