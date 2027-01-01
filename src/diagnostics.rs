use crate::{Mesh, geometry::*, normals};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap};

#[derive(Clone, Serialize, Deserialize)]
pub struct Allowance {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub faces: Option<[u64; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub regions: Option<[u64; 2]>,
    pub reason: String,
}

#[derive(Clone)]
pub(super) struct Triangle {
    pub face: u64,
    pub object: u64,
    pub points: [[f64; 3]; 3],
    pub min: [f64; 3],
    pub max: [f64; 3],
}

pub(super) fn triangle_indices(mesh: &Mesh, id: u64, face: &[u64]) -> Result<Vec<[usize; 3]>, String> {
    let normal = normals::face(mesh, face);
    let axis = (0..3)
        .max_by(|a, b| normal[*a].abs().total_cmp(&normal[*b].abs()))
        .unwrap();
    let points: Vec<_> = face.iter().map(|v| {
        [mesh.vertices[v][(axis + 1) % 3], mesh.vertices[v][(axis + 2) % 3]]
    }).collect();
    crate::shaping::polygon_triangles(&points)
        .map_err(|error| format!("cannot triangulate face {id}: {error}"))
}

pub(super) fn triangles(mesh: &Mesh, faces: &BTreeSet<u64>) -> Result<Vec<Triangle>, String> {
    let owners: BTreeMap<_, _> = mesh
        .objects
        .iter()
        .flat_map(|(id, o)| o.vertices.iter().map(move |v| (*v, *id)))
        .collect();
    let mut triangles = vec![];
    for id in faces {
        let face = mesh.faces.get(id).ok_or("unknown face")?;
        for indices in triangle_indices(mesh, *id, face)? {
            let points = indices.map(|i| mesh.vertices[&face[i]]);
            let min =
                std::array::from_fn(|a| points.iter().map(|p| p[a]).fold(f64::INFINITY, f64::min));
            let max = std::array::from_fn(|a| {
                points
                    .iter()
                    .map(|p| p[a])
                    .fold(f64::NEG_INFINITY, f64::max)
            });
            triangles.push(Triangle {
                face: *id,
                object: owners[&face[0]],
                points,
                min,
                max,
            });
        }
    }
    Ok(triangles)
}

pub(super) fn faces(mesh: &Mesh, request: &Value) -> Result<BTreeSet<u64>, String> {
    if request.get("object").is_some() && request.get("objects").is_some() {
        return Err("use object or objects, not both".into());
    }
    if request.get("faces").is_some() && request.get("region").is_some() {
        return Err("use faces or region, not both".into());
    }
    let explicit: Option<BTreeSet<u64>> = request
        .get("faces")
        .map(|v| serde_json::from_value(v.clone()).map_err(|_| "faces must be IDs"))
        .transpose()?;
    let objects: Option<BTreeSet<u64>> = if let Some(object) = request.get("object") {
        Some(BTreeSet::from([object
            .as_u64()
            .ok_or("object must be an ID")?]))
    } else {
        request
            .get("objects")
            .map(|v| serde_json::from_value(v.clone()).map_err(|_| "objects must be IDs"))
            .transpose()?
    };
    if objects
        .as_ref()
        .is_some_and(|ids| ids.iter().any(|id| !mesh.objects.contains_key(id)))
    {
        return Err("unknown object".into());
    }
    let region = request
        .get("region")
        .map(|v| v.as_str().ok_or("region must be a name"))
        .transpose()?;
    let region_faces = region
        .map(|name| {
            crate::construction::named(mesh, name).map(|id| mesh.components[&id].faces.clone())
        })
        .transpose()?;
    let selected = explicit
        .or(region_faces)
        .unwrap_or_else(|| mesh.faces.keys().copied().collect());
    if selected.iter().any(|id| !mesh.faces.contains_key(id)) {
        return Err("unknown face".into());
    }
    Ok(selected
        .into_iter()
        .filter(|id| {
            objects.as_ref().is_none_or(|owners| {
                owners
                    .iter()
                    .any(|o| mesh.objects[o].vertices.contains(&mesh.faces[id][0]))
            })
        })
        .collect())
}

// Each vertex has exactly one owner and faces cannot cross object boundaries.
// Linking to the smaller seed preserves the old traversal's component order.
struct ComponentIndex {
    parents: HashMap<u64, u64>,
    count: usize,
}

impl ComponentIndex {
    fn new(vertices: impl Iterator<Item = u64>) -> Self {
        let parents: HashMap<_, _> = vertices.map(|id| (id, id)).collect();
        Self { count: parents.len(), parents }
    }

    fn seed(&mut self, mut vertex: u64) -> u64 {
        while self.parents[&vertex] != vertex {
            let parent = self.parents[&vertex];
            let grandparent = self.parents[&parent];
            self.parents.insert(vertex, grandparent);
            vertex = grandparent;
        }
        vertex
    }

    fn connect(&mut self, a: u64, b: u64) {
        let a = self.seed(a);
        let b = self.seed(b);
        if a != b {
            self.parents.insert(a.max(b), a.min(b));
            self.count -= 1;
        }
    }

    fn groups(&mut self, vertices: &BTreeSet<u64>) -> BTreeMap<u64, BTreeSet<u64>> {
        let mut groups = BTreeMap::<_, BTreeSet<_>>::new();
        for &vertex in vertices {
            let seed = self.seed(vertex);
            groups.entry(seed).or_default().insert(vertex);
        }
        groups
    }

