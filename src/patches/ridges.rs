use crate::{Mesh, diagnostics, geometry::*, normals::unit};
use serde::Deserialize;
use serde_json::{Value, json};
use spade::{ConstrainedDelaunayTriangulation, Point2, Triangulation};
use std::collections::{BTreeMap, BTreeSet};

type Point = [f64; 3];
type Net = ConstrainedDelaunayTriangulation<Point2<f64>>;
mod sheet;
pub(crate) use sheet::fit_sheet;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Patch {
    sheet: Option<sheet::Sheet>,
    normal: Point,
    up: Point,
    spacing: f64,
    #[serde(default)]
    paths: Vec<Profile>,
    #[serde(default)]
    fairing: u8,
    #[serde(default)]
    fields: Vec<Field>,
    #[serde(default)]
    guide_fields: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Profile {
    guide: String,
    #[serde(default = "default_height")]
    height: f64,
    #[serde(default)]
    curl: f64,
    #[serde(default)]
    join_start: bool,
    #[serde(default)]
    join_end: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Field {
    center: Point,
    radii: [f64; 2],
    depth: f64,
    #[serde(default)]
    tilt: f64,
}

fn default_height() -> f64 {
    1.
}

struct Path {
    profile: Profile,
    samples: Vec<(Point, f64)>,
}

struct Frame {
    normal: Point,
    right: Point,
    up: Point,
}

impl Frame {
    fn project(&self, p: Point) -> Point {
        [dot(p, self.right), dot(p, self.up), 0.]
    }

    fn lift(&self, p: Point, depth: f64) -> Point {
        add(
            add(mul(self.right, p[0]), mul(self.up, p[1])),
            mul(self.normal, depth),
        )
    }
}

fn area(a: Point, b: Point, c: Point) -> f64 {
    cross(sub(b, a), sub(c, a))[2]
}

fn segment(p: Point, a: Point, b: Point) -> (Point, f64) {
    let v = sub(b, a);
    let t = (dot(sub(p, a), v) / dot(v, v)).clamp(0., 1.);
    (lerp(a, b, t), t)
}

fn distance(p: Point, rim: &[Point]) -> f64 {
    let mut inside = false;
    let mut nearest = f64::INFINITY;
    for (&a, &b) in rim.iter().zip(rim.iter().cycle().skip(1)) {
        if (a[1] > p[1]) != (b[1] > p[1])
            && p[0] < a[0] + (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1])
        {
            inside = !inside;
        }
        nearest = nearest.min(length(sub(p, segment(p, a, b).0)));
    }
    if inside { nearest } else { -nearest }
}

impl Path {
    fn read(
        mesh: &Mesh,
        frame: &Frame,
        mut profile: Profile,
        spacing: f64,
    ) -> Result<Self, String> {
        let guide = mesh
            .form_guides
            .get(&profile.guide)
            .ok_or_else(|| format!("unknown guide {}", profile.guide))?;
        match guide.role.as_deref() {
            Some("valley") => profile.height = -profile.height.abs(),
            Some("flow") => profile.height = 0.,
            Some("landmark" | "boundary" | "attachment" | "free_edge") => {
                return Err("this guide role cannot drive an open relief path".into());
            }
            _ => {}
        }
        if guide.closed || profile.curl.abs() > 1.5 || profile.height.abs() > 5. {
            return Err("use an open ridge with |curl| <= 1.5 and |height| <= 5".into());
        }
        let [a, b] = guide.envelope()?;
        let mut samples = Vec::new();
        for (p, q) in a.into_iter().zip(b) {
            let width = length(sub(q, p));
            if dot(sub(q, p), frame.normal).abs() < width * 0.999 {
                return Err("ridge thickness direction must be parallel to patch normal".into());
            }
            let c = frame.project(lerp(p, q, 0.5));
            if samples
                .last()
                .is_some_and(|&(v, _)| length(sub(c, v)) < spacing * 1e-6)
            {
                return Err("guide collapses in projection".into());
            }
            samples.push((c, width));
        }
        if !samples.iter().any(|&(_, w)| w > 0.) {
            return Err("ridge needs positive width".into());
        }
        Ok(Self { profile, samples })
    }

    fn stations(&self, spacing: f64) -> Result<Vec<Point>, String> {
        let mut total = 0.;
        let mut lengths = vec![0.];
        for pair in self.samples.windows(2) {
            total += length(sub(pair[0].0, pair[1].0));
            lengths.push(total);
        }
        let count = (total / spacing).round().max(2.) as usize;
        if count > 512 {
            return Err("increase spacing; too many stations".into());
        }
        let mut points = Vec::new();
        for i in 0..=count {
            let d = total * i as f64 / count as f64;
            let j = lengths
                .partition_point(|&x| x < d)
                .clamp(1, lengths.len() - 1);
            let t = (d - lengths[j - 1]) / (lengths[j] - lengths[j - 1]);
            points.push(lerp(self.samples[j - 1].0, self.samples[j].0, t));
        }
        Ok(points)
    }

    fn relief(&self, p: Point) -> Point {
        let mut best = [0.0_f64; 3];
        for (index, pair) in self.samples.windows(2).enumerate() {
            let [(a, w), (b, v)] = [pair[0], pair[1]];
            let (q, t) = segment(p, a, b);
            let width = w + (v - w) * t;
            if width <= 0. {
                continue;
            }
            let delta = sub(p, q);
            let r = length(delta) / width;
            let height = width * self.profile.height * (-3. * r * r).exp();
            if height.abs() <= best[2].abs() {
                continue;
            }
            let before = self.samples[index.saturating_sub(1)].0;
            let after = self.samples[(index + 2).min(self.samples.len() - 1)].0;
            let tangent = unit(lerp(unit(sub(b, before)), unit(sub(after, a)), t));
            let side = [-tangent[1], tangent[0], 0.];
            let shift = self.profile.curl * width * (-4. * r * r).exp();
            best = [side[0] * shift, side[1] * shift, height];
        }
        best
    }
}

fn insert(net: &mut Net, points: &mut Vec<Point>, p: Point) -> Result<usize, String> {
    let id = net
        .insert(Point2::new(p[0], p[1]))
        .map_err(|_| "invalid projected station")?
        .index();
    if id != points.len() {
        return Err("duplicate projected station; join the branch explicitly".into());
    }
    points.push(p);
    Ok(id)
}

fn constrain(net: &mut Net, a: usize, b: usize) -> Result<(), String> {
    let u = spade::handles::FixedVertexHandle::from_index(a);
    let v = spade::handles::FixedVertexHandle::from_index(b);
    if a == b
        || !net.can_add_constraint(u, v)
        || !net.add_constraint(u, v)
        || !net.exists_constraint(u, v)
    {
        return Err(
            "crossing or overlapping paths; mark a shared endpoint or separate guides".into(),
        );
    }
    Ok(())
}

fn edge(a: usize, b: usize) -> (usize, usize) {
    (a.min(b), a.max(b))
}

// Preserve constraint edges, but dissolve the best diagonals before splitting
// cells. A regular four-sided cell then has no extraordinary interior vertex.
fn cells(net: &Net, points: &[Point], outer: &[Point]) -> Vec<Vec<usize>> {
    let mut triangles = Vec::new();
    let mut shared = BTreeMap::new();
    let mut pairs = Vec::new();
    for face in net.inner_faces() {
        let ids = face.vertices().map(|v| v.index());
        let [a, b, c] = ids.map(|id| points[id]);
        if distance(mul(add(add(a, b), c), 1. / 3.), outer) <= 0. {
            continue;
        }
        let index = triangles.len();
        triangles.push(ids.to_vec());
        for e in face.adjacent_edges() {
            if e.is_constraint_edge() {
                continue;
            }
            let u = e.from().index();
            let v = e.to().index();
            let w = e.next().to().index();
            if let Some((other, d)) = shared.insert(edge(u, v), (index, w)) {
                let q = [u, d, v, w];
                let mut quality = 1.0_f64;
                for i in 0..4 {
                    let p = points[q[i]];
                    let next = unit(sub(points[q[(i + 1) % 4]], p));
                    let prev = unit(sub(points[q[(i + 3) % 4]], p));
                    quality = quality.min(cross(next, prev)[2]);
                }
                if quality > 0.56 {
                    pairs.push((quality, index, other, q));
                }
            }
        }
    }
    pairs.sort_by(|a, b| b.0.total_cmp(&a.0));
    for (_, i, j, q) in pairs {
        if triangles[i].len() == 3 && triangles[j].len() == 3 {
            triangles[i] = q.to_vec();
            triangles[j].clear();
        }
    }
    triangles.retain(|t| !t.is_empty());
    triangles
}

pub(super) fn build(
    mesh: &mut Mesh,
    request: &Value,
    input: &Value,
    faces: &BTreeSet<u64>,
    boundary: &[u64],
) -> Result<Value, String> {
    for key in [
        "grid_corners",
        "grid_interior",
        "grid_faces",
        "opening_guides",
        "guide_sampling",
        "interior",
        "polygons",
        "panel_insets",
    ] {
        if request.get(key).is_some() {
            return Err(format!("ridge_patch cannot take {key}"));
        }
    }
    let mut patch: Patch =
        serde_json::from_value(input.clone()).map_err(|e| format!("ridge_patch: {e}"))?;
    let step = patch.spacing;
    let normal = unit(patch.normal);
    let right = unit(cross(patch.up, normal));
    let up = cross(normal, right);
    if patch.guide_fields.len() > 32 {
        return Err("too many guide fields".into());
    }
    for key in &patch.guide_fields {
        let g = mesh
            .form_guides
            .get(key)
            .ok_or_else(|| format!("unknown field guide {key}"))?;
        let [side, center, top] = g.points.as_slice() else {
            return Err("field guide needs side, peak and top controls".into());
        };
        let h = dot(sub(*top, *center), up);
        let sign = match g.role.as_deref() {
            Some("ridge") => 1.,
            Some("valley") => -1.,
            _ => return Err("field guide needs ridge or valley role".into()),
        };
        if g.closed || h <= 0. {
            return Err("field guide must be open and top must be above peak".into());
        }
        patch.fields.push(Field {
            center: *center,
            radii: [dot(sub(*side, *center), right).abs(), h],
            depth: sign * dot(sub(*center, *side), normal).abs(),
            tilt: dot(sub(*top, *center), right) / h,
        });
    }
    if step <= 0.
        || length(right) < 0.99
        || length(normal) < 0.99
        || patch.paths.len() > 16
        || (patch.sheet.is_none() && patch.paths.is_empty())
        || patch.fields.len() > 32
        || patch
            .fields
            .iter()
            .any(|f| f.radii.iter().any(|&r| r <= 0.))
    {
        return Err("need independent normal and up, positive spacing and radii, 1..16 paths and at most 32 fields".into());
    }
    let frame = Frame {
        normal,
        right,
        up: cross(normal, right),
    };
    if faces.len() > 4096 {
        return Err("reduce the selected patch".into());
    }
    let paths = patch
        .paths
        .into_iter()
        .map(|p| Path::read(mesh, &frame, p, step))
        .collect::<Result<Vec<_>, _>>()?;
    if paths.iter().map(|p| p.samples.len()).sum::<usize>() > 4096 {
        return Err("too many guide samples".into());
    }
    if let Some(sheet) = &patch.sheet {
        return sheet::build(
            mesh,
            request,
            faces,
            boundary,
            &frame,
            &paths,
            &patch.fields,
            sheet,
            step,
            patch.fairing,
        );
    }
    if patch.fairing > 8 {
        return Err("fairing must be 0..8".into());
    }
    let mut rim = boundary.to_vec();
    if rim.len() < 6 || rim.len() % 2 != 0 || rim.len() > 512 {
        return Err("provide an even disk perimeter of 6..512 edges".into());
    }
    let turn = |i: usize| {
        let p = frame.project(mesh.vertices[&rim[i]]);
        let a = frame.project(mesh.vertices[&rim[(i + rim.len() - 1) % rim.len()]]);
        let b = frame.project(mesh.vertices[&rim[(i + 1) % rim.len()]]);
        length(sub(p, segment(p, a, b).0))
    };
    let costs: [f64; 2] = std::array::from_fn(|k| (k..rim.len()).step_by(2).map(turn).sum());
    if costs[0] < costs[1] {
        rim.rotate_left(1);
    }
    let outer: Vec<_> = rim
        .iter()
        .step_by(2)
        .map(|id| frame.project(mesh.vertices[id]))
        .collect();
    let mut net = Net::new();
    let mut points = Vec::new();
    for &p in &outer {
        insert(&mut net, &mut points, p)?;
    }
    let n = points.len();
    for i in 0..n {
        constrain(&mut net, i, (i + 1) % n)?;
    }
    let mut rows: Vec<Vec<usize>> = Vec::new();
    for path in &paths {
        let stations = path.stations(step)?;
        if points.len() + stations.len() > 710 {
            return Err("increase spacing".into());
        }
        let mut row = Vec::new();
        let previous = points.len();
        for (i, &p) in stations.iter().enumerate() {
            if distance(p, &outer) < step {
                return Err(format!(
                    "{} too close to perimeter; widen the patch",
                    path.profile.guide
                ));
            }
            let join = (i == 0 && path.profile.join_start)
                || (i + 1 == stations.len() && path.profile.join_end);
            let id = if join {
                let parent = mesh.form_guides[&path.profile.guide].parent.as_ref();
                let prior = parent
                    .map(|name| {
                        paths
                            .iter()
                            .position(|p| p.profile.guide == *name)
                            .and_then(|k| rows.get(k))
                            .ok_or("join parent must be an earlier route")
                    })
                    .transpose()?;
                (n..previous)
                    .filter(|id| prior.is_none_or(|row| row.contains(id)))
                    .filter(|&j| length(sub(points[j], p)) <= step)
                    .min_by(|&a, &b| {
                        length(sub(points[a], p)).total_cmp(&length(sub(points[b], p)))
                    })
                    .ok_or("branch endpoint must meet an earlier path within spacing")?
            } else {
                insert(&mut net, &mut points, p)?
            };
            if let Some(&last) = row.last() {
                constrain(&mut net, last, id)?;
            }
            row.push(id);
        }
        rows.push(row);
    }
    // Offset rows follow the local tangent. Leave clearance at forks for
    // the constrained triangulation to make a shared junction.
    for row in &rows {
        for side in [-1., 1.] {
            let mut last = None;
            for i in 0..row.len() {
                let prev = points[row[i.saturating_sub(1)]];
                let next = points[row[(i + 1).min(row.len() - 1)]];
                let t = unit(sub(next, prev));
                let p = add(points[row[i]], mul([-t[1], t[0], 0.], side * step * 0.92));
                if distance(p, &outer) < step
                    || points.iter().any(|&v| length(sub(p, v)) < step * 0.67)
                    || paths.iter().any(|path| {
                        path.samples
                            .windows(2)
                            .any(|w| length(sub(p, segment(p, w[0].0, w[1].0).0)) < step * 0.59)
                    })
                {
                    last = None;
                    continue;
                }
                let id = insert(&mut net, &mut points, p)?;
                if let Some(a) = last {
                    let u = spade::handles::FixedVertexHandle::from_index(a);
                    let v = spade::handles::FixedVertexHandle::from_index(id);
                    if net.can_add_constraint(u, v) {
                        net.add_constraint(u, v);
                    }
                }
                last = Some(id);
            }
        }
    }
    let range = |k: usize| {
        outer
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), p| {
                (lo.min(p[k]), hi.max(p[k]))
            })
    };
    let (x0, x1) = range(0);
    let (y0, y1) = range(1);
    if ((x1 - x0) / step).ceil() * ((y1 - y0) / step).ceil() > 5000. {
        return Err("increase spacing to reduce the patch size".into());
    }
    for j in 0..=((y1 - y0) / step) as usize {
        for i in 0..=((x1 - x0) / step) as usize {
            let p = [
                x0 + (i as f64 + 0.5 * (j % 2) as f64) * step,
                y0 + j as f64 * step,
                0.,
            ];
            let clearance = distance(p, &outer);
            if clearance < step * 1.55 {
                continue;
            }
            let near = paths
                .iter()
                .flat_map(|path| path.samples.windows(2))
                .map(|w| length(sub(p, segment(p, w[0].0, w[1].0).0)))
                .fold(f64::INFINITY, f64::min);
            let radius = step * (0.78 + (near / step - 1.).clamp(0., 4.) * 0.32);
            if near < step * 0.68 || points.iter().any(|&q| length(sub(q, p)) < radius) {
                continue;
            }
            insert(&mut net, &mut points, p)?;
        }
    }
    if points.len() > 950 {
        return Err("increase spacing; patch exceeds quad budget".into());
    }
    let mut xy: Vec<_> = boundary
        .iter()
        .map(|id| frame.project(mesh.vertices[id]))
        .collect();
    let mut indices = Vec::new();
    let mut mids = BTreeMap::new();
    for i in 0..n {
        indices.push(boundary.iter().position(|id| *id == rim[2 * i]).unwrap());
        mids.insert(
            edge(i, (i + 1) % n),
            boundary
                .iter()
                .position(|id| *id == rim[2 * i + 1])
                .unwrap(),
        );
    }
    for &p in &points[n..] {
        indices.push(xy.len());
        xy.push(p);
    }
    let mut polygons = Vec::new();
    for ids in cells(&net, &points, &outer) {
        let count = ids.len();
        let center_id = xy.len();
        xy.push(mul(
            ids.iter().fold([0.; 3], |p, &id| add(p, points[id])),
            1. / count as f64,
        ));
        for i in 0..count {
            let u = ids[i];
            let v = ids[(i + 1) % count];
            mids.entry(edge(u, v)).or_insert_with(|| {
                xy.push(lerp(points[u], points[v], 0.5));
                xy.len() - 1
            });
        }
        for i in 0..count {
            let u = ids[i];
            polygons.push([
                indices[u],
                mids[&edge(u, ids[(i + 1) % count])],
                center_id,
                mids[&edge(u, ids[(i + count - 1) % count])],
            ]);
        }
    }
    let host = diagnostics::triangles(mesh, faces)?;
    if host.len() * xy.len() > 16_000_000 {
        return Err("reduce patch size".into());
    }
    let mut surface = Vec::new();
    for tri in host {
        let uv = tri.points.map(|p| frame.project(p));
        let det = area(uv[0], uv[1], uv[2]);
        if det <= 0. {
            return Err("patch must face the normal without overhangs".into());
        }
        surface.push((uv, tri.points.map(|p| dot(p, normal)), det));
    }
    let mut base = Vec::new();
    let mut shaped = Vec::new();
    for &p in &xy[boundary.len()..] {
        let mut z = None;
        for &([a, b, c], h, det) in &surface {
            let u = area(p, b, c) / det;
            let v = area(a, p, c) / det;
            let w = 1. - u - v;
            if u.min(v).min(w) >= -1e-7 {
                z = Some(u * h[0] + v * h[1] + w * h[2]);
                break;
            }
        }
        let depth = z.ok_or("station outside projected surface; change the perimeter")?;
        base.push(frame.lift(p, depth));
        let mut d = [0.0_f64; 3];
        for path in &paths {
            let r = path.relief(p);
            if r[2].abs() > d[2].abs() {
                d = r;
            }
        }
        for field in &patch.fields {
            let delta = sub(p, frame.project(field.center));
            let u = (delta[0] - field.tilt * delta[1]) / field.radii[0];
            let v = delta[1] / field.radii[1];
            d[2] += field.depth * (-u * u - v * v).exp();
        }
        let t = (distance(p, &outer) / (step * 2.)).clamp(0., 1.);
        let q = add(p, mul(d, t * t * (3. - 2. * t)));
        shaped.push(frame.lift(q, depth + q[2]));
    }
    // Only interior vertices participate in fairing. Keep the host perimeter
    // exact, including unevenly spaced vertices shared with adjacent patches.
    if patch.fairing > 0 {
        let mut neighbors = vec![BTreeSet::new(); xy.len()];
        for face in &polygons {
            for i in 0..4 {
                let a = face[i];
                let b = face[(i + 1) % 4];
                neighbors[a].insert(b);
                neighbors[b].insert(a);
            }
        }
        let mut pos: Vec<_> = boundary
            .iter()
            .map(|i| mesh.vertices[i])
            .chain(shaped.iter().copied())
            .collect();
        for _ in 0..patch.fairing {
            for (i, group) in neighbors.iter().enumerate().skip(boundary.len()) {
                if group.is_empty() {
                    return Err("disconnected ridge station".into());
                }
                let sum = group.iter().fold([0.; 3], |p, &j| add(p, pos[j]));
                shaped[i - boundary.len()] = lerp(pos[i], mul(sum, 1. / group.len() as f64), 0.32);
            }
            pos[boundary.len()..].copy_from_slice(&shaped);
        }
    }
    if shaped.iter().flatten().any(|v| !v.is_finite()) {
        return Err("non-finite ridge position".into());
    }
    let mut plan = request.clone();
    plan.as_object_mut().unwrap().remove("ridge_patch");
    plan["curved_quads"] = json!(true);
    plan["interior"] = json!(base);
    plan["polygons"] = json!(polygons);
    let mut result = super::replace(mesh, &plan)?;
    let created: Vec<u64> = serde_json::from_value(result["created_vertices"].clone()).unwrap();
    for (&id, p) in created.iter().zip(shaped) {
        mesh.vertices.insert(id, p);
    }
    let ids: Vec<_> = boundary.iter().chain(&created).copied().collect();
    let mut routes = BTreeMap::new();
    for (path, row) in paths.iter().zip(rows) {
        let mut route = vec![ids[indices[row[0]]]];
        for w in row.windows(2) {
            let mid = mids.get(&edge(w[0], w[1])).ok_or("guide leaves patch")?;
            route.extend([ids[*mid], ids[indices[w[1]]]]);
        }
        routes.insert(path.profile.guide.clone(), route);
    }
    result["routes"] = json!(routes);
    validate(mesh, request, result)
}

fn validate(mesh: &Mesh, request: &Value, result: Value) -> Result<Value, String> {
    let report = diagnostics::full_report(
        mesh,
        &json!({"object":request["object"],"max_pairs":2000000}),
        0,
    )?;
    let changed: BTreeSet<u64> = serde_json::from_value(result["created_faces"].clone()).unwrap();
    let collision = report["items"].as_array().unwrap().iter().any(|item| {
        item["faces"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| changed.contains(&v.as_u64().unwrap()))
    });
    if report["complete"] != true || collision {
        return Err(format!(
            "ridge validation failed ({} findings); reduce height or curl, or inspect the host",
            report["total"]
        ));
    }
    Ok(result)
}
