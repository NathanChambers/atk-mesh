use super::*;
mod atlas;
pub(crate) mod flow;
use crate::geometry::{cross, dot};
use rstar::{AABB, RTree, RTreeObject};
const CAGE_POINT_LIMIT: usize = 16000;

struct Segment {
    start: P,
    delta: P,
}

impl RTreeObject for Segment {
    type Envelope = AABB<P>;

    fn envelope(&self) -> Self::Envelope {
        // Include the same endpoint tolerance as the intersection test.
        let start = add(self.start, mul(self.delta, -1e-7));
        let end = add(self.start, mul(self.delta, 1.0000001));
        AABB::from_corners(start, end)
    }
}
type Edge = (usize, usize);
fn key(a: usize, b: usize) -> Edge {
    (a.min(b), a.max(b))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Network {
    normal: P,
    guides: Vec<String>,
    sampling: Option<String>,
    #[serde(default)]
    counts: BTreeMap<String, usize>,
    #[serde(default)]
    poles: Vec<P>,
    #[serde(default)]
    relax_depth: u8,
    #[serde(default)]
    corner: usize,
}

struct Chart<'a> {
    field: &'a Field,
    n: P,
    u: P,
    v: P,
}

impl Chart<'_> {
    fn uv(&self, p: P) -> P {
        [dot(p, self.u), dot(p, self.v), 0.]
    }
    fn lift(&self, uv: P) -> Result<P, String> {
        let middle = lerp(self.field.bounds[0], self.field.bounds[1], 0.5);
        let p = add(mul(self.u, uv[0]), mul(self.v, uv[1]));
        let origin = add(p, mul(self.n, dot(middle, self.n)));
        let span = self.field.span();
        crate::surface_query::first_field_hit(self.field, origin, self.n, span)
    }
}

fn det(a: P, b: P) -> f64 {
    cross(a, b)[2]
}
fn node(nodes: &mut Vec<P>, p: P, tol: f64) -> usize {
    if let Some(i) = nodes.iter().position(|&q| length(sub(q, p)) <= tol) {
        return i;
    }
    nodes.push(p);
    nodes.len() - 1
}
fn faces(nodes: &[P], edges: &BTreeMap<Edge, usize>) -> Result<Vec<Vec<usize>>, String> {
    let mut links = vec![Vec::new(); nodes.len()];
    for &(a, b) in edges.keys() {
        links[a].push(b);
        links[b].push(a)
    }
    for (i, row) in links.iter_mut().enumerate() {
        if row.len() < 2 {
            return Err(format!("dangling route at chart point {:?}", nodes[i]));
        }
        let angle = |j: usize| {
            let p = sub(nodes[j], nodes[i]);
            p[1].atan2(p[0])
        };
        row.sort_by(|&a, &b| angle(a).total_cmp(&angle(b)));
    }
    let mut seen = BTreeSet::new();
    let mut result = Vec::new();
    for &(a, b) in edges.keys() {
        for start in [(a, b), (b, a)] {
            let mut path = Vec::new();
            let mut pair = start;
            let mut area = 0.;
            while seen.insert(pair) {
                let (i, j) = pair;
                path.push(i);
                area += det(nodes[i], nodes[j]);
                let row = &links[j];
                let k = row.iter().position(|&x| x == i).unwrap();
                pair = (j, row[(k + row.len() - 1) % row.len()]);
            }
            if area > 0. && !path.is_empty() {
                result.push(path)
            }
        }
    }
    if result.is_empty() {
        return Err("guide network needs enclosed patches".into());
    }
    Ok(result)
}

fn patch(chart: &Chart, cage: &mut Cage, edges: [Vec<usize>; 4]) -> Result<(), String> {
    emit(cage, edges, |p| chart.uv(p), |p| chart.lift(p))
}

