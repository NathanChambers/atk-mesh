use crate::{Mesh, geometry::*, patches};
use serde_json::{Value, json};
use std::collections::BTreeMap;

type Point = [f64; 3];

#[derive(Default)]
struct Layout {
    points: Vec<Value>,
    quads: Vec<[usize; 4]>,
}

impl Layout {
    fn row(&mut self, values: impl IntoIterator<Item = Value>) -> Vec<usize> {
        let start = self.points.len();
        self.points.extend(values);
        (start..self.points.len()).collect()
    }

    fn join(&mut self, a: &[usize], b: &[usize]) {
        self.quads
            .extend(crate::layout::row_quads(a.len(), true, |i| a[i], |i| b[i]));
    }
}

fn center(mesh: &Mesh, ids: &[u64]) -> Point {
    mul(
        ids.iter().fold([0.; 3], |p, id| add(p, mesh.vertices[id])),
        1. / ids.len() as f64,
    )
}

fn align(mesh: &Mesh, ring: &mut [u64], direction: Point) {
    let i = ring
        .iter()
        .enumerate()
        .max_by(|(_, a), (_, b)| {
            dot(mesh.vertices[a], direction).total_cmp(&dot(mesh.vertices[b], direction))
        })
        .unwrap()
        .0;
    ring.rotate_left(i);
}

// A staggered intermediate ring avoids collinear corners in the three-quad reduction.
fn transition(mesh: &Mesh, fine: &mut [u64], coarse: &[u64], phase: usize) -> Layout {
    let mut layout = Layout::default();
    let origin = center(mesh, fine);
    let end = center(mesh, coarse);
    let axis = sub(end, origin);
    let n = fine.len();
    align(mesh, fine, sub(mesh.vertices[&coarse[0]], end));
    fine.rotate_right(1);
    let start = layout.row(fine.iter().map(|v| json!(v)));
    let finish = layout.row(coarse.iter().map(|v| json!(v)));
    let mid = layout.row(fine.iter().enumerate().map(|(i, id)| {
        let t = if i % 4 == phase + 1 { 0.25 } else { 0.46 };
        json!(add(mesh.vertices[id], mul(axis, t)))
    }));
    layout.join(&start, &mid);
    for i in (phase..n).step_by(4) {
        let a = |j: usize| mid[(i + j) % n];
        let b = |j: usize| finish[(i / 2 + j) % finish.len()];
        layout.quads.extend(crate::layout::reduction(a, b));
    }
    layout
}

fn branch(mesh: &Mesh, rings: &mut [Vec<u64>]) -> Layout {
    let mut layout = Layout::default();
    let base = center(mesh, &rings[0]);
    let a = center(mesh, &rings[1]);
    let b = center(mesh, &rings[2]);
    let axis = sub(lerp(a, b, 0.5), base);
    let across = sub(a, b);
    for ring in rings.iter_mut() {
        align(mesh, ring, across);
    }
    let n = rings[1].len();
    let mut trunk = layout.row(rings[0].iter().map(|id| json!(id)));
    for t in [0.21, 0.4] {
        let next = layout.row(
            rings[0]
                .iter()
                .map(|id| json!(add(lerp(mesh.vertices[id], base, t * 0.15), mul(axis, t)))),
        );
        layout.join(&trunk, &next);
        trunk = next;
    }
    let mut seam = vec![0; 2 * n];
    let mut inner = [0; 2];
    for side in 0..2 {
        let ring = &rings[side + 1];
        let origin = center(mesh, ring);
        let roots: Vec<_> = ring
            .iter()
            .enumerate()
            .map(|(i, id)| {
                let angle = std::f64::consts::TAU * i as f64 / n as f64;
                let inward = if side == 0 { -angle.cos() } else { angle.cos() };
                let lift = 0.4 - 0.07 * inward.max(0.).powi(4);
                add(lerp(origin, mesh.vertices[id], 1.06), mul(axis, -lift))
            })
            .collect();
        let root = layout.row(roots.iter().map(|p| json!(p)));
        let mid = layout.row(
            roots
                .iter()
                .zip(ring)
                .map(|(p, id)| json!(lerp(*p, mesh.vertices[id], 0.5))),
        );
        let tip = layout.row(ring.iter().map(|id| json!(id)));
        layout.join(&root, &mid);
        layout.join(&mid, &tip);
        inner[side] = root[(1 - side) * n / 2];
        for k in 1..n {
            seam[(side * n + 2 * n + k - n / 2) % (2 * n)] =
                root[(side * n / 2 + n + k - n / 2) % n];
        }
    }
    for i in [n / 2, 3 * n / 2] {
        let p = lerp(base, mesh.vertices[&rings[0][i]], 0.64);
        seam[i] = layout.row([json!(add(p, mul(axis, 0.55)))])[0];
    }
    layout.join(&trunk, &seam);
    let hub = layout.row([json!(add(base, mul(axis, 0.61)))])[0];
    let l = n / 2;
    let r = 3 * l;
    let rim = [
        seam[l - 1],
        seam[l],
        seam[l + 1],
        inner[1],
        seam[r - 1],
        seam[r],
        seam[r + 1],
        inner[0],
    ];
    for i in (0..8).step_by(2) {
        layout
            .quads
            .push([rim[(i + 7) % 8], rim[i], rim[(i + 1) % 8], hub]);
    }
    layout
}