    fn details(&mut self, mesh: &Mesh) -> Vec<Value> {
        let mut faces_by_seed = HashMap::<_, Vec<_>>::new();
        for (&id, face) in &mesh.faces {
            let seed = self.seed(face[0]);
            faces_by_seed.entry(seed).or_default().push(id);
        }

        let mut groups = Vec::with_capacity(self.count);
        for (id, object) in &mesh.objects {
            for (seed, vertices) in self.groups(&object.vertices) {
                let faces = faces_by_seed.remove(&seed).unwrap_or_default();
                groups.push(json!({
                    "object":id, "seed_vertex":seed, "vertex_count":vertices.len(),
                    "face_count":faces.len(), "faces":faces,
                    "bounds":crate::construction::bounds(mesh, &vertices)
                }));
            }
        }
        groups
    }
}

pub(super) fn components(mesh: &Mesh, object: u64) -> Vec<BTreeSet<u64>> {
    let vertices = &mesh.objects[&object].vertices;
    let mut index = ComponentIndex::new(vertices.iter().copied());
    for face in mesh.faces.values() {
        if index.parents.contains_key(&face[0]) {
            for &vertex in &face[1..] {
                index.connect(face[0], vertex);
            }
        }
    }
    index.groups(vertices).into_values().collect()
}

pub(super) fn connected_components(adjacency: &BTreeMap<u64, BTreeSet<u64>>) -> Vec<BTreeSet<u64>> {
    let mut remaining: BTreeSet<_> = adjacency.keys().copied().collect();
    let mut groups = vec![];
    while let Some(seed) = remaining.first().copied() {
        let mut pending = vec![seed];
        let mut group = BTreeSet::new();
        while let Some(id) = pending.pop() {
            if remaining.remove(&id) {
                group.insert(id);
                pending.extend(&adjacency[&id]);
            }
        }
        groups.push(group);
    }
    groups
}

pub(super) fn topology(mesh: &Mesh) -> Value {
    topology_report(mesh, true)
}

pub(super) fn topology_summary(mesh: &Mesh) -> Value {
    topology_report(mesh, false)
}

fn topology_report(mesh: &Mesh, details: bool) -> Value {
    let edges = crate::surface_ops::edges(mesh, None);
    let mut components = ComponentIndex::new(mesh.vertices.keys().copied());
    let mut edge_findings = Vec::new();
    let mut vertex_owners = HashMap::new();
    let mut non_manifold = 0;
    let mut inconsistent = 0;
    let mut boundary = 0;
    for (&(a, b), owners) in &edges {
        components.connect(a, b);
        let kind = match owners.as_slice() {
            [_] => {
                boundary += 1;
                continue;
            }
            [left, right] if left.1 == right.1 => {
                inconsistent += 1;
                "inconsistent_winding"
            }
            [_, _, _, ..] => {
                non_manifold += 1;
                "non_manifold_edge"
            }
            _ => continue,
        };
        if !details {
            continue;
        }

        if vertex_owners.is_empty() {
            for (&object, part) in &mesh.objects {
                vertex_owners.extend(part.vertices.iter().map(|&id| (id, object)));
            }
        }
        edge_findings.push(json!({
            "kind":kind, "vertices":[a,b], "faces":owners.iter().map(|item|item.0).collect::<Vec<_>>(),
            "objects":[vertex_owners[&a]], "location":lerp(mesh.vertices[&a],mesh.vertices[&b],0.5),
            "limitation":"edge incidence; vertex fan validation is separate"
        }));
    }
    drop(vertex_owners);

    let (loops, branching) = crate::surface_ops::boundaries_from_edges(edges);
    let mut result = json!({
        "non_manifold_edges":non_manifold, "inconsistent_winding_edges":inconsistent,
        "vertex_fans":"not_checked", "boundary_edges":boundary, "boundary_loops":loops.len(),
        "branching_boundary_vertices":branching, "disconnected_components":components.count,
        "self_intersections":"not_checked"
    });
    if details {
        result["edge_findings"] = Value::Array(edge_findings);
        result["components"] = Value::Array(components.details(mesh));
    }
    result
}

fn coplanar_overlap(
    a: [[f64; 3]; 3],
    b: [[f64; 3]; 3],
    normal: [f64; 3],
    epsilon: f64,
) -> Option<[f64; 3]> {
    let axis = (0..3)
        .max_by(|a, b| normal[*a].abs().total_cmp(&normal[*b].abs()))
        .unwrap();
    let project = |p: [f64; 3]| [p[(axis + 1) % 3], p[(axis + 2) % 3]];
    let clip = b.map(project);
    let mut polygon: Vec<_> = a.iter().copied().map(project).collect();
    let cross2 = |a: [f64; 2], b: [f64; 2], c: [f64; 2]| {
        (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
    };
    let sign = if cross2(clip[0], clip[1], clip[2]) >= 0.0 {
        1.0
    } else {
        -1.0
    };
    for i in 0..3 {
        let p = clip[i];
        let q = clip[(i + 1) % 3];
        let input = polygon;
        polygon = vec![];
        if input.is_empty() {
            break;
        }
        let mut previous = *input.last().unwrap();
        let mut d0 = cross2(p, q, previous) * sign;
        for current in input {
            let d1 = cross2(p, q, current) * sign;
            // Endpoints on the clipping line are already retained. Recomputing them
            // can turn a shared edge into a sliver with nonzero area.
            if (d0 < 0.0 && d1 > 0.0) || (d0 > 0.0 && d1 < 0.0) {
                let t = d0 / (d0 - d1);
                polygon.push([
                    previous[0] + t * (current[0] - previous[0]),
                    previous[1] + t * (current[1] - previous[1]),
                ]);
            }
            if d1 >= 0.0 {
                polygon.push(current);
            }
            previous = current;
            d0 = d1;
        }
    }
    if polygon.len() < 3 {
        return None;
    }
    let area: f64 = (1..polygon.len() - 1)
        .map(|i| cross2(polygon[0], polygon[i], polygon[i + 1]))
        .sum();
    if area.abs() <= epsilon * epsilon {
        return None;
    }
    let p: [f64; 2] = std::array::from_fn(|axis| {
        polygon.iter().map(|p| p[axis]).sum::<f64>() / polygon.len() as f64
    });
    let mut result = a[0];
    result[(axis + 1) % 3] = p[0];
    result[(axis + 2) % 3] = p[1];
    result[axis] = a[0][axis]
        - ((result[(axis + 1) % 3] - a[0][(axis + 1) % 3]) * normal[(axis + 1) % 3]
            + (result[(axis + 2) % 3] - a[0][(axis + 2) % 3]) * normal[(axis + 2) % 3])
            / normal[axis];
    Some(result)
}

pub(super) fn contact(a: &Triangle, b: &Triangle, epsilon: f64) -> Option<(&'static str, [f64; 3])> {
    if (0..3).any(|i| a.min[i] > b.max[i] + epsilon || b.min[i] > a.max[i] + epsilon) {
        return None;
    }
    let na = crate::normals::unit(cross(
        sub(a.points[1], a.points[0]),
        sub(a.points[2], a.points[0]),
    ));
    let nb = crate::normals::unit(cross(
        sub(b.points[1], b.points[0]),
        sub(b.points[2], b.points[0]),
    ));
    if length(cross(na, nb)) < 1e-9
        && b.points
            .iter()
            .all(|p| dot(sub(*p, a.points[0]), na).abs() <= epsilon)
    {
        return coplanar_overlap(a.points, b.points, na, epsilon)
            .map(|point| ("coplanar_overlap", point));
    }
    for (first, second) in [(a, b), (b, a)] {
        for i in 0..3 {
            if let Some(point) = segment_triangle(
                first.points[i],
                first.points[(i + 1) % 3],
                second.points,
                1e-10,
            ) {
                return Some(("surface_intersection", point));
            }
        }
    }
    None
}

struct MatingPaths {
    partners: BTreeMap<u64, u64>,
    edges: BTreeSet<(u64, u64)>,
    samples: Vec<Value>,
}

impl MatingPaths {
    fn read(mesh: &Mesh, input: &Value, epsilon: f64) -> Result<Self, String> {
        let [first, second]: [Vec<u64>; 2] = serde_json::from_value(input["paths"].clone())
            .map_err(|_| "mating.paths requires two ordered vertex arrays")?;
        let closed = input.get("closed").map_or(Ok(false), |v| v.as_bool().ok_or("closed must be boolean"))?;
        let count = first.len();
        if count != second.len() || !(2 + usize::from(closed)..=4096).contains(&count) {
            return Err("mating paths need equal counts and 2..4096 vertices (3 minimum when closed)".into());
        }
        let owner = |id| mesh.objects.iter().find(|(_, object)| object.vertices.contains(&id)).map(|(key, _)| *key);
        if owner(first[0]) == owner(second[0]) {
            return Err("mating paths require two distinct objects".into());
        }
        let boundary = crate::surface_ops::edges(mesh, None);
        let corners = normals::corners(mesh);
        let mut result = Self { partners: BTreeMap::new(), edges: BTreeSet::new(), samples: Vec::new() };
        let mut seen = BTreeSet::new();
        for i in 0..count {
            let a = first[i];
            let b = second[i];
            if !seen.insert(a) || !seen.insert(b) {
                return Err("mating paths cannot repeat vertices".into());
            }
            let next = if !closed && i + 1 == count { i - 1 } else { (i + 1) % count };
            let mut normal = |u: u64, v: u64| -> Result<[f64; 3], String> {
                let key = (u.min(v), u.max(v));
                let uses = boundary.get(&key).filter(|uses| uses.len() == 1)
                    .ok_or_else(|| format!("mating pair {u},{v} must follow an open edge"))?;
                result.edges.insert(key);
                let id = uses[0].0;
                let index = mesh.faces[&id].iter().position(|vertex| *vertex == u).unwrap();
                Ok(corners[&id][index])
            };
            let left = normal(a, first[next])?;
            let right = normal(b, second[next])?;
            let gap = length(sub(mesh.vertices[&a], mesh.vertices[&b]));
            if gap <= epsilon {
                result.partners.insert(a, b);
                result.partners.insert(b, a);
            }
            let weights_match = mesh.rig.as_ref().and_then(|rig| {
                let a = rig.weights.get(&a)?;
                let b = rig.weights.get(&b)?;
                Some(a.len() == b.len() && a.iter().all(|weight| b.contains(weight)))
            });
            result.samples.push(json!({"vertices":[a,b],"gap":gap,"matched":gap <= epsilon,
                "normal_gap_degrees":dot(left,right).clamp(-1.,1.).acos().to_degrees(),"weights_match":weights_match}));
        }
        Ok(result)
    }
}

fn unexpected_contact(
    mesh: &Mesh,
    a: &Triangle,
    b: &Triangle,
    witness: [f64; 3],
    epsilon: f64,
    mating: Option<&MatingPaths>,
) -> Option<[f64; 3]> {
    let face_a = &mesh.faces[&a.face];
    let face_b = &mesh.faces[&b.face];
    let matches = |u: u64, v: u64| match mating {
        Some(paths) => paths.partners.get(&u) == Some(&v),
        None => u == v,
    };
    let shared: Vec<_> = face_a
        .iter()
        .filter(|v| face_b.iter().any(|other| matches(**v, *other)))
        .map(|v| mesh.vertices[v])
        .collect();
    if shared.is_empty() {
        return Some(witness);
    }

    let mut shared_edges = Vec::new();
    for (&u, &v) in face_a.iter().zip(face_a.iter().cycle().skip(1)) {
        if mating.is_some_and(|paths| !paths.edges.contains(&(u.min(v), u.max(v)))) {
            continue;
        }
        if face_b
            .iter()
            .zip(face_b.iter().cycle().skip(1))
            .any(|(&s, &t)| (matches(u,s) && matches(v,t)) || (matches(v,s) && matches(u,t)))
        {
            shared_edges.push((mesh.vertices[&u], mesh.vertices[&v]));
        }
    }
    let expected = |point| {
        shared.iter().any(|p| length(sub(*p, point)) <= epsilon)
            || shared_edges.iter().any(|&(p, q)| {
                length(sub(closest_segments(p, q, point, point).0, point)) <= epsilon
            })
    };
    if !expected(witness) {
        return Some(witness);
    }

    let mut hits = vec![witness];
    for (first, second) in [(a, b), (b, a)] {
        for edge in 0..3 {
            if let Some(hit) = segment_triangle(
                first.points[edge],
                first.points[(edge + 1) % 3],
                second.points,
                1e-10,
            ) {
                if !expected(hit) {
                    return Some(hit);
                }
                hits.push(hit);
            }
        }
    }
    // Even when the endpoints are shared, the contact segment may pass through a face interior.
    let mut span = (witness, witness);
    let mut squared = 0.0;
    for (index, &first) in hits.iter().enumerate() {
        for &second in &hits[index + 1..] {
            let delta = sub(second, first);
            let distance = dot(delta, delta);
            if distance > squared {
                squared = distance;
                span = (first, second);
            }
        }
    }
    if squared <= epsilon * epsilon {
        return None;
    }
    let (start, end) = span;
    let delta = sub(end, start);
    let mut cuts = vec![0., 1.];
    for vertex in &shared {
        let t = dot(sub(*vertex, start), delta) / squared;
        if t > 0. && t < 1. {
            cuts.push(t);
        }
    }
    cuts.sort_by(f64::total_cmp);
    for segment in cuts.windows(2) {
        let middle = add(start, mul(delta, (segment[0] + segment[1]) * 0.5));
        if !expected(middle) {
            return Some(middle);
        }
    }
    None
}

mod quality;

pub(super) fn check_source(mesh: &Mesh, object: u64, mode: &Value) -> Result<(), String> {
    let neighbors = match mode.as_str() {
        Some("self") => false,
        Some("neighbors") => true,
        _ => return Err("check_source requires self or neighbors".into()),
    };
    let query = json!({"object":object,"group_by":"object_pair","include_neighbors":neighbors,"limit":1,"response":"compact"});
    let report = inspect(mesh, &query, 0)?;
    let pair = &report["items"][0];
    if report["acceptance"]["unresolved"] != 0 {
        return Err(format!("source {object} has unresolved contacts on objects {} at faces {}. Run inspect_defects before copying", pair["objects"], pair["sample"]["faces"]));
    }
    if report["complete"] != true {
        return Err(format!("source {object} inspection incomplete. Run inspect_defects before copying"));
    }
    Ok(())
}

pub(super) fn inspect(mesh: &Mesh, request: &Value, revision: u64) -> Result<Value, String> {
    report(mesh, request, revision, false)
}

pub(super) fn preview_spatial(mesh: &Mesh, revision: u64) -> Value {
    const TRIANGLE_LIMIT: usize = 2048;
    if mesh.faces.is_empty() {
        return json!({"revision":revision,"complete":false,"status":"unchecked","skipped":"no faces"});
    }
    let mut triangles = 0;
    for face in mesh.faces.values() {
        triangles += face.len().saturating_sub(2);
        if triangles > TRIANGLE_LIMIT {
            return json!({"revision":revision,"complete":false,"status":"unchecked","skipped":"over 2048 triangles","next":"inspect_defects"});
        }
    }
    let request = json!({"group_by":"object_pair","max_pairs":50000,"limit":1,"response":"compact"});
    let report = match inspect(mesh, &request, revision) {
        Ok(report) => report,
        Err(error) => return json!({"revision":revision,"complete":false,"status":"unchecked","error":error}),
    };
    // Pairs rank by unapproved findings, so the first pair determines whether any need repair.
    let pair = &report["items"][0];
    let needs_repair = pair.is_object() && pair["count"] != pair["intentional_count"];
    let status = if needs_repair {
        "needs_repair"
    } else if report["complete"] != true {
        "unchecked"
    } else if pair.is_object() {
        "intentional"
    } else {
        "clear"
    };
    let mut summary = json!({
        "revision":revision,"complete":report["complete"],"status":status,"finding_count":report["finding_count"]
    });
    if report["complete"] != true {
        summary["stopped_by"] = report["coverage"]["stopped_by"].clone();
        summary["next"] = json!("inspect_defects");
    }
    if pair.is_object() {
        summary["top_pair"] = json!({
            "objects":pair["objects"],"kinds":pair["kinds"],"intentional_count":pair["intentional_count"]
        });
        if needs_repair {
            summary["next"] = json!("inspect_defects");
            summary["advice"] = json!("Fix unintended intersections before finishing and recheck the edited revision. For one turned solid use one profile across color changes. Verify any intended contact against the brief.");
        }
    }
    summary
}

pub(super) fn full_report(mesh: &Mesh, request: &Value, revision: u64) -> Result<Value, String> {
    report(mesh, request, revision, true)
}

struct Finding<'a> {
    objects: [u64; 2],
    point: [f64; 3],
    reason: Option<&'a str>,
}

type Findings<'a> = BTreeMap<([u64; 2], &'static str), Finding<'a>>;