fn emit(
    cage: &mut Cage,
    edges: [Vec<usize>; 4],
    project: impl Fn(P) -> P,
    lift: impl Fn(P) -> Result<P, String>,
) -> Result<(), String> {
    let [bottom, right, mut top, mut left] = edges;
    top.reverse();
    left.reverse();
    let w = bottom.len() - 1;
    let h = left.len() - 1;
    if top.len() != w + 1 || right.len() != h + 1 {
        return Err("unmatched quad sides".into());
    }
    if cage.points.len() + w * h > CAGE_POINT_LIMIT {
        return Err("reduce guide sampling".into());
    }
    let mut prev = bottom.clone();
    for j in 1..=h {
        let mut row = vec![left[j]];
        for i in 1..w {
            if j == h {
                row.push(top[i]);
                continue;
            }
            let u = i as f64 / w as f64;
            let v = j as f64 / h as f64;
            let uv = |k: usize| project(cage.points[k]);
            let a = lerp(uv(bottom[i]), uv(top[i]), v);
            let b = lerp(uv(left[j]), uv(right[j]), u);
            let base = lerp(
                lerp(uv(bottom[0]), uv(bottom[w]), u),
                lerp(uv(top[0]), uv(top[w]), u),
                v,
            );
            let p = lift(sub(add(a, b), base))?;
            row.push(cage.points.len());
            cage.points.push(p);
        }
        row.push(right[j]);
        crate::layout::strip(&mut cage.quads, &prev, &row);
        prev = row;
    }
    Ok(())
}

