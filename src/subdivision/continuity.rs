use super::{Cage, Face, Point, edge};
use crate::{
    Mesh,
    command_catalog::tool,
    geometry::{add, cross, dot, length, mul, sub},
};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

pub(crate) fn tools() -> Vec<Value> {
    let mut schema = json!({"type":"object","required":["object"],"properties":{
        "object":{"type":"integer"},
        "vertices":{"type":"array","items":{"type":"integer"},"minItems":1,"description":"Cage controls. Required for fair. Omit to inspect the whole object."},
        "pinned":{"type":"array","items":{"type":"integer"}},
        "levels":{"type":"integer","minimum":0,"maximum":2,"default":2},
        "revision":{"type":"integer"}
    }});
    let inspect = tool(
        "inspect_surface_bends",
        "Rank local bends on a smooth quad surface by contributing control ID. Levels 0 uses the current mesh. Intentional folds can also rank high.",
        schema.clone(),
    );
    schema["required"] = json!(["object", "vertices", "max_move"]);
    schema["properties"]["max_move"] = json!({"type":"number","exclusiveMinimum":0,"description":"Maximum normal travel per selected control in model units."});
    vec![
        inspect,
        tool(
            "fair_surface",
            "Reduce normal bends on a smooth quad patch at the evaluated subdivision level. Pin features. Open boundaries stay fixed.",
            schema,
        ),
    ]
}

type Vector = [f64; 3];

fn unit(v: Vector) -> Vector {
    let d = length(v);
    if d > 0.0 { mul(v, 1.0 / d) } else { [0.0; 3] }
}

fn normals(cage: &Cage<usize>) -> Vec<Vector> {
    let mut sums = vec![[0.; 3]; cage.points.len()];
    for face in &cage.faces {
        let v = &face.vertices;
        let p = |i: usize| cage.points[v[i]].position;
        let n = unit(cross(sub(p(2), p(0)), sub(p(3), p(1))));
        for &i in v {
            sums[i] = add(sums[i], n);
        }
    }
    sums.into_iter().map(unit).collect()
}

struct Row {
    span: f64,
    residual: f64,
    terms: Vec<(usize, f64)>,
}

// Follow opposite edges through regular quad fans. Subtract the interpolated
// chord at the sample's own spacing so uneven flat rows have zero residual.
fn equations(cage: &Cage<usize>, directions: &[Vector], scores: &mut [f64]) -> Vec<Row> {
    let mut fans = vec![Vec::new(); cage.points.len()];
    for face in &cage.faces {
        let v = &face.vertices;
        for i in 0..4 {
            fans[v[i]].push((v[(i + 1) % 4], v[(i + 3) % 4], v[(i + 2) % 4]));
        }
    }

    let normals = normals(cage);
    let mut rows = Vec::new();
    for (i, fan) in fans.iter().enumerate() {
        if fan.len() != 4 {
            continue;
        }
        let n = normals[i];
        let center = cage.points[i].position;
        // Include diagonals so a ridge running across both edge directions
        // cannot hide in a twisted quad.
        let mut pairs = Vec::with_capacity(4);
        for &(a, next, corner) in fan {
            let Some(&(_, other, _)) = fan.iter().find(|p| p.0 == next) else {
                continue;
            };
            let Some(&(_, _, opposite)) = fan.iter().find(|p| p.0 == other) else {
                continue;
            };
            if a < other {
                pairs.push((a, other));
                if !cage.points[i].weights.is_empty() {
                    pairs.push((corner, opposite));
                }
            }
        }
        for (a, b) in pairs {
            let left = sub(cage.points[a].position, center);
            let right = sub(cage.points[b].position, center);
            let (l, r) = (length(left), length(right));
            if l.min(r) <= 0.0 {
                continue;
            }

            let angle = (dot(unit(left), n).clamp(-1., 1.).asin()
                + dot(unit(right), n).clamp(-1., 1.).asin())
            .to_degrees()
            .abs();
            let mut terms = BTreeMap::<usize, f64>::new();
            let t = l / (l + r);
            for (j, factor) in [(a, 2. * (1. - t)), (i, -2.), (b, 2. * t)] {
                for (&k, &w) in &cage.points[j].weights {
                    *terms.entry(k).or_default() += factor * w * dot(n, directions[k]);
                }
            }
            if terms.is_empty() {
                continue;
            }
            let residual = 2. * dot(n, add(mul(left, 1. - t), mul(right, t)));
            let dominant = cage.points[i]
                .weights
                .iter()
                .max_by(|a, b| a.1.total_cmp(b.1));
            if let Some((&k, _)) = dominant {
                scores[k] = scores[k].max(angle);
            }
            rows.push(Row {
                span: (l * r).sqrt(),
                residual,
                terms: terms.into_iter().collect(),
            });
        }
    }
    // Balance the squared curvature estimate by local sample spacing.
    // Cap leverage at both extremes of an irregular grid.
    if !rows.is_empty() {
        let mut spans: Vec<_> = rows.iter().map(|r| r.span).collect();
        let mid = spans.len() / 2;
        let median = *spans.select_nth_unstable_by(mid, f64::total_cmp).1;
        for row in &mut rows {
            let scale = (median / row.span).powf(1.5).clamp(0.25, 4.);
            row.residual *= scale;
            for (_, v) in &mut row.terms {
                *v *= scale;
            }
        }
    }
    rows
}