fn object_pairs(mesh: &Mesh, findings: Findings<'_>) -> Vec<Value> {
    #[derive(Default)]
    struct Pair {
        count: usize,
        intentional: usize,
        kinds: BTreeMap<&'static str, usize>,
        sample: Option<Value>,
    }
    let mut pairs = BTreeMap::<[u64; 2], Pair>::new();
    for ((faces, kind), finding) in findings {
        let mut ids = finding.objects;
        ids.sort_unstable();
        let pair = pairs.entry(ids).or_default();
        if pair.sample.is_none() || (pair.count == pair.intentional && finding.reason.is_none()) {
            pair.sample = Some(json!({"faces":faces,"objects":finding.objects,"kind":kind,"location":finding.point,"reason":finding.reason}));
        }
        pair.count += 1;
        pair.intentional += usize::from(finding.reason.is_some());
        *pair.kinds.entry(kind).or_default() += 1;
    }
    let mut ranked: Vec<_> = pairs.into_iter().collect();
    ranked.sort_by_key(|(_, pair)| std::cmp::Reverse(pair.count - pair.intentional));
    ranked.into_iter().map(|(ids, pair)| json!({
        "objects":ids,"names":ids.map(|id| &mesh.objects[&id].name),
        "count":pair.count,"intentional_count":pair.intentional,"kinds":pair.kinds,"sample":pair.sample
    })).collect()
}

