use crate::{Mesh, View, geometry::*, render, surface};
use serde_json::{Value, json};
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};

type Vertex = u64;

pub(super) struct Plan {
    pub weights: BTreeMap<Vertex, f64>,
    pub held: BTreeSet<Vertex>,
    pub affected_faces: BTreeSet<u64>,
    pub rails: [Vec<Vertex>; 4],
    corners: [Vertex; 4],
}

#[derive(Clone, Copy, PartialEq)]
struct Step(f64, Vertex);

impl Eq for Step {}

impl Ord for Step {
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .0
            .total_cmp(&self.0)
            .then_with(|| other.1.cmp(&self.1))
    }
}

impl PartialOrd for Step {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

struct Opening {
    graph: BTreeMap<Vertex, BTreeSet<Vertex>>,
    boundary: BTreeMap<Vertex, BTreeSet<Vertex>>,
    faces: BTreeSet<u64>,
}

impl Opening {
    fn new(mesh: &Mesh, object: u64) -> Result<Self, String> {
        let owner = mesh.objects.get(&object).ok_or("unknown opening object")?;
        let owned: BTreeSet<_> = owner.vertices.iter().copied().collect();
        let mut graph = BTreeMap::<Vertex, BTreeSet<Vertex>>::new();
        let mut boundary = BTreeMap::<Vertex, BTreeSet<Vertex>>::new();
        let mut edges = BTreeMap::new();
        let mut faces = BTreeSet::new();
        for (&id, face) in &mesh.faces {
            if !face.iter().all(|v| owned.contains(v)) {
                continue;
            }
            faces.insert(id);
            for (&a, &b) in face.iter().zip(face.iter().cycle().skip(1)) {
                graph.entry(a).or_default().insert(b);
                graph.entry(b).or_default().insert(a);
                *edges.entry((a.min(b), a.max(b))).or_insert(0) += 1;
            }
        }
        for ((a, b), count) in edges {
            if count == 1 {
                boundary.entry(a).or_default().insert(b);
                boundary.entry(b).or_default().insert(a);
            }
        }
        Ok(Self {
            graph,
            boundary,
            faces,
        })
    }

    fn snap(&self, mesh: &Mesh, view: &View, request: &Value) -> Result<[Vertex; 4], String> {
        let anchors: [[f64; 2]; 4] = serde_json::from_value(request["anchors"].clone())
            .map_err(|_| "anchors must be four ordered [x,y] capture pixels")?;
        let options = render::Options::parse(
            &json!({"width":view.camera.width,"height":view.camera.height}),
        )?;
        let max_pixels = request.get("snap_pixels").map_or(Ok(14.0), |value| {
            value
                .as_f64()
                .filter(|n| n.is_finite() && *n > 0.0 && *n <= 64.0)
                .ok_or("snap_pixels must be in (0,64]")
        })?;
        let depths = render::capture_depths(mesh, view, &options)?;
        let (width, height) = (options.width as i32, options.height as i32);
        let mut corners = [0; 4];
        for (slot, [x, y]) in anchors.into_iter().enumerate() {
            if !(0.0..width as f64).contains(&x) || !(0.0..height as f64).contains(&y) {
                return Err(format!(
                    "opening anchor {} is outside the capture",
                    slot + 1
                ));
            }
            let mut candidates = Vec::new();
            for &id in self.boundary.keys() {
                let Some(&[px, py, pz]) = view.points.get(&id) else {
                    continue;
                };
                let distance = (px - x).hypot(py - y);
                if distance > max_pixels {
                    continue;
                }
                let (u, v) = (px.floor() as i32, py.floor() as i32);
                let visible = (-1..=1).any(|dy| {
                    (-1..=1).any(|dx| {
                        let (u, v) = (u + dx, v + dy);
                        if !(0..width).contains(&u) || !(0..height).contains(&v) {
                            return false;
                        }
                        let depth = depths[(v * width + u) as usize];
                        !depth.is_finite() || pz + pz.abs().max(1.0) * 1e-4 >= depth
                    })
                });
                if visible {
                    candidates.push((distance, id));
                }
            }
            candidates.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
            let &(distance, id) = candidates
                .first()
                .ok_or_else(|| format!("no visible boundary near anchor {}", slot + 1))?;
            if candidates
                .get(1)
                .is_some_and(|next| next.0 - distance < 0.35)
            {
                return Err(format!(
                    "opening anchor {} is ambiguous; use a closer view",
                    slot + 1
                ));
            }
            corners[slot] = id;
        }
        Ok(corners)
    }