// A diagonal bound on the normal equations permits simultaneous, symmetric
// updates. Penalize travel from the input rather than repeatedly smoothing it.
fn solve(rows: &[Row], count: usize, limit: f64, levels: u64) -> (Vec<f64>, f64, f64) {
    let penalty = 0.012 * 4_f64.powi(2 - levels as i32);
    let mut diagonal = vec![penalty; count];
    for row in rows {
        let sum: f64 = row.terms.iter().map(|(_, v)| v.abs()).sum();
        for &(k, v) in &row.terms {
            diagonal[k] += v.abs() * sum;
        }
    }

    let mut x = vec![0.; count];
    let mut gradient = vec![0.; count];
    let mut before = 0.;
    for iteration in 0..=64 {
        let mut error = 0.;
        for k in 0..count {
            gradient[k] = penalty * x[k];
        }
        for row in rows {
            let mut value = row.residual;
            for &(k, v) in &row.terms {
                value += v * x[k];
            }
            error += value * value;
            for &(k, v) in &row.terms {
                gradient[k] += v * value;
            }
        }
        if iteration == 0 {
            before = error;
        }
        if iteration == 64 {
            return (x, before, error);
        }
        for k in 0..count {
            x[k] = (x[k] - gradient[k] / diagonal[k]).clamp(-limit, limit);
        }
    }
    unreachable!()
}

fn ids(request: &Value, key: &str, allowed: &BTreeSet<u64>) -> Result<BTreeSet<u64>, String> {
    let Some(value) = request.get(key) else {
        return Ok(BTreeSet::new());
    };
    let ids: BTreeSet<u64> = serde_json::from_value(value.clone())
        .map_err(|_| format!("{key} must contain vertex IDs"))?;
    if !ids.is_subset(allowed) {
        return Err(format!("{key} outside requested object"));
    }
    Ok(ids)
}