pub(super) fn build(mesh: &Mesh, f: &Field, r: &Value, spacing: f64) -> Result<Cage, String> {
    if let Some(spec) = r.get("flow") {
        if r.as_object().unwrap().len() != 1 {
            return Err("choose network.flow or a chart network".into());
        }
        return flow::compile(mesh, spec);
    }
    if r.get("charts").is_some(){return atlas::build(mesh,f,r,spacing)}
    let net: Network = serde_json::from_value(r.clone()).map_err(|e| e.to_string())?;
    let n = unit(net.normal);
    if length(n) < 0.9 {
        return Err("expected network normal".into());
    }
    let u = unit(cross(
        if n[1].abs() < 0.9 {
            [0., 1., 0.]
        } else {
            [0., 0., 1.]
        },
        n,
    ));
    let chart = Chart {
        field: f,
        n,
        u,
        v: cross(n, u),
    };
    let tol = f.span() * 1e-7;
    if net.relax_depth > 12 {
        return Err("maximum 12 depth relaxation steps".into());
    }
    let mut lines = Vec::new();
    for id in &net.guides {
        let g = mesh
            .form_guides
            .get(id)
            .ok_or_else(|| format!("unknown flow guide {id}"))?;
        let mut pts = g.route(net.sampling.as_deref().unwrap_or("controls"))?;
        if g.closed {
            pts.push(pts[0]);
        }
        for pair in pts.windows(2) {
            let a = chart.uv(pair[0]);
            let d = sub(chart.uv(pair[1]), a);
            if length(d) < tol {
                return Err(format!("guide {id} collapses in projection"));
            }
            lines.push((a, d, id));
        }
    }
    let segments = lines.iter().map(|&(start, delta, _)| Segment { start, delta });
    let index = RTree::bulk_load(segments.collect());
    let mut nodes = Vec::new();
    let mut counts = BTreeMap::new();
    for &(a, d, id) in &lines {
        let mut ts = vec![0., 1.];
        let bounds = AABB::from_corners(a, add(a, d));
        for &Segment { start: b, delta: e } in index.locate_in_envelope_intersecting(bounds) {
            let den = det(d, e);
            if den.abs() < tol * tol {
                continue;
            }
            let t = det(sub(b, a), e) / den;
            let s = det(sub(b, a), d) / den;
            if (0.0..=1.).contains(&t) && (-1e-7..=1.0000001).contains(&s) {
                ts.push(t)
            }
        }
        ts.sort_by(f64::total_cmp);
        for pair in ts.windows(2) {
            let x = node(&mut nodes, add(a, mul(d, pair[0])), tol);
            let y = node(&mut nodes, add(a, mul(d, pair[1])), tol);
            if x == y {
                continue;
            }
            let count = net
                .counts
                .get(id)
                .copied()
                .unwrap_or_else(|| (length(sub(nodes[x], nodes[y])) / spacing).ceil() as usize);
            if !(1..=128).contains(&count) {
                return Err("edge counts must be 1..128".into());
            }
            if counts.insert(key(x, y), count).is_some() {
                return Err("overlapping guide edges".into());
            }
            if nodes.len() > CAGE_POINT_LIMIT {
                return Err("too many guide samples".into());
            }
        }
    }
    let regions = faces(&nodes, &counts)?;
    // Resolve integer subdivisions across each strip. Non-four-sided cells need midpoints.
    loop {
        let mut changed = false;
        for row in &regions {
            let len = row.len();
            for i in 0..len {
                let a = key(row[i], row[(i + 1) % len]);
                let k = if len == 4 {
                    counts[&a].max(counts[&key(row[(i + 2) % 4], row[(i + 3) % 4])])
                } else {
                    counts[&a]
                        .max(counts[&key(row[(i + 1) % len], row[(i + 2) % len])])
                        .next_multiple_of(2)
                };
                if counts[&a] < k {
                    counts.insert(a, k);
                    changed = true
                }
            }
        }
        if !changed {
            break;
        }
    }
    let mut cage = Cage::default();
    for &p in &nodes {
        cage.points.push(chart.lift(p)?);
    }
    let mut edges = BTreeMap::new();
    for (&(a, b), &k) in &counts {
        if cage.points.len() + k > CAGE_POINT_LIMIT {
            return Err("too many guide samples".into());
        }
        let mut row = vec![a];
        for i in 1..k {
            row.push(cage.points.len());
            cage.points
                .push(chart.lift(lerp(nodes[a], nodes[b], i as f64 / k as f64))?);
        }
        row.push(b);
        edges.insert((a, b), row.clone());
        row.reverse();
        edges.insert((b, a), row);
    }
    let mut poles = Vec::new();
    for row in &regions {
        let m = row.len();
        let sides: Vec<_> = (0..m)
            .map(|i| edges[&(row[i], row[(i + 1) % m])].clone())
            .collect();
        if m == 4 {
            patch(&chart, &mut cage, std::array::from_fn(|i| sides[i].clone()))?;
            continue;
        }
        if m >= 8 && m % 4 == 0 && net.poles.get(poles.len()).is_none() {
            let rim: Vec<_> = sides
                .iter()
                .flat_map(|s| s.iter().take(s.len() - 1).copied())
                .collect();
            let span = rim.len() / 4;
            let shift = net.corner % rim.len();
            let rails = std::array::from_fn(|k| {
                (0..=span)
                    .map(|i| rim[(k * span + i + shift) % rim.len()])
                    .collect()
            });
            patch(&chart, &mut cage, rails)?;
            continue;
        }
        let center = net
            .poles
            .get(poles.len())
            .map(|&p| chart.uv(p))
            .unwrap_or_else(|| {
                mul(
                    row.iter().fold([0.; 3], |s, &i| add(s, nodes[i])),
                    1. / m as f64,
                )
            });
        let id = cage.points.len();
        cage.points.push(chart.lift(center)?);
        poles.push(id);
        let mut spokes = Vec::new();
        // Pair half-edges through the pole. Equalize incompatible counts at the graph level.
        for i in 0..m {
            let side = &sides[i];
            let mid = side[side.len() / 2];
            let mut spoke = vec![mid];
            let count = sides[(i + 1) % m].len() / 2;
            for j in 1..count {
                spoke.push(cage.points.len());
                cage.points.push(chart.lift(lerp(
                    chart.uv(cage.points[mid]),
                    center,
                    j as f64 / count as f64,
                ))?);
            }
            spoke.push(id);
            spokes.push(spoke);
        }
        for i in 0..m {
            let prev = (i + m - 1) % m;
            let mut rev = spokes[prev].clone();
            rev.reverse();
            patch(
                &chart,
                &mut cage,
                [
                    sides[i][..=sides[i].len() / 2].to_vec(),
                    spokes[i].clone(),
                    rev,
                    sides[prev][sides[prev].len() / 2..].to_vec(),
                ],
            )?;
        }
    }
    if net.poles.len() > poles.len() {
        return Err("more pole controls than non-four-sided regions".into());
    }
    // Relax only along the viewing direction. Projected guide routes stay fixed.
    if net.relax_depth > 0 {
        let neighbors = cage.neighbors();
        for _ in 0..net.relax_depth {
            let old = cage.points.clone();
            for (i, p) in cage.points.iter_mut().enumerate() {
                if neighbors[i].is_empty() {
                    continue;
                }
                let dz = neighbors[i]
                    .iter()
                    .map(|&j| dot(sub(old[j], *p), n))
                    .sum::<f64>()
                    / neighbors[i].len() as f64;
                *p = add(*p, mul(n, dz * 0.45));
            }
        }
    }
    cage.info = json!({"method":"network","regions":regions,"junctions":nodes,"edges":counts.iter().map(|(&(a,b),n)|json!([a,b,n])).collect::<Vec<_>>(),"poles":poles});
    Ok(cage)
}