    fn rails(&self, corners: [Vertex; 4]) -> Result<[Vec<Vertex>; 4], String> {
        if corners.into_iter().collect::<BTreeSet<_>>().len() != 4 {
            return Err("opening needs four distinct corners".into());
        }
        let start = corners[0];
        let neighbors = self
            .boundary
            .get(&start)
            .filter(|v| v.len() == 2)
            .ok_or("opening must be one simple boundary loop")?;
        let mut ring = vec![start];
        let (mut previous, mut current) = (start, *neighbors.first().unwrap());
        let mut seen = BTreeSet::from([start]);
        while current != start {
            if !seen.insert(current) || ring.len() >= 4096 {
                return Err(
                    "opening boundary is not a simple loop of at most 4096 vertices".into(),
                );
            }
            ring.push(current);
            let next = self
                .boundary
                .get(&current)
                .filter(|v| v.len() == 2)
                .and_then(|v| v.iter().find(|&&id| id != previous))
                .ok_or("opening must be one simple boundary loop")?;
            (previous, current) = (current, *next);
        }
        let ordered = |ring: &[Vertex]| {
            ring.iter()
                .copied()
                .filter(|id| corners.contains(id))
                .collect::<Vec<_>>()
        };
        if ordered(&ring) != corners {
            ring[1..].reverse();
        }
        if ordered(&ring) != corners {
            return Err("the four corners must follow one opening in perimeter order".into());
        }
        let mut cuts = [0; 5];
        for index in 1..4 {
            cuts[index] = ring.iter().position(|id| *id == corners[index]).unwrap();
        }
        cuts[4] = ring.len();
        ring.push(start);
        Ok(std::array::from_fn(|i| {
            ring[cuts[i]..=cuts[i + 1]].to_vec()
        }))
    }

