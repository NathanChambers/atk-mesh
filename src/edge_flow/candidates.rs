use super::*;
use std::cmp::Reverse;
use std::collections::BinaryHeap;

type Graph = BTreeMap<u64, BTreeMap<u64, f64>>;

fn segment(
    graph: &Graph,
    start: u64,
    end: u64,
    penalty: &BTreeSet<(u64, u64)>,
) -> Option<Vec<u64>> {
    let mut queue = BinaryHeap::from([Reverse((0u64, start))]);
    let mut best = BTreeMap::from([(start, 0.)]);
    let mut parent = BTreeMap::new();
    while let Some(Reverse((bits, a))) = queue.pop() {
        let cost = f64::from_bits(bits);
        if cost > best[&a] {
            continue;
        }
        if a == end {
            let mut trace = vec![a];
            let mut id = a;
            while id != start {
                id = parent[&id];
                trace.push(id);
            }
            trace.reverse();
            return Some(trace);
        }
        for (&b, &step) in graph.get(&a)? {
            let factor = if penalty.contains(&(a.min(b), a.max(b))) {
                3.
            } else {
                1.
            };
            let next = cost + step * factor;
            if next >= best.get(&b).copied().unwrap_or(f64::INFINITY) {
                continue;
            }
            best.insert(b, next);
            parent.insert(b, a);
            // Nonnegative finite distances sort in bit order.
            queue.push(Reverse((next.to_bits(), b)));
        }
    }
    None
}

fn trace(
    graph: &Graph,
    anchors: &[u64],
    penalty: &BTreeSet<(u64, u64)>,
    closed: bool,
) -> Option<Vec<u64>> {
    let mut ids = vec![anchors[0]];
    for pair in anchors.windows(2) {
        let steps = segment(graph, pair[0], pair[1], penalty)?;
        ids.extend_from_slice(&steps[1..]);
    }
    if closed {
        ids.pop();
    }
    let unique: BTreeSet<_> = ids.iter().collect();
    if unique.len() != ids.len() || ids.len() < if closed { 3 } else { 2 } {
        return None;
    }
    Some(ids)
}

fn disk(mesh: &Mesh, ids: &[u64], r: &Value) -> Option<Value> {
    let wall: BTreeSet<_> = edges(ids).collect();
    let mut by_edge = BTreeMap::new();
    for (&id, face) in &mesh.faces {
        for edge in edges(face) {
            by_edge.insert(edge, id);
        }
    }
    let mut smallest = None;
    for edge in [(ids[0], ids[1]), (ids[1], ids[0])] {
        let Some(&first) = by_edge.get(&edge) else {
            continue;
        };
        let mut todo = vec![first];
        let mut faces = BTreeSet::new();
        while let Some(id) = todo.pop() {
            if !faces.insert(id) {
                continue;
            }
            if faces.len() > 4096 {
                break;
            }
            for (a, b) in edges(&mesh.faces[&id]) {
                if wall.contains(&(a, b)) || wall.contains(&(b, a)) {
                    continue;
                }
                if let Some(&other) = by_edge.get(&(b, a)) {
                    todo.push(other);
                }
            }
        }
        if faces.len() > 4096 {
            continue;
        }
        let req =
            json!({"command":"inspect_patch","object":r["object"],"faces":faces,"response":"full"});
        let Ok(result) = patches::inspect(mesh, &req, 0) else {
            continue;
        };
        let boundary: Vec<u64> = serde_json::from_value(result["boundary"].clone()).ok()?;
        let rim: BTreeSet<_> = edges(&boundary).collect();
        if rim.len() != wall.len()
            || !rim
                .iter()
                .all(|&(a, b)| wall.contains(&(a, b)) || wall.contains(&(b, a)))
        {
            continue;
        }
        if smallest
            .as_ref()
            .is_none_or(|(size, _)| faces.len() < *size)
        {
            smallest = Some((faces.len(), req));
        }
    }
    smallest.map(|(_, req)| req)
}

pub(crate) fn row_warnings(mesh: &Mesh, ids: &[u64], closed: bool) -> Vec<Value> {
    inspect_turns(mesh, ids, closed, |_, _| {})
}

pub(crate) fn inspect_turns(mesh: &Mesh, ids: &[u64], closed: bool, mut visit: impl FnMut(u64, f64)) -> Vec<Value> {
    let mut warnings = Vec::new();
    let count = ids.len();
    let margin = usize::from(!closed);
    for i in margin..count - margin {
        let a = ids[(i + count - 1) % count];
        let b = ids[i];
        let c = ids[(i + 1) % count];
        let incoming = sub(mesh.vertices[&b], mesh.vertices[&a]);
        let outgoing = sub(mesh.vertices[&c], mesh.vertices[&b]);
        let first = length(incoming);
        let second = length(outgoing);
        if first == 0. || second == 0. {
            warnings.push(json!({"vertices":[a,b,c],"collapsed":true}));
            continue;
        }
        let turn = (dot(incoming, outgoing) / (first * second)).clamp(-1., 1.).acos().to_degrees();
        let ratio = first.max(second) / first.min(second);
        visit(b, turn);
        if turn > 90. || ratio > 3. {
            warnings.push(json!({"vertices":[a,b,c],"turn_degrees":turn,"spacing_ratio":ratio,
                "double_back":turn > 90.,"spacing_jump":ratio > 3.}));
        }
    }
    warnings
}