fn report(mesh: &Mesh, request: &Value, revision: u64, all: bool) -> Result<Value, String> {
    let grouped = match request.get("group_by") {
        None => false,
        Some(value) if value == "object_pair" && !all => true,
        Some(_) => return Err("group_by: object_pair is available only for direct inspect_defects requests".into()),
    };
    let finding_limit = if grouped { 65536 } else { 8192 };
    let selected = faces(mesh, request)?;
    let neighbours = request.get("include_neighbors").map_or(Ok(false), |v| v.as_bool().ok_or("include_neighbors must be boolean"))?;
    let spatial = request.get("spatial").map_or(Ok(false), |v| v.as_bool().ok_or("spatial must be boolean"))?;
    let indexed = neighbours || spatial || grouped;
    if neighbours && selected.is_empty() {
        return Err("include_neighbors needs a nonempty selection".into());
    }
    let mut triangles = if neighbours {
        triangles(mesh, &mesh.faces.keys().copied().collect())?
    } else {
        triangles(mesh, &selected)?
    };
    let epsilon = request.get("tolerance").map_or(Ok(1e-8), |v| {
        v.as_f64()
            .filter(|v| v.is_finite() && *v > 0.0)
            .ok_or("tolerance must be finite and positive")
    })?;
    if !neighbours && selected.len() != mesh.faces.len() && request["quality"]["openings"].as_array().is_some_and(|v| !v.is_empty()) {
        return Err("opening probes require all faces or include_neighbors:true".into());
    }
    let review = request.get("quality").filter(|_| !all)
        .map(|options| quality::review(mesh, options, &triangles, &selected, epsilon))
        .transpose()?;
    let ceiling = if indexed { 20_000_000 } else { 2_000_000 };
    let default_budget = if indexed { ceiling } else { 250000 };
    let budget = request.get("max_pairs").map_or(Ok(default_budget), |v| {
        v.as_u64()
            .filter(|v| *v > 0 && *v <= ceiling)
            .ok_or_else(|| format!("max_pairs must be 1..{ceiling}"))
    })?;
    let tree = if indexed {
        Some(rstar::RTree::bulk_load(std::mem::take(&mut triangles)))
    } else {
        triangles.sort_by(|a, b| a.min[0].total_cmp(&b.min[0]));
        None
    };
    let mating = request.get("mating").map(|input| MatingPaths::read(mesh, input, epsilon)).transpose()?;
    let mut matched_contacts = 0;
    let mut findings = BTreeMap::new();
    let mut tested = 0;
    let mut complete = true;
    let sources: Box<dyn Iterator<Item = &Triangle>> = match &tree {
        Some(tree) => Box::new(tree.iter().filter(|t| !neighbours || selected.contains(&t.face))),
        None => Box::new(triangles.iter()),
    };
    let mut visited = 0;
    'outer: for (i, a) in sources.enumerate() {
        let candidates: Box<dyn Iterator<Item = &Triangle>> = if let Some(tree) = &tree {
            let bounds = rstar::AABB::from_corners(a.min.map(|x| x - epsilon), a.max.map(|x| x + epsilon));
            // A pair crossing the selection boundary has only one source.
            Box::new(tree.locate_in_envelope_intersecting(bounds).filter(|b| {
                a.face < b.face || (neighbours && !selected.contains(&b.face))
            }))
        } else {
            Box::new(triangles[i + 1..].iter().take_while(|b| b.min[0] <= a.max[0] + epsilon))
        };
        for b in candidates {
            if a.face == b.face
                || (0..3).any(|axis| {
                    a.min[axis] > b.max[axis] + epsilon || b.min[axis] > a.max[axis] + epsilon
                })
            {
                continue;
            }
            if tested >= budget {
                complete = false;
                break 'outer;
            }
            tested += 1;
            let pair = [a.face.min(b.face), a.face.max(b.face)];
            if let Some((kind, mut point)) = contact(a, b, epsilon) {
                if kind == "surface_intersection" && (a.object == b.object || mating.is_some()) {
                    let interface = if a.object == b.object { None } else { mating.as_ref() };
                    let Some(unexpected) = unexpected_contact(mesh, a, b, point, epsilon, interface) else {
                        matched_contacts += usize::from(interface.is_some());
                        continue;
                    };
                    point = unexpected;
                }
                let duplicate = kind == "coplanar_overlap"
                    && mesh.faces[&a.face].len() == mesh.faces[&b.face].len()
                    && mesh.faces[&a.face].iter().all(|id| {
                        mesh.faces[&b.face].iter().any(|other| {
                            length(sub(mesh.vertices[id], mesh.vertices[other])) <= epsilon
                        })
                    });
                let kind = if duplicate { "duplicate_surface" } else { kind };
                let allowance = mesh.intersection_allowances.iter().find(|allowance| {
                    allowance.faces == Some(pair)
                        || allowance.regions.is_some_and(|[a, b]| {
                            let a = &mesh.components[&a].faces;
                            let b = &mesh.components[&b].faces;
                            (a.contains(&pair[0]) && b.contains(&pair[1]))
                                || (a.contains(&pair[1]) && b.contains(&pair[0]))
                        })
                });
                let objects = if a.face <= b.face {
                    [a.object, b.object]
                } else {
                    [b.object, a.object]
                };
                findings.insert((pair,kind), Finding { objects, point, reason: allowance.map(|a| a.reason.as_str()) });
                if findings.len() >= finding_limit {
                    complete = false;
                    break 'outer;
                }
            }
        }
        visited += 1;
    }
    let finding_count = findings.len();
    let capped = finding_count >= finding_limit;
    let mut geometry = serde_json::Map::new();
    for (name, predicate) in [
        ("duplicate_surfaces", 0),
        ("coplanar_overlaps", 1),
        ("self_intersections", 2),
        ("inter_object_intersections", 3),
    ] {
        let detected = findings.iter().any(|((_, kind), v)| match predicate {
            0 => *kind == "duplicate_surface",
            1 => *kind == "coplanar_overlap",
            2 => *kind == "surface_intersection" && v.objects[0] == v.objects[1],
            _ => v.objects[0] != v.objects[1],
        });
        geometry.insert(
            name.into(),
            json!(if detected {
                "detected"
            } else if complete {
                "not_detected"
            } else {
                "incomplete"
            }),
        );
    }
    let acceptance = grouped.then(|| {
        let intentional = findings.values().filter(|f| f.reason.is_some()).count();
        let unresolved = finding_count - intentional;
        let warnings = review.as_ref().and_then(|r| r["total"].as_u64());
        let status = match (complete, unresolved, warnings) {
            (false, _, _) => "incomplete",
            (_, 1.., _) => "needs_repair",
            (_, _, Some(1..)) => "review_warnings",
            _ => "spatial_clear",
        };
        json!({"status":status,"intentional":intentional,"unresolved":unresolved,"quality_warnings":warnings})
    });
    let values = if grouped {
        object_pairs(mesh, findings)
    } else {
        findings.into_iter().map(|((faces, kind), v)| json!({
            "kind":kind,"objects":v.objects,"faces":faces,"location":v.point,"intentional":v.reason.is_some(),
            "reason":v.reason,"limitation":"surface test on triangulated polygons; no solid-volume containment or material displacement"
        })).collect()
    };
    let mut result = if all {
        json!({"items":values,"total":values.len(),"offset":0,"next_offset":null})
    } else if request["response"] == "compact" {
        // Findings have a fixed shape. The generic node budget would replace
        // later rows with placeholders while advancing past them.
        let mut page = request.clone();
        page["response"] = json!("full");
        crate::responses::slice(&Value::Array(values), &page)?
    } else {
        crate::responses::slice(&Value::Array(values), request)?
    };
    if let Some(summary) = acceptance {
        result["acceptance"] = summary;
        result["group_by"] = json!("object_pair");
        result["finding_count"] = json!(finding_count);
    }
    result["revision"] = json!(revision);
    result["topology"] = topology(mesh);
    if request["response"] != "full" {
        for key in ["components", "edge_findings", "branching_boundary_vertices"] {
            let bounded = crate::responses::compact(json!({"details":result["topology"][key]}));
            result["topology"][key] = bounded["details"].clone();
        }
    }
    if let Some(review) = review {
        result["quality"] = review;
    }
    result["geometry"] = json!(geometry);
    if let Some(paths) = mating {
        result["mating"] = json!({"samples":paths.samples,"excluded_triangle_contacts":matched_contacts});
    }
    result["complete"] = json!(complete);
    result["tested_triangle_pairs"] = json!(tested);
    if let Some(tree) = &tree {
        result["coverage"] = json!({
            "index":"rtree", "selected_faces":selected.len(), "indexed_triangles":tree.size(),
            "source_triangles_completed":visited, "include_neighbors":neighbours, "budget":budget,
            "stopped_by":if complete { None } else if capped { Some("findings") } else { Some("max_pairs") }
        });
    }
    result["scope"] = json!({"tolerance":epsilon,"volume_containment":"not_checked","near_coplanar_flicker":"coplanar only within tolerance"});
    if !all && request["response"] == "compact" {
        result["scope"]["face_count"] = json!(selected.len());
    } else {
        result["scope"]["faces"] = json!(selected);
    }
    Ok(result)
}