    fn plan(&self, mesh: &Mesh, corners: [Vertex; 4], request: &Value) -> Result<Plan, String> {
        let radius = request["blend_radius"]
            .as_f64()
            .filter(|n| n.is_finite() && *n > 0.0)
            .ok_or("blend_radius must be positive in world units")?;
        let rails = self.rails(corners)?;
        let ring: BTreeSet<_> = rails.iter().flatten().copied().collect();
        let mut weights = BTreeMap::new();
        for &id in &rails[0] {
            weights.insert(id, 0.0);
        }
        for &id in &rails[2] {
            weights.insert(id, 1.0);
        }
        for i in [1, 3] {
            let rail = &rails[i];
            let mut lengths = vec![0.0];
            for edge in rail.windows(2) {
                lengths.push(
                    lengths.last().unwrap()
                        + length(sub(mesh.vertices[&edge[1]], mesh.vertices[&edge[0]])),
                );
            }
            let total = *lengths.last().unwrap();
            if !total.is_finite() || total <= 1e-12 {
                return Err("side rail has zero usable length".into());
            }
            for (&id, distance) in rail.iter().zip(lengths) {
                let t = distance / total;
                weights.insert(id, if i == 1 { t } else { 1.0 - t });
            }
        }
        let extra: BTreeSet<Vertex> = request
            .get("pinned")
            .map(|ids| serde_json::from_value(ids.clone()))
            .transpose()
            .map_err(|_| "pinned must be vertex IDs")?
            .unwrap_or_default();
        for &id in &extra {
            if !self.graph.contains_key(&id) {
                return Err(format!("pin {id} is outside the opening object"));
            }
            if weights.get(&id).is_some_and(|w| *w > 0.0) {
                return Err(format!("pin {id} conflicts with a moving rail"));
            }
        }
        let mut held: BTreeSet<_> = rails[0].iter().copied().collect();
        held.extend(extra);
        held.extend(
            self.boundary
                .keys()
                .filter(|id| !ring.contains(id))
                .copied(),
        );
        let mut distances = BTreeMap::new();
        let mut queue = BinaryHeap::new();
        for (&id, &weight) in &weights {
            if weight <= 0.0 {
                continue;
            }
            let cost = (1.0 - weight) * radius;
            distances.insert(id, cost);
            queue.push(Step(cost, id));
        }
        while let Some(Step(cost, id)) = queue.pop() {
            if cost > distances[&id] {
                continue;
            }
            for &next in &self.graph[&id] {
                if ring.contains(&next) || held.contains(&next) {
                    continue;
                }
                let distance = cost + length(sub(mesh.vertices[&id], mesh.vertices[&next]));
                if distance >= radius || distances.get(&next).is_some_and(|old| distance >= *old) {
                    continue;
                }
                distances.insert(next, distance);
                queue.push(Step(distance, next));
            }
        }
        for (id, distance) in distances {
            if !ring.contains(&id) {
                weights.insert(id, 1.0 - distance / radius);
            }
        }
        weights.retain(|_, weight| *weight > 0.0);
        if weights.len() > 16_384 {
            return Err("opening influence exceeds 16384 vertices; reduce blend_radius".into());
        }
        let affected_faces: BTreeSet<_> = self
            .faces
            .iter()
            .copied()
            .filter(|id| mesh.faces[id].iter().any(|v| weights.contains_key(v)))
            .collect();
        let impact: BTreeSet<_> = affected_faces
            .iter()
            .flat_map(|id| mesh.faces[id].iter().copied())
            .collect();
        held.retain(|id| ring.contains(id) || impact.contains(id));
        held.extend(impact.into_iter().filter(|id| !weights.contains_key(id)));
        Ok(Plan {
            weights,
            held,
            affected_faces,
            rails,
            corners,
        })
    }
}

fn object(request: &Value) -> Result<u64, String> {
    request["object"]
        .as_u64()
        .ok_or_else(|| "opening object is required".into())
}

fn corners(request: &Value) -> Result<[Vertex; 4], String> {
    serde_json::from_value(request["corners"].clone())
        .map_err(|_| "corners must be four ordered boundary vertex IDs".into())
}

pub(super) fn inspect(
    mesh: &Mesh,
    view: &View,
    request: &Value,
    revision: u64,
) -> Result<Value, String> {
    let object = object(request)?;
    let opening = Opening::new(mesh, object)?;
    let anchors = request.get("anchors").is_some();
    if anchors == request.get("corners").is_some() {
        return Err("give either capture anchors or resolved corners".into());
    }
    let corners = if anchors {
        opening.snap(mesh, view, request)?
    } else {
        corners(request)?
    };
    let plan = opening.plan(mesh, corners, request)?;
    let mut receipt = render::opening_preview(mesh, view, &plan)?;
    receipt["revision"] = json!(revision);
    receipt["object"] = json!(object);
    receipt["corners"] = json!(plan.corners);
    receipt["rails"] = json!({"hold":plan.rails[0],"side_1":plan.rails[1],"move":plan.rails[2],"side_2":plan.rails[3]});
    receipt["held"] = json!(plan.held);
    receipt["weights"] = json!(plan.weights);
    receipt["affected_faces"] = json!(plan.affected_faces);
    Ok(receipt)
}

pub(super) fn rake(mesh: &mut Mesh, request: &Value) -> Result<Value, String> {
    if request["revision"].as_u64().is_none() {
        return Err("rake_opening requires the inspected revision".into());
    }
    let object = object(request)?;
    let opening = Opening::new(mesh, object)?;
    let plan = opening.plan(mesh, corners(request)?, request)?;
    let angle = request["degrees"]
        .as_f64()
        .filter(|n| n.is_finite() && n.abs() > 0.0 && n.abs() <= 30.0)
        .ok_or("degrees must be nonzero and within +/-30")?;
    let pivot = mesh.vertices[&plan.corners[0]];
    let line = sub(mesh.vertices[&plan.corners[1]], pivot);
    let span = length(line);
    if span <= 1e-12 || !span.is_finite() {
        return Err("hinge endpoints must differ".into());
    }
    let axis = mul(line, 1.0 / span);
    let angular_offsets: Vec<_> = plan
        .weights
        .iter()
        .map(|(&id, &weight)| {
            let point = sub(mesh.vertices[&id], pivot);
            let radians = (angle * weight).to_radians();
            let (sine, cosine) = radians.sin_cos();
            let delta = add(
                mul(sub(point, mul(axis, dot(point, axis))), cosine - 1.0),
                mul(cross(axis, point), sine),
            );
            json!({"vertex":id,"delta":delta})
        })
        .collect();
    let before = mesh.clone();
    let mut receipt = surface::move_vertices(
        mesh,
        &json!({"object":object,"offsets":angular_offsets,"validate_faces":true}),
    )?;
    for &face in &plan.affected_faces {
        let ids = &mesh.faces[&face];
        let triangles = crate::diagnostics::triangle_indices(&before, face, ids)?;
        for [a, b, c] in triangles {
            let normal = |source: &Mesh| {
                let [u, v, w] = [a, b, c].map(|i| source.vertices[&ids[i]]);
                cross(sub(v, u), sub(w, u))
            };
            let old = normal(&before);
            let new = normal(mesh);
            if dot(old, new) <= 0.0 || length(new) < length(old) * 0.10 {
                return Err(format!(
                    "rake would invert or nearly collapse an affected triangle of face {face}"
                ));
            }
        }
    }
    receipt["held"] = json!(plan.held);
    receipt["affected_faces"] = json!(plan.affected_faces);
    receipt["degrees"] = json!(angle);
    Ok(receipt)
}