fn describe(mesh: &Mesh, r: &Value, revision: u64, path: &Path, ids: &[u64], radius: f64) -> Value {
    let chain: BTreeSet<_> = ids.iter().copied().collect();
    let mut neighbors = BTreeSet::new();
    let mut incident = vec![];
    let mut flanks = BTreeSet::new();
    let mut strip = vec![];
    for (&id, f) in &mesh.faces {
        if !f.iter().any(|v| chain.contains(v)) {
            continue;
        }
        incident.push(id);
        for (a, b) in edges(f) {
            if chain.contains(&a) != chain.contains(&b) {
                flanks.insert(if chain.contains(&a) { b } else { a });
            }
        }
        neighbors.extend(f.iter().copied().filter(|v| !chain.contains(v)));
        if f.iter()
            .any(|v| chain.contains(v) && *v != ids[0] && *v != ids[ids.len() - 1])
        {
            strip.push(id);
        }
    }
    let mut lengths = vec![0.];
    for pair in ids.windows(2) {
        let d = length(sub(mesh.vertices[&pair[0]], mesh.vertices[&pair[1]]));
        lengths.push(lengths.last().unwrap() + d);
    }
    let mut total = *lengths.last().unwrap();
    if path.closed {
        total += length(sub(
            mesh.vertices[&ids[0]],
            mesh.vertices[&ids[ids.len() - 1]],
        ));
    }
    let mut mean = 0.;
    let mut max_move = 0_f64;
    for (&id, s) in ids.iter().zip(lengths) {
        let p = mesh.vertices[&id];
        mean += path.nearest(p).0;
        max_move = max_move.max(length(sub(path.at(s / total), p)));
    }
    let mut result = json!({"vertices":ids,"mean_distance":mean/ids.len() as f64,"max_target_move":max_move,
 "neighbors":neighbors,"incident_faces":incident,
 "align":{"command":"fit","action":"chain","object":r["object"],"guide":r["guide"],"vertices":ids,"revision":revision,"max_move":radius}});
    result["blend_candidates"] = json!(flanks);
    result["row_warnings"] = json!(row_warnings(mesh, ids, path.closed));
    if path.closed {
        result["disk"] = json!(disk(mesh, ids, r));
    } else {
        let last = ids.len() - 1;
        let mut tapered = result["align"].clone();
        tapered["fade_start"] = json!(length(sub(mesh.vertices[&ids[0]], mesh.vertices[&ids[1]])));
        tapered["fade_end"] = json!(length(sub(
            mesh.vertices[&ids[last]],
            mesh.vertices[&ids[last - 1]]
        )));
        if ids.len() > 2 {
            result["tapered_align"] = tapered;
        }
        for faces in [&strip, &incident] {
            if faces.is_empty() || faces.len() > 4096 {
                continue;
            }
            let req = json!({"command":"preview_patch","faces":faces,"guide":r["guide"],"object":r["object"],"revision":revision,"response":"full"});
            if patches::inspect(mesh, &req, revision).is_err() {
                continue;
            }
            if let Ok(preview) = route(&mut mesh.clone(), &req) {
                let mut public = req;
                public["command"] = json!("retopologize");
                public["action"] = json!("preview");
                result["preview"] = public;
                result["anchors"] = preview["anchors"].clone();
                result["needs_uv_remap"] = preview["needs_uv_remap"].clone();
                break;
            }
        }
    }
    result
}

pub(super) fn find(
    mesh: &Mesh,
    r: &Value,
    revision: u64,
    path: &Path,
    selected: &BTreeMap<u64, Point>,
    radius: f64,
) -> Value {
    let mut graph = Graph::new();
    for face in mesh.faces.values() {
        for (a, b) in edges(face) {
            let (Some(&p), Some(&q)) = (selected.get(&a), selected.get(&b)) else {
                continue;
            };
            let (d, tangent) = path.nearest(lerp(p, q, 0.5));
            let edge = sub(q, p);
            let len = length(edge);
            if len < 1e-12 || d > radius {
                continue;
            }
            let alignment = dot(edge, tangent).abs() / (len * length(tangent));
            let cost = len * (1. + 3. * d / radius + 2. * (1. - alignment));
            graph.entry(a).or_default().insert(b, cost);
            graph.entry(b).or_default().insert(a, cost);
        }
    }
    let mut anchors = vec![];
    let count = if path.closed { 4 } else { 1 };
    for i in 0..=count {
        let target = path.at(i as f64 / count as f64);
        let distance = |id: &u64| length(sub(selected[id], target));
        let Some(&id) = graph
            .keys()
            .min_by(|a, b| distance(a).total_cmp(&distance(b)))
        else {
            return json!([]);
        };
        if distance(&id) > radius {
            return json!([]);
        }
        anchors.push(id);
    }
    let Some(ids) = trace(&graph, &anchors, &BTreeSet::new(), path.closed) else {
        return json!([]);
    };
    let mut results = vec![describe(mesh, r, revision, path, &ids, radius)];
    let count = ids.len() - usize::from(!path.closed);
    let penalty = edges(&ids)
        .take(count)
        .map(|(a, b)| (a.min(b), a.max(b)))
        .collect();
    let mut alternative = trace(&graph, &anchors, &penalty, path.closed);
    if alternative.as_ref() == Some(&ids) {
        // A long straight run can still win after penalizing reuse. Try a local detour.
        let mid = ids.len() / 2;
        let (a, b) = (ids[mid - 1], ids[mid]);
        graph.get_mut(&a).unwrap().remove(&b);
        graph.get_mut(&b).unwrap().remove(&a);
        alternative = trace(&graph, &anchors, &BTreeSet::new(), path.closed);
    }
    if let Some(other) = alternative {
        results.push(describe(mesh, r, revision, path, &other, radius));
    }
    json!(results)
}