pub(super) fn clearance(mesh: &Mesh, request: &Value) -> Result<Value, String> {
    for side in ["a", "b"] {
        if request[side].as_object().is_none_or(|v| {
            !v.keys()
                .any(|k| matches!(k.as_str(), "object" | "objects" | "faces" | "region"))
        }) {
            return Err("clearance requires explicit a and b surface scopes".into());
        }
    }
    let a = triangles(mesh, &faces(mesh, &request["a"])?)?;
    let b = triangles(mesh, &faces(mesh, &request["b"])?)?;
    if a.is_empty() || b.is_empty() {
        return Err("clearance requires two nonempty surface regions".into());
    }
    if a.len().saturating_mul(b.len()) > 2000000 {
        return Err("clearance pair budget exceeded; narrow the regions".into());
    }
    let mut distance = f64::INFINITY;
    let mut closest = Value::Null;
    for a in &a {
        for b in &b {
            let mut candidates = vec![];
            if let Some((_, p)) = contact(a, b, 1e-9) {
                candidates.push((p, p));
            }
            for p in a.points {
                candidates.push((p, closest_triangle(p, b.points)));
            }
            for p in b.points {
                candidates.push((closest_triangle(p, a.points), p));
            }
            for i in 0..3 {
                for j in 0..3 {
                    candidates.push(closest_segments(
                        a.points[i],
                        a.points[(i + 1) % 3],
                        b.points[j],
                        b.points[(j + 1) % 3],
                    ));
                }
            }
            for (p, q) in candidates {
                let value = length(sub(p, q));
                if value < distance {
                    distance = value;
                    closest = json!({"objects":[a.object,b.object],"faces":[a.face,b.face],"locations":[p,q]});
                }
            }
        }
    }
    Ok(
        json!({"distance":distance,"closest":closest,"units":"world units (meters)","limitation":"unsigned triangle-surface distance; overlapping or nested solid volumes require separate interpretation"}),
    )
}