pub(super) fn build(mesh: &mut Mesh, request: &Value) -> Result<Value, String> {
    let object = crate::surface_ops::object(mesh, request)?;
    if request["mode"] != "append" || request["closed"] == false {
        return Err("routing requires mode append and closed rims".into());
    }
    for key in ["sections", "guides", "contours", "envelope_guide"] {
        if request.get(key).is_some() {
            return Err(format!("route uses only loops, remove {key}"));
        }
    }
    let mut rings: Vec<Vec<u64>> = serde_json::from_value(request["loops"].clone())
        .map_err(|_| "provide closed loops of existing IDs")?;
    let split = match request["route"].as_str() {
        Some("branch") => true,
        Some("transition") => false,
        _ => return Err("use branch or transition".into()),
    };
    if rings.len() != if split { 3 } else { 2 } {
        return Err("transition needs two loops, branch needs three".into());
    }
    let n = rings[0].len();
    if !(8..=2048).contains(&n) || n % 4 != 0 || rings[1..].iter().any(|r| r.len() * 2 != n) {
        return Err(
            "first rim must be divisible by four and twice each following rim (8..2048)".into(),
        );
    }
    let mut edges = BTreeMap::new();
    let mut old = 0;
    for face in mesh.faces.values() {
        if !mesh.objects[&object].vertices.contains(&face[0]) {
            continue;
        }
        old += 1;
        for (&a, &b) in face.iter().zip(face.iter().cycle().skip(1)) {
            let count = edges.entry((a.min(b), a.max(b))).or_insert(0i32);
            *count += if a < b { 1 } else { -1 };
        }
    }
    for (i, ring) in rings.iter_mut().enumerate() {
        let mut winding = 0;
        for (&a, &b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
            let sign =
                edges.get(&(a.min(b), a.max(b))).copied().unwrap_or(0) * if a < b { 1 } else { -1 };
            if sign.abs() != 1 || winding != 0 && sign != winding {
                return Err("expected ordered open boundary edges on object".into());
            }
            winding = sign;
        }
        if (winding == 1) == (i == 0) {
            ring.reverse();
        }
    }
    let budget = request
        .get("face_budget")
        .map(|v| v.as_u64().ok_or("face_budget must be an integer"))
        .transpose()?
        .unwrap_or(u64::MAX);
    let mut candidates = Vec::new();
    let mut best = None;
    let mut failure = String::new();
    for phase in if split { vec![0] } else { vec![0, 2] } {
        let layout = if split {
            branch(mesh, &mut rings)
        } else {
            let mut fine = rings[0].clone();
            transition(mesh, &mut fine, &rings[1], phase)
        };
        let total = old + layout.quads.len();
        if total as u64 > budget {
            return Err(format!(
                "route requires {total} total faces, budget {budget}"
            ));
        }
        let mut test = mesh.clone();
        let surface =
            json!({"object":object,"mode":"append","points":layout.points,"polygons":layout.quads});
        let mut result = match patches::add_surface(&mut test, &surface) {
            Ok(result) => result,
            Err(err) => {
                failure = err;
                continue;
            }
        };
        let faces = serde_json::from_value(result["created_faces"].clone()).unwrap();
        let quality = crate::surface_intent::preview_quality(&test, &faces)?;
        let score = quality["aspect_p95"].as_f64().unwrap_or(f64::MAX);
        candidates.push(json!({"phase":phase,"total_faces":total,"quality":quality}));
        if best
            .as_ref()
            .is_none_or(|(previous, _, _)| score < *previous)
        {
            result["phase"] = json!(phase);
            best = Some((score, test, result));
        }
    }
    let (_, chosen, mut result) = best.ok_or(failure)?;
    let mut incident = BTreeMap::<u64, usize>::new();
    for face in chosen.faces.values() {
        for id in face {
            *incident.entry(*id).or_default() += 1;
        }
    }
    let irregular: Vec<_> = result["vertices"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|id| {
            let count = incident[&id.as_u64()?];
            (count != 4).then(|| json!({"vertex":id,"incident_faces":count}))
        })
        .collect();
    result["irregular"] = json!(irregular);
    *mesh = chosen;
    result["routes"] = json!(candidates);
    Ok(result)
}
