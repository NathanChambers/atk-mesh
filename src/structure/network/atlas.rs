use super::*;
use crate::surface_query::Surface;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Atlas {
    charts: Vec<Panel>,
    #[serde(default)]
    counts: BTreeMap<String, usize>,
    sampling: Option<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Panel {
    id: String,
    edges: [String; 4],
    normal: P,
    hit: usize,
    max_jump: Option<f64>,
    #[serde(default)]
    locked: bool,
}
fn rail(e: &str) -> &str {
    e.strip_prefix('-').unwrap_or(e)
}

struct Route {
    path: Vec<P>,
    distances: Vec<f64>,
    count: usize,
    users: Vec<(String, bool)>,
}
impl Route {
    fn sample(&self, i: usize) -> P {
        let s = *self.distances.last().unwrap() * i as f64 / self.count as f64;
        let j = self
            .distances
            .partition_point(|&t| t < s)
            .clamp(1, self.path.len() - 1);
        let a = self.distances[j - 1];
        lerp(
            self.path[j - 1],
            self.path[j],
            ((s - a) / (self.distances[j] - a)).clamp(0., 1.),
        )
    }
}
pub(super) fn sample_path(path: Vec<P>, samples: usize, closed: bool) -> Result<Vec<P>, String> {
    let mut distances = vec![0.];
    for pair in path.windows(2) {
        let distance = length(sub(pair[0], pair[1]));
        if distance <= 0. || !distance.is_finite() {
            return Err("collapsed flow segment".into());
        }
        distances.push(distances.last().unwrap() + distance);
    }
    let count = samples - usize::from(!closed);
    let route = Route { path, distances, count, users: Vec::new() };
    let mut points: Vec<_> = (0..samples).map(|i| route.sample(i)).collect();
    if !closed {
        points[count] = *route.path.last().unwrap();
    }
    Ok(points)
}

pub(super) fn build(mesh: &Mesh, f: &Field, r: &Value, spacing: f64) -> Result<Cage, String> {
    let spec: Atlas = serde_json::from_value(r.clone()).map_err(|e| format!("charts: {e}"))?;
    if spec.charts.is_empty() {
        return Err("expected at least one chart".into());
    }
    let mut routes = BTreeMap::new();
    let mut ids = BTreeSet::new();
    let mut opposite = BTreeMap::<_, Vec<_>>::new();
    for c in &spec.charts {
        if c.id.is_empty()
            || !ids.insert(&c.id)
            || length(c.normal) < 1e-9
            || c.max_jump.is_some_and(|v| v <= 0.)
        {
            return Err(format!("invalid chart {} or duplicate id", c.id));
        }
        for e in &c.edges {
            let id = rail(e);
            if !routes.contains_key(id) {
                let g = mesh
                    .form_guides
                    .get(id)
                    .ok_or_else(|| format!("{} missing guide {id}", c.id))?;
                if g.closed {
                    return Err(format!("split closed rail {id} at chart corners"));
                }
                let path = g.route(spec.sampling.as_deref().unwrap_or("controls"))?;
                if path.len() < 2 {
                    return Err(format!("empty rail {id}"));
                }
                let mut distances = vec![0.];
                for p in path.windows(2) {
                    let d = length(sub(p[0], p[1]));
                    if d <= f.span() * 1e-10 {
                        return Err(format!("collapsed rail {id}"));
                    }
                    distances.push(distances.last().unwrap() + d);
                }
                let count = (*distances.last().unwrap() / spacing)
                    .ceil()
                    .clamp(1., 256.) as usize;
                routes.insert(
                    id,
                    Route {
                        path,
                        distances,
                        count,
                        users: Vec::new(),
                    },
                );
            }
            let route = routes.get_mut(id).unwrap();
            let rev = e.starts_with('-');
            if route
                .users
                .iter()
                .any(|(other, dir)| other == &c.id || *dir == rev)
            {
                return Err(format!(
                    "rail {id} needs two distinct charts with opposite traversal"
                ));
            }
            route.users.push((c.id.clone(), rev));
        }
        for i in 0..2 {
            let a = rail(&c.edges[i]);
            let b = rail(&c.edges[i + 2]);
            opposite.entry(a).or_default().push(b);
            opposite.entry(b).or_default().push(a);
        }
    }
    for (k, n) in &spec.counts {
        if !routes.contains_key(k.as_str()) || !(1..=256).contains(n) {
            return Err(format!("unknown or invalid count {k}"));
        }
    }
    // Opposite sides form equivalence classes, even around a cycle.
    let mut remaining: BTreeSet<_> = routes.keys().copied().collect();
    while let Some(start) = remaining.pop_first() {
        let mut group = BTreeSet::from([start]);
        let mut stack = vec![start];
        while let Some(k) = stack.pop() {
            for &next in &opposite[k] {
                if remaining.remove(next) {
                    group.insert(next);
                    stack.push(next)
                }
            }
        }
        let locks: BTreeMap<_, _> = group
            .iter()
            .filter_map(|&k| spec.counts.get(k).map(|&n| (k, n)))
            .collect();
        let count = locks
            .values()
            .copied()
            .next()
            .unwrap_or_else(|| group.iter().map(|k| routes[k].count).max().unwrap());
        if locks.values().any(|&n| n != count) {
            return Err(format!("conflicting opposite rail counts {locks:?}"));
        }
        for k in group {
            routes.get_mut(k).unwrap().count = count
        }
    }
    let mut reached = BTreeSet::from([spec.charts[0].id.clone()]);
    loop {
        let size = reached.len();
        for r in routes.values() {
            if r.users.iter().any(|(id, _)| reached.contains(id)) {
                reached.extend(r.users.iter().map(|v| v.0.clone()))
            }
        }
        if size == reached.len() {
            break;
        }
    }
    if reached.len() != ids.len() {
        return Err("disconnected charts: reuse shared rail names".into());
    }
    let mut cage = Cage::default();
    let mut seams = BTreeMap::new();
    let mut corners = Vec::new();
    let mut meta = json!({"method":"network","charts":{},"seams":{}});
    for (&id, route) in &routes {
        let mut indices = vec![];
        for i in 0..=route.count {
            let p = route.sample(i);
            if i == 0 || i == route.count {
                if let Some(&j) = corners
                    .iter()
                    .find(|&&j| length(sub(p, cage.points[j])) < f.span() * 1e-8)
                {
                    indices.push(j);
                    continue;
                }
                corners.push(cage.points.len());
            }
            if cage.points.len() >= CAGE_POINT_LIMIT {
                return Err("too many guide samples".into());
            }
            indices.push(cage.points.len());
            cage.points.push(p);
        }
        meta["seams"][id] =
            json!({"indices":indices,"charts":route.users.iter().map(|v|&v.0).collect::<Vec<_>>()});
        seams.insert(id, indices);
    }
    for c in &spec.charts {
        let edges = c.edges.each_ref().map(|e| {
            let mut seq = seams[rail(e)].clone();
            if e.starts_with('-') {
                seq.reverse()
            }
            seq
        });
        for i in 0..4 {
            if edges[i].last() != edges[(i + 1) % 4].first() {
                return Err(format!(
                    "{}: align endpoints {} and {}",
                    c.id,
                    c.edges[i],
                    c.edges[(i + 1) % 4]
                ));
            }
        }
        let start = cage.quads.len();
        let n = unit(c.normal);
        let middle = lerp(f.bounds[0], f.bounds[1], 0.5);
        let jump = c.max_jump.unwrap_or(spacing * 2.);
        emit(
            &mut cage,
            edges,
            |p| p,
            |p| {
                let center = add(p, mul(n, dot(sub(middle, p), n)));
                let delta = mul(n, f.span() * 2.);
                let hits = f.crossings(add(center, delta), sub(center, delta), 1024);
                let hit = hits.get(c.hit).ok_or_else(|| {
                    format!(
                        "{}: hit {} missing near {p:?}, found {}",
                        c.id,
                        c.hit,
                        hits.len()
                    )
                })?;
                if length(sub(p, hit.point)) > jump || dot(hit.normal, n).abs() < 1e-5 {
                    return Err(format!(
                        "{}: grazing or distant hit near {p:?}, inspect frame and max_jump",
                        c.id
                    ));
                }
                Ok(hit.point)
            },
        )?;
        meta["charts"][&c.id] = json!({"range":[start,cage.quads.len()],"edges":c.edges,"locked":c.locked,"normal":n,"hit":c.hit});
    }
    cage.info = meta;
    cage.validate()?;
    Ok(cage)
}