pub(super) fn volume(mesh: &Mesh, request: &Value) -> Result<Value, String> {
    let min = crate::vector(&request["min"])?;
    let max = crate::vector(&request["max"])?;
    if (0..3).any(|i| min[i] >= max[i]) {
        return Err("volume min must be below max".into());
    }
    let selected = faces(mesh, request)?;
    let triangles = triangles(mesh, &selected)?;
    let mut findings = BTreeMap::new();
    for triangle in &triangles {
        if triangle_box(triangle.points, min, max) {
            if let Some(location) = triangle_box_location(triangle.points, min, max) {
                findings.insert(triangle.face,json!({"object":triangle.object,"face":triangle.face,"location":location,"kind":"protected_volume_surface_intrusion"}));
            }
        }
    }
    let center = lerp(min, max, 0.5);
    let mut containment = vec![];
    let mut open_objects = vec![];
    let objects: BTreeSet<_> = triangles.iter().map(|t| t.object).collect();
    for object in objects {
        let complete_object = mesh
            .faces
            .iter()
            .filter(|(_, face)| mesh.objects[&object].vertices.contains(&face[0]))
            .all(|(id, _)| selected.contains(id));
        let closed = crate::surface_ops::edges(mesh, Some(object))
            .values()
            .all(|owners| owners.len() == 2);
        if !closed || !complete_object {
            open_objects.push(object);
            continue;
        }
        if findings.values().any(|v| v["object"] == object) {
            continue;
        }
        let scale = triangles
            .iter()
            .filter(|t| t.object == object)
            .flat_map(|t| t.points)
            .map(|p| length(sub(p, center)))
            .fold(1.0, f64::max)
            * 4.0;
        let far = add(
            center,
            mul(normals::unit([1.0, 0.371390676, 0.529174]), scale),
        );
        let mut crossings: Vec<_> = triangles
            .iter()
            .filter(|t| t.object == object)
            .filter_map(|t| segment_triangle(center, far, t.points, 1e-10))
            .map(|p| length(sub(p, center)))
            .collect();
        crossings.sort_by(f64::total_cmp);
        crossings.dedup_by(|a, b| (*a - *b).abs() <= scale * 1e-9);
        if crossings.len() % 2 == 1 {
            containment.push(json!({"object":object,"location":center,"kind":"protected_volume_inside_closed_object","faces":triangles.iter().filter(|t|t.object==object).map(|t|t.face).collect::<BTreeSet<_>>()}));
        }
    }
    Ok(
        json!({"detected":!findings.is_empty() || !containment.is_empty(),"findings":findings.into_values().collect::<Vec<_>>(),"containment":containment,"min":min,"max":max,"containment_not_checked_objects":open_objects,"limitation":"triangle/axis-aligned-box clipping includes touching; closed whole objects additionally use center-point parity containment. Open or partial regions have no solid-inside interpretation."}),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn add_object(mesh: &mut Mesh, name: &str, vertices: impl IntoIterator<Item = u64>) -> u64 {
        let object = crate::objects::destination_object(mesh, &json!({"name":name})).unwrap();
        let part = mesh.objects.get_mut(&object).unwrap();
        for id in vertices {
            let x = id as f64;
            mesh.vertices.insert(id, [x, x * x, 0.0]);
            part.vertices.insert(id);
        }
        object
    }

    #[test]
    fn topology_preserves_object_seed_and_face_order() {
        let mut mesh = Mesh::default();
        let first = add_object(&mut mesh, "First", [80, 90, 70, 25, 40, 30, 50, 60, 65, 35]);
        let second = add_object(&mut mesh, "Second", [4, 9, 1]);
        mesh.faces.insert(7, vec![70, 80, 90]);
        mesh.faces.insert(8, vec![1, 4, 9]);
        mesh.faces.insert(12, vec![50, 60, 65]);
        mesh.faces.insert(13, vec![30, 40, 35]);
        mesh.faces.insert(17, vec![35, 40, 50, 65]);

        let parts = components(&mesh, first);
        assert_eq!(parts, vec![
            BTreeSet::from([25]),
            BTreeSet::from([30, 35, 40, 50, 60, 65]),
            BTreeSet::from([70, 80, 90]),
        ]);
        let report = topology(&mesh);
        let groups = &report["components"];
        assert_eq!(report["disconnected_components"], 4);
        assert_eq!(groups[0], json!({
            "object":first,"seed_vertex":25,"vertex_count":1,"face_count":0,"faces":[],
            "bounds":{"min":[25.0,625.0,0.0],"max":[25.0,625.0,0.0]}
        }));
        assert_eq!(groups[1], json!({
            "object":first,"seed_vertex":30,"vertex_count":6,"face_count":3,"faces":[12,13,17],
            "bounds":{"min":[30.0,900.0,0.0],"max":[65.0,4225.0,0.0]}
        }));
        assert_eq!(groups[2]["seed_vertex"], 70);
        assert_eq!(groups[2]["faces"], json!([7]));
        assert_eq!(groups[3]["object"], second);
        assert_eq!(groups[3]["seed_vertex"], 1);
        assert_eq!(groups[3]["faces"], json!([8]));
    }

    #[test]
    fn summary_preserves_edge_counts_and_branching_without_details() {
        let mut mesh = Mesh::default();
        let object = add_object(&mut mesh, "Crossing", 1..=6);
        mesh.faces.insert(20, vec![1, 2, 3]);
        mesh.faces.insert(22, vec![1, 2, 4]);
        mesh.faces.insert(30, vec![2, 1, 5]);
        mesh.faces.insert(53, vec![2, 3, 6]);

        let mut report = topology(&mesh);
        let findings = &report["edge_findings"];
        assert_eq!(findings[0]["kind"], "non_manifold_edge");
        assert_eq!(findings[0]["faces"], json!([20, 22, 30]));
        assert_eq!(findings[0]["objects"], json!([object]));
        assert_eq!(findings[1]["kind"], "inconsistent_winding");
        assert_eq!(findings[1]["vertices"], json!([2, 3]));
        assert_eq!(report["non_manifold_edges"], 1);
        assert_eq!(report["inconsistent_winding_edges"], 1);
        assert_eq!(report["boundary_edges"], 7);
        assert_eq!(report["branching_boundary_vertices"], json!([1, 2]));
        report.as_object_mut().unwrap().remove("components");
        report.as_object_mut().unwrap().remove("edge_findings");
        assert_eq!(topology_summary(&mesh), report);
    }

    #[test]
    fn many_disconnected_faces_keep_distinct_components() {
        let mut mesh = Mesh::default();
        for object in 0..64 {
            let start = object * 96 + 1;
            add_object(&mut mesh, &format!("Part {object}"), start..start + 96);
            for id in (start..start + 96).step_by(3) {
                mesh.faces.insert(id, vec![id, id + 1, id + 2]);
            }
        }

        let report = topology_summary(&mesh);
        assert_eq!(report["disconnected_components"], 2048);
        assert_eq!(report["boundary_loops"], 2048);
        assert_eq!(report["boundary_edges"], 6144);
        assert!(report.get("components").is_none());
        let full = topology(&mesh);
        assert_eq!(full["components"][2047]["faces"], json!([6142]));
    }
}
