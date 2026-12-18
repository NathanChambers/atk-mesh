use crate::{Mesh, View, normals, projection, render, selections::Selection, surface_ops};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
mod area;
pub(crate) use area::rectangle_vertices;

type Point = [f64; 3];
type Ids = BTreeSet<u64>;
type Graph = BTreeMap<u64, Ids>;
const LABELS: [&str; 6] = ["A", "B", "C", "D", "E", "F"];

pub(super) struct Candidate {
    pub pixel: Point,
    pub vertices: Vec<u64>,
    face: Option<u64>,
    distance: f64,
}
fn world(view: &View, p: Point) -> Point {
    let (origin, ray) = view.camera.ray([p[0], p[1]]);
    let depth = view.camera.linear_depth(p[2]);
    std::array::from_fn(|i| origin[i] - depth * ray[i])
}

fn candidates(
    mesh: &Mesh,
    view: &View,
    at: [f64; 2],
    target: &str,
    radius: f64,
    object: Option<u64>,
    boundary_only: bool,
) -> Result<Vec<Candidate>, String> {
    let camera = &view.camera;
    let inside =
        |x: f64, y: f64| x >= 0. && y >= 0. && x < camera.width as f64 && y < camera.height as f64;
    if !inside(at[0], at[1]) {
        return Err("point outside original capture".into());
    }
    let allowed = |id: u64| object.is_none_or(|o| mesh.objects[&o].vertices.contains(&id));
    let mut hits = Vec::new();
    let mut add = |p: Point, vertices: Vec<u64>, face: Option<u64>| {
        let distance = (p[0] - at[0]).hypot(p[1] - at[1]);
        if distance <= radius && inside(p[0], p[1]) && allowed(vertices[0]) {
            hits.push(Candidate {
                pixel: p,
                vertices,
                face,
                distance,
            });
        }
    };
    match target {
        "vertex" => {
            for (&id, &p) in &view.points {
                if (p[0] - at[0]).abs() <= radius && (p[1] - at[1]).abs() <= radius {
                    add(p, vec![id], None)
                }
            }
        }
        "edge" => {
            for ((a, b), incident) in surface_ops::edges(mesh, object) {
                if boundary_only && incident.len() != 1 {
                    continue;
                }
                if !view.visibility.includes_vertex(&a) {
                    continue;
                }
                let Some([u, v]) = camera.raster_segment(mesh.vertices[&a], mesh.vertices[&b])?
                else {
                    continue;
                };
                let dx = v[0] - u[0];
                let dy = v[1] - u[1];
                let length = dx * dx + dy * dy;
                if length < 1e-12 {
                    continue;
                }
                let fraction = (((at[0] - u[0]) * dx + (at[1] - u[1]) * dy) / length).clamp(0., 1.);
                let p = std::array::from_fn(|i| u[i] + fraction * (v[i] - u[i]));
                add(p, vec![a, b], None)
            }
        }
        "face" | "surface" => {
            if let Some((id, z)) = crate::front_hit([at[0], at[1], 0.], view, mesh) {
                add([at[0], at[1], z], mesh.faces[&id].clone(), Some(id))
            }
        }
        _ => return Err("target must be vertex, edge, face or surface".into()),
    }
    hits.sort_by(|a, b| {
        a.distance
            .total_cmp(&b.distance)
            .then_with(|| b.pixel[2].total_cmp(&a.pixel[2]))
    });
    let visible: Vec<_> = hits
        .into_iter()
        .filter(|hit| hit.face.is_some() || crate::point_visible(hit.pixel, view, mesh))
        .take(LABELS.len())
        .collect();
    if visible.is_empty() {
        return Err(format!(
            "no visible {target} here; check the view, object and pixel or increase radius_px for vertices and edges"
        ));
    }
    Ok(visible)
}

pub(super) struct Overlay<'a> {
    pub anchors: Vec<u64>,
    pub hits: &'a [Candidate],
    pub chosen: usize,
    pub vertices: Ids,
    pub faces: Ids,
    pub labels: &'a [&'a str],
}