pub(crate) fn evaluate(mesh: &Mesh, r: &Value) -> Result<(Value, Vec<Value>), String> {
    let apply = r["command"] == "fair_surface";
    let object = r["object"].as_u64().ok_or("object ID required")?;
    let source = mesh.objects.get(&object).ok_or("unknown object")?;
    let levels = r
        .get("levels")
        .map_or(Some(2), Value::as_u64)
        .filter(|n| *n <= 2)
        .ok_or("levels must be 0..2")?;
    let mut selected = ids(r, "vertices", &source.vertices)?;
    if !apply && r.get("vertices").is_none() {
        selected = source.vertices.clone();
    }
    if selected.is_empty() {
        return Err("select a smooth patch with vertices".into());
    }
    let pinned = ids(r, "pinned", &source.vertices)?;
    selected.retain(|id| !pinned.contains(id));

    let controls: Vec<_> = source.vertices.iter().copied().collect();
    let mut points: Vec<Point<usize>> = controls
        .iter()
        .map(|id| Point {
            position: mesh.vertices[id],
            ..Point::default()
        })
        .collect();
    let mut faces = Vec::new();
    let mut edges = BTreeMap::new();
    for (&id, ring) in &mesh.faces {
        if !source.vertices.contains(&ring[0]) {
            continue;
        }
        if ring.len() != 4 {
            return Err("continuity requires an all-quad object".into());
        }
        if (faces.len() + 1) * 4usize.pow(levels as u32) > 100_000 {
            return Err("continuity exceeds 100000 evaluated quads, reduce levels".into());
        }
        let vertices: Vec<_> = ring
            .iter()
            .map(|v| controls.binary_search(v).map_err(|_| "mixed object face"))
            .collect::<Result<_, _>>()?;
        for i in 0..4 {
            let key = edge(vertices[i], vertices[(i + 1) % 4]);
            *edges.entry(key).or_insert(0) += 1;
        }
        faces.push(Face {
            vertices,
            source: id,
            uvs: None,
        });
    }
    for ([a, b], count) in edges {
        if count > 2 {
            return Err("continuity requires manifold edges".into());
        }
        if count == 1 {
            selected.remove(&controls[a]);
            selected.remove(&controls[b]);
        }
    }
    if selected.is_empty() {
        return Err("no unpinned interior controls".into());
    }
    if apply && selected.len() > 16384 {
        return Err("select at most 16384 movable controls".into());
    }
    for (i, id) in controls.iter().enumerate() {
        if selected.contains(id) {
            points[i].weights.insert(i, 1.);
        }
    }

    let mut cage = Cage {
        points,
        faces,
        sharp: BTreeSet::new(),
    };
    let directions = normals(&cage);
    for _ in 0..levels {
        cage = cage.refine()?;
    }
    let mut scores = vec![0.; controls.len()];
    let rows = equations(&cage, &directions, &mut scores);
    if rows.is_empty() {
        return Err("no regular quad samples in patch".into());
    }
    let mut ranked: Vec<_> = scores
        .iter()
        .enumerate()
        .filter(|(_, s)| **s > 1e-6)
        .collect();
    ranked.sort_by(|a, b| b.1.total_cmp(a.1));
    let candidates: Vec<_> = ranked
        .iter()
        .take(8)
        .map(|&(i, s)| json!({"vertex":controls[i],"turn_degrees":s}))
        .collect();
    let mut report = json!({"object":object,"levels":levels,"controls":selected.len(),"samples":rows.len(),"candidates":candidates});
    if !apply {
        return Ok((report, vec![]));
    }

    if candidates.is_empty() {
        return Err("no measurable surface bend in patch".into());
    }
    let limit = r["max_move"]
        .as_f64()
        .filter(|v| v.is_finite() && *v > 0.)
        .ok_or("positive max_move required")?;
    let (travel, before, after) = solve(&rows, controls.len(), limit, levels);
    let mut offsets = Vec::new();
    for (i, distance) in travel.into_iter().enumerate() {
        if distance != 0. {
            offsets.push(json!({"vertex":controls[i],"delta":mul(directions[i],distance)}));
        }
    }
    if offsets.is_empty() {
        return Err("no movable normal offsets".into());
    }
    if after >= before {
        return Err("no reducible normal bend in patch".into());
    }
    report["predicted_rms"] = json!({"before":(before/rows.len() as f64).sqrt(),"after":(after/rows.len() as f64).sqrt()});
    Ok((report, offsets))
}

pub(crate) fn fair(mesh: &mut Mesh, r: &Value) -> Result<Value, String> {
    let (mut report, offsets) = evaluate(mesh, r)?;
    let edit = json!({"object":r["object"],"offsets":offsets,"validate_faces":true});
    let result = crate::surface::move_vertices(mesh, &edit)?;
    report["moved_vertices"] = result["moved_vertices"].clone();
    report["max_displacement"] = result["max_displacement"].clone();
    Ok(report)
}