pub(super) fn preview(mesh: &Mesh, view: &View, q: &Value) -> Result<Value, String> {
    let target = q
        .get("target")
        .map_or(Some("vertex"), Value::as_str)
        .ok_or("invalid target")?;
    let object = q
        .get("object")
        .map(|v| {
            v.as_u64()
                .filter(|id| mesh.objects.contains_key(id))
                .ok_or("unknown object")
        })
        .transpose()?;
    let radius = q
        .get("radius_px")
        .map_or(Some(12.), Value::as_f64)
        .filter(|r| *r > 0. && *r <= 128.)
        .ok_or("radius_px must be positive and at most 128")?;
    let mut hits = Vec::new();
    let mut chosen = 0;
    let mut vertices = Ids::new();
    let mut faces = Ids::new();
    let mut path = None;
    if [
        "at", "rect", "polygon", "vertices", "faces", "landmark", "guide",
    ]
    .iter()
    .filter(|k| q.get(**k).is_some())
    .count()
        != 1
    {
        return Err("supply one seed: at for a point, rect or polygon for an area, vertices, faces, landmark or guide".into());
    }
    let area_pick = q.get("rect").is_some() || q.get("polygon").is_some();
    if !area_pick
        && ["through", "min_pixels", "min_coverage"]
            .iter()
            .any(|key| q.get(*key).is_some())
    {
        return Err("through and coverage filters require an area pick".into());
    }
    if area_pick {
        if q.get("candidate").is_some() {
            return Err("candidate only applies to point picks".into());
        }
        (vertices, faces) = area::seed(mesh, view, q, object)?;
    } else if let Some(at) = q.get("at") {
        hits = candidates(
            mesh,
            view,
            projection::pair(at)?,
            target,
            radius,
            object,
            q["expand"] == "boundary",
        )?;
        if let Some(label) = q.get("candidate") {
            chosen = LABELS[..hits.len()]
                .iter()
                .position(|s| label == *s)
                .ok_or("candidate not in this pick")?;
        }
        let hit = &hits[chosen];
        vertices.extend(&hit.vertices);
        if let Some(id) = hit.face {
            faces.insert(id);
        }
        if target == "edge" {
            path = Some((hit.vertices.clone(), false))
        }
    } else {
        if q.get("candidate").is_some() || q.get("target").is_some() {
            return Err("candidate and target require at".into());
        }
        if let Some(value) = q.get("landmark") {
            let key = value.as_str().ok_or("expected landmark name")?;
            let Some(crate::landmarks::Landmark::Bound { vertices: bound }) =
                mesh.landmarks.get(key)
            else {
                return Err("expected a bound vertex landmark".into());
            };
            vertices = bound.clone();
        } else if let Some(guide) = q.get("guide") {
            let band = crate::edge_flow::inspect(
                mesh,
                &json!({"command":"select_guide_band","guide":guide,"object":object,"radius":q["radius"]}),
                view.revision,
            )?;
            vertices = serde_json::from_value(band["vertices"].clone())
                .map_err(|_| "invalid guide band")?;
        } else if let Some(ids) = q.get("faces") {
            faces = serde_json::from_value(ids.clone()).map_err(|_| "invalid faces")?;
            for id in &faces {
                vertices.extend(mesh.faces.get(id).ok_or("unknown face")?)
            }
        } else {
            vertices =
                serde_json::from_value(q["vertices"].clone()).map_err(|_| "invalid vertices")?
        }
    }
    if vertices.is_empty()
        || vertices.iter().any(|id| {
            !mesh.vertices.contains_key(id)
                || !view.visibility.includes_vertex(id)
                || object.is_some_and(|o| !mesh.objects[&o].vertices.contains(id))
        })
    {
        return Err("empty, unknown or excluded seed".into());
    }
    let expand = q
        .get("expand")
        .map_or(Some("none"), Value::as_str)
        .ok_or("invalid expansion")?;
    if expand != "none" {
        let end = if expand == "path" {
            let other = candidates(
                mesh,
                view,
                projection::pair(&q["to"])?,
                "vertex",
                radius,
                object,
                false,
            )?;
            Some(other[0].vertices[0])
        } else {
            None
        };
        path = expand_selection(mesh, q, expand, &mut vertices, &mut faces, end)?;
    }
    let selection = if let Some((ids, closed)) = path {
        Selection::Path {
            vertices: ids,
            closed,
        }
    } else if !faces.is_empty() {
        Selection::Faces {
            faces: faces.iter().copied().collect(),
        }
    } else {
        Selection::Vertices {
            vertices: vertices.iter().copied().collect(),
        }
    };
    let mut apply = json!({"command":"select","vertices":vertices,"revision":view.revision});
    if let Some(name) = q.get("name") {
        let key = crate::selections::name(q)?;
        if mesh.named_selections.contains_key(key) {
            return Err("selection already exists; choose a new name".into());
        }
        apply = serde_json::to_value(&selection).unwrap();
        apply["command"] = json!("selection_define");
        apply["name"] = name.clone();
        apply["revision"] = json!(view.revision);
    }
    let options:Vec<_>=hits.iter().enumerate().map(|(i,h)|json!({"label":LABELS[i],"pixel":&h.pixel[..2],"distance_px":h.distance,"position":world(view,h.pixel),"vertices":h.vertices,"face":h.face})).collect();
    let mut result = json!({"vertex_count":vertices.len(),"face_count":faces.len(),"view_id":q["view_id"],"revision":view.revision,"selection":selection,"vertices":vertices,"faces":faces,"apply":apply,"candidates":options,"hit":options.get(chosen),"ambiguous":hits.len()>1 && hits[1].distance-hits[0].distance<3.});
    let mut anchors = Vec::new();
    if let Some(points) = q.get("anchor_pixels") {
        let grid = area::anchors(mesh, view, &faces, points, radius)?;
        anchors = serde_json::from_value(grid["anchors"].clone()).map_err(|_| "invalid anchors")?;
        result["reroute_inputs"] = grid;
    }
    let overlay = Overlay {
        anchors,
        hits: &hits,
        chosen,
        vertices,
        faces,
        labels: &LABELS,
    };
    let image = render::pick_preview(mesh, view, &overlay)?;
    for key in ["png_base64", "views", "camera", "visibility"] {
        if let Some(value) = image.get(key) {
            result[key] = value.clone()
        }
    }
    Ok(result)
}
fn link(graph: &mut Graph, a: u64, b: u64) {
    graph.entry(a).or_default().insert(b);
    graph.entry(b).or_default().insert(a);
}
fn grow(graph: &Graph, seeds: &mut Ids, steps: u64) {
    let mut queue: VecDeque<_> = seeds.iter().map(|&id| (id, 0)).collect();
    while let Some((id, depth)) = queue.pop_front() {
        if depth >= steps {
            continue;
        }
        for &next in graph.get(&id).into_iter().flatten() {
            if seeds.insert(next) {
                queue.push_back((next, depth + 1))
            }
        }
    }
}
fn chain(graph: &Graph, start: u64, end: Option<u64>) -> Result<Vec<u64>, String> {
    if let Some(goal) = end {
        if goal == start {
            return Err("pick two different path endpoints".into());
        }
        let mut parents = BTreeMap::from([(start, start)]);
        let mut queue = VecDeque::from([start]);
        while let Some(id) = queue.pop_front() {
            for &next in graph.get(&id).into_iter().flatten() {
                if parents.contains_key(&next) {
                    continue;
                }
                parents.insert(next, id);
                if next == goal {
                    let mut path = vec![goal];
                    let mut node = goal;
                    while node != start {
                        node = parents[&node];
                        path.push(node)
                    }
                    path.reverse();
                    return Ok(path);
                }
                queue.push_back(next)
            }
        }
        return Err("endpoints are disconnected".into());
    }
    let mut path = vec![start];
    let mut seen = Ids::from([start]);
    loop {
        let current = *path.last().unwrap();
        let adjacent = graph
            .get(&current)
            .filter(|set| set.len() == 2)
            .ok_or("pick an unbranched open rim")?;
        let next = adjacent.iter().find(|id| !seen.contains(*id)).copied();
        if let Some(next) = next {
            seen.insert(next);
            path.push(next)
        } else if adjacent.contains(&start) && path.len() >= 3 {
            return Ok(path);
        } else {
            return Err("boundary does not close".into());
        }
    }
}
fn expand_selection(
    mesh: &Mesh,
    q: &Value,
    mode: &str,
    vertices: &mut Ids,
    faces: &mut Ids,
    end: Option<u64>,
) -> Result<Option<(Vec<u64>, bool)>, String> {
    let mut graph = Graph::new();
    let seed = *vertices.first().unwrap();
    if mode == "mirror" {
        let axis = match q.get("axis").map_or(Some("x"), Value::as_str) {
            Some("x") => 0,
            Some("y") => 1,
            Some("z") => 2,
            _ => return Err("axis must be x, y or z".into()),
        };
        let tolerance = q
            .get("tolerance")
            .map_or(Some(1e-6), Value::as_f64)
            .filter(|v| *v > 0.)
            .ok_or("expected positive mirror tolerance")?;
        for id in vertices.clone() {
            let object = mesh
                .objects
                .values()
                .find(|o| o.vertices.contains(&id))
                .ok_or("missing source object")?;
            let mut p = mesh.vertices[&id];
            p[axis] = -p[axis];
            let mut matches = object.vertices.iter().filter(|other| {
                let v = mesh.vertices[other];
                (v[0] - p[0]).hypot(v[1] - p[1]).hypot(v[2] - p[2]) <= tolerance
            });
            let other = *matches
                .next()
                .ok_or("no mirrored vertex within tolerance on the same object")?;
            if matches.next().is_some() {
                return Err("ambiguous mirror; decrease tolerance".into());
            }
            vertices.insert(other);
        }
        faces.clear();
        return Ok(None);
    }
    let angle = q
        .get("angle")
        .map_or(Some(40.), Value::as_f64)
        .filter(|v| (0.0..=180.).contains(v))
        .ok_or("angle must be 0..180 degrees")?;
    let threshold = angle.to_radians().cos();
    for ((a, b), refs) in surface_ops::edges(mesh, q["object"].as_u64()) {
        match mode {
            "rings" | "path" => link(&mut graph, a, b),
            "boundary" if refs.len() == 1 => link(&mut graph, a, b),
            "boundary" => {}
            "feature" | "angle" => {
                if let [(f, _, _), (g, _, _)] = refs.as_slice() {
                    let dot = projection::dot(
                        normals::face(mesh, &mesh.faces[f]),
                        normals::face(mesh, &mesh.faces[g]),
                    );
                    if mode == "angle" && dot >= threshold {
                        link(&mut graph, *f, *g)
                    }
                    if mode == "feature" && dot <= threshold {
                        link(&mut graph, a, b)
                    }
                }
            }
            _ => {
                return Err(
                    "expand must be none, rings, boundary, path, feature, angle or mirror".into(),
                );
            }
        }
    }
    if mode == "angle" {
        if faces.is_empty() {
            return Err("angle expansion needs a face seed".into());
        }
        grow(&graph, faces, u64::MAX);
        *vertices = faces
            .iter()
            .flat_map(|id| mesh.faces[id].iter().copied())
            .collect();
        return Ok(None);
    }
    faces.clear();
    if mode == "boundary" || mode == "path" {
        if vertices.len() != 1
            && !(mode == "boundary"
                && vertices.len() == 2
                && graph
                    .get(&seed)
                    .is_some_and(|n| n.contains(vertices.last().unwrap())))
        {
            return Err("pick one vertex or a boundary edge".into());
        }
        let path = chain(&graph, seed, end)?;
        *vertices = path.iter().copied().collect();
        return Ok(Some((path, mode == "boundary")));
    }
    let steps = if mode == "rings" {
        q.get("rings")
            .map_or(Some(1), Value::as_u64)
            .filter(|n| *n > 0)
            .ok_or("rings must be a positive integer")?
    } else {
        if !vertices.iter().any(|v| graph.contains_key(v)) {
            return Err("no feature at seed; lower angle or choose a crease".into());
        }
        u64::MAX
    };
    grow(&graph, vertices, steps);
    Ok(None)
}
pub(crate) fn tool() -> Value {
    let point = json!({"type":"array","items":{"type":"number"},"minItems":2,"maxItems":2});
    let ids = json!({"type":"array","items":{"type":"integer"},"minItems":1});
    crate::command_catalog::tool(
        "pick",
        "Preview a selection on a capture. Use at for a point, rect or polygon for visible faces, target vertex for vertex boxes, expand for topology. Use anchor_pixels for a guided patch. Retry with candidate A-F from views.detail. Optional name returns a guarded selection_define instead of select. See help topic visual-picking.",
        json!({
        "type":"object","required":["view_id"],"properties":{
        "view_id":{"type":"integer"},"at":point,
        "rect":{"description":"Original image [left,top,right,bottom]. Defaults to visible faces.","type":"array","minItems":4,"maxItems":4,"items":{"type":"number"}},
        "polygon":{"description":"Lasso visible faces in capture pixels.","type":"array","minItems":3,"maxItems":128,"items":point},
        "min_coverage":{"type":"number","exclusiveMinimum":0,"maximum":1},"min_pixels":{"type":"integer","minimum":1},
        "through":{"description":"Include occluded vertices in a vertex rectangle.","type":"boolean"},
        "anchor_pixels":{"type":"array","minItems":2,"maxItems":2,"items":point,"description":"Opposite points on the selected face perimeter in guide order. Read reroute_inputs for anchors and optional rows."},
        "target":{"enum":["vertex","edge","face","surface"]},
        "radius_px":{"type":"number","exclusiveMinimum":0,"maximum":128},"object":{"type":"integer"},
        "candidate":{"enum":LABELS},"expand":{"enum":["none","rings","path","boundary","feature","angle","mirror"]},
        "rings":{"type":"integer","minimum":1},"angle":{"type":"number","minimum":0,"maximum":180},
        "to":point,"axis":{"enum":["x","y","z"]},"tolerance":{"type":"number","exclusiveMinimum":0},
        "guide":{"type":"string"},"radius":{"type":"number","exclusiveMinimum":0},"landmark":{"type":"string"},"vertices":ids,"faces":ids,"name":{"type":"string","maxLength":128,"minLength":1}
        }}),
    )
}
