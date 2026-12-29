use crate::{Mesh, command_catalog::tool, geometry::*, normals, patches, surface_ops, vector};
use serde_json::{Value, json};

type Point = [f64; 3];
type Pair = [f64; 2];

pub(super) fn add_fields(props: &mut Value) {
    props["region"] =
        json!({"description":"Region returned by surface_region or a named face region"});
    props["anchor"] = json!({"type":"object","description":"position and direction XYZ arrays. Start outside the object, aim inward."});
    props["up"] = json!({"type":"array","description":"World up for local Y"});
    props["outline"] = json!({"type":"object","description":"rounded_rectangle with size [width,height], radius or radii [BL,BR,TR,TL], or convex polygon with CCW points"});
    props["triangulate_caps"] = json!({"type":"boolean","description":"Split cap quads on tightly curved supports. Perimeter bands stay quads."});
    props["spacing"] = json!({"type":"number","exclusiveMinimum":0});
    props["profile"] =
        json!({"type":"array","description":"Ordered [inset, height] rows from underside to top"});
}
pub(super) fn tools() -> Vec<Value> {
    let mut props = json!({"object":{"type":"integer"}});
    add_fields(&mut props);
    let mut query = props.clone();
    query.as_object_mut().unwrap().remove("profile");
    query.as_object_mut().unwrap().remove("triangulate_caps");
    query.as_object_mut().unwrap().remove("region");
    query["bands"] = json!({"type":"array","description":"Face grid from extend_boundary"});
    for field in ["rows", "columns"] {
        query[field] = json!({"type":"array","description":"Zero-based half-open range"});
    }
    query["wrap"] = json!({"type":"boolean"});
    props["name"] = json!({"type":"string"});
    vec![
        tool(
            "surface_region",
            "Preview a projected outline or slice bands by rows and columns. Bind region for extract_surface or profile_perimeter. See fitted-layers.",
            json!({"type":"object","properties":query,"required":["object"]}),
        ),
        tool(
            "profile_perimeter",
            "Create a fitted layer with a custom edge cross section from surface_region or inline outline. See fitted-layers.",
            json!({"type":"object","properties":props,"required":["profile"]}),
        ),
    ]
}

fn range(r: &Value, key: &str, count: usize) -> Result<Vec<usize>, String> {
    let [a, b] = match r.get(key) {
        Some(v) => serde_json::from_value::<[usize; 2]>(v.clone())
            .map_err(|_| format!("{key} needs [start,end]"))?,
        None => [0, count],
    };
    if a >= count || b > count || a == b {
        return Err(format!("invalid {key} range"));
    }
    if a < b {
        return Ok((a..b).collect());
    }
    if key == "columns" && r["wrap"] == true {
        return Ok((a..count).chain(0..b).collect());
    }
    Err(format!("reversed {key} needs wrapped columns"))
}
pub(super) fn inspect(mesh: &Mesh, r: &Value, revision: u64) -> Result<Value, String> {
    let object = surface_ops::object(mesh, r)?;
    if let Some(value) = r.get("bands") {
        if r.get("outline").is_some() {
            return Err("choose bands or outline".into());
        }
        let grid: Vec<Vec<u64>> =
            serde_json::from_value(value.clone()).map_err(|_| "bands needs a face grid")?;
        let width = grid.first().ok_or("empty bands")?.len();
        if grid.iter().any(|row| row.len() != width) {
            return Err("ragged bands".into());
        }
        let columns = range(r, "columns", width)?;
        let mut faces = Vec::new();
        for i in range(r, "rows", grid.len())? {
            for &j in &columns {
                faces.push(grid[i][j]);
            }
        }
        let region = json!({"object":object,"faces":faces});
        let mut result = patches::inspect(mesh, &region, revision)?;
        result["region"] = region;
        return Ok(result);
    }
    let frame = Frame::new(mesh, r)?;
    let outline = Outline::new(r)?;
    let boundary = outline
        .ring(0.)?
        .into_iter()
        .map(|p| frame.project(p, 0.))
        .collect::<Result<Vec<_>, _>>()?;
    let region = json!({"object":object,"anchor":r["anchor"],"up":r["up"],"outline":r["outline"],"spacing":outline.spacing});
    Ok(
        json!({"revision":revision,"object":object,"boundary_positions":boundary,"region":region,"available":["extract_surface","profile_perimeter"]}),
    )
}

struct Frame {
    origin: Point,
    x: Point,
    y: Point,
    out: Point,
    depth: f64,
    triangles: Vec<[Point; 3]>,
}
impl Frame {
    fn new(mesh: &Mesh, r: &Value) -> Result<Self, String> {
        let object = surface_ops::object(mesh, r)?;
        let origin = vector(&r["anchor"]["position"])?;
        let out = normals::unit(mul(vector(&r["anchor"]["direction"])?, -1.));
        let up = if r["up"].is_null() {
            [0., 1., 0.]
        } else {
            vector(&r["up"])?
        };
        let x = normals::unit(cross(up, out));
        if x == [0.; 3] {
            return Err("direction must be nonzero and independent of up".into());
        }
        let y = cross(out, x);
        let mut depth: f64 = 0.;
        let mut triangles = Vec::new();
        for face in mesh.faces.values() {
            if !mesh.objects[&object].vertices.contains(&face[0]) {
                continue;
            }
            for indices in normals::triangles(mesh, face) {
                let triangle = indices.map(|i| mesh.vertices[&face[i]]);
                for p in triangle {
                    depth = depth.max(dot(sub(origin, p), out));
                }
                triangles.push(triangle);
            }
        }
        Ok(Self {
            origin,
            x,
            y,
            out,
            depth: depth + 1.,
            triangles,
        })
    }
    fn project(&self, [u, v]: Pair, height: f64) -> Result<Point, String> {
        let start = add(self.origin, add(mul(self.x, u), mul(self.y, v)));
        let end = sub(start, mul(self.out, self.depth));
        let hit = self
            .triangles
            .iter()
            .filter_map(|t| segment_triangle(start, end, *t, 1e-9))
            .min_by(|a, b| dot(sub(start, *a), self.out).total_cmp(&dot(sub(start, *b), self.out)))
            .ok_or_else(|| {
                format!("outline misses object at [{u},{v}]. Move anchor outside or shrink outline")
            })?;
        Ok(add(hit, mul(self.out, height)))
    }
}

fn number(r: &Value, key: &str, default: f64) -> Result<f64, String> {
    r.get(key).map_or(Ok(default), |v| {
        v.as_f64().ok_or_else(|| format!("{key} must be numeric"))
    })
}

enum Shape {
    Rectangle(Pair, [f64; 4]),
    Polygon(Vec<Pair>),
}
struct Outline {
    shape: Shape,
    spacing: f64,
}
impl Outline {
    fn new(r: &Value) -> Result<Self, String> {
        let spacing = number(r, "spacing", 2.)?;
        if spacing <= 0. {
            return Err("spacing must be positive".into());
        }
        let o = &r["outline"];
        let shape = match o["type"].as_str() {
            Some("rounded_rectangle" | "rectangle") => {
                let [w, h] = serde_json::from_value::<Pair>(o["size"].clone())
                    .map_err(|_| "size needs [width,height]")?;
                let radii = if let Some(v) = o.get("radii") {
                    serde_json::from_value(v.clone()).map_err(|_| "expected four corner radii")?
                } else {
                    [number(o, "radius", 0.)?; 4]
                };
                if w <= 0. || h <= 0. || radii.iter().any(|r| *r < 0. || 2. * r >= w.min(h)) {
                    return Err(
                        "radii must be nonnegative and below half the smaller dimension".into(),
                    );
                }
                Shape::Rectangle([w, h], radii)
            }
            Some("polygon") => {
                let points: Vec<Pair> = serde_json::from_value(o["points"].clone())
                    .map_err(|_| "polygon needs points")?;
                if !(3..=256).contains(&points.len()) {
                    return Err("expected 3..256 corners".into());
                }
                Shape::Polygon(points)
            }
            _ => return Err("outline type must be rounded_rectangle, rectangle or polygon".into()),
        };
        Ok(Self { shape, spacing })
    }
    fn ring(&self, inset: f64) -> Result<Vec<Pair>, String> {
        if inset < 0. {
            return Err("inset cannot be negative".into());
        }
        let mut corners = Vec::new();
        match &self.shape {
            Shape::Rectangle([w, h], radii) => {
                for (i, (sx, sy)) in [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)]
                    .into_iter()
                    .enumerate()
                {
                    let radius = radii[i];
                    if inset >= w.min(*h) * 0.5 || (radius > 0. && inset >= radius) {
                        return Err("inset collapses corner or outline".into());
                    }
                    let steps = if radius == 0. {
                        0
                    } else {
                        ((radius * std::f64::consts::FRAC_PI_2 / self.spacing).ceil() as usize)
                            .clamp(3, 64)
                    };
                    let mut arc = Vec::new();
                    for j in 0..=steps {
                        let a = (i as f64 + 2. + j as f64 / steps.max(1) as f64)
                            * std::f64::consts::FRAC_PI_2;
                        let r = radius - inset;
                        arc.push(if steps == 0 {
                            [sx * (w / 2. - inset), sy * (h / 2. - inset)]
                        } else {
                            [
                                sx * (w / 2. - radius) + r * a.cos(),
                                sy * (h / 2. - radius) + r * a.sin(),
                            ]
                        });
                    }
                    corners.push(arc);
                }
            }
            Shape::Polygon(p) => {
                let normal = |a: Pair, b: Pair| normals::unit([a[1] - b[1], b[0] - a[0], 0.]);
                for i in 0..p.len() {
                    let a = p[i];
                    let n = normal(a, p[(i + 1) % p.len()]);
                    let prev = normal(p[(i + p.len() - 1) % p.len()], a);
                    for (j, b) in p.iter().enumerate() {
                        if j != i
                            && j != (i + 1) % p.len()
                            && (b[0] - a[0]) * n[0] + (b[1] - a[1]) * n[1] <= 0.
                        {
                            return Err("polygon must be strictly convex counterclockwise".into());
                        }
                    }
                    let d = mul(add(n, prev), inset / (1. + dot(n, prev)));
                    corners.push(vec![[a[0] + d[0], a[1] + d[1]]]);
                }
            }
        }
        let mut ring = Vec::new();
        for (i, arc) in corners.iter().enumerate() {
            let a = *arc.last().unwrap();
            let b = corners[(i + 1) % corners.len()][0];
            let delta = [b[0] - a[0], b[1] - a[1]];
            // Use original edge lengths so all profile rows have matching columns.
            let length = match &self.shape {
                Shape::Rectangle(size, radii) => size[i % 2] - radii[i] - radii[(i + 1) % 4],
                Shape::Polygon(p) => {
                    let u = p[i];
                    let v = p[(i + 1) % p.len()];
                    if delta[0] * (v[0] - u[0]) + delta[1] * (v[1] - u[1]) <= 0. {
                        return Err("inset collapses polygon edge".into());
                    }
                    (v[0] - u[0]).hypot(v[1] - u[1])
                }
            };
            let count = (length / self.spacing).ceil() as usize;
            if count > 4096 || ring.len() + arc.len() + count > 8192 {
                return Err("increase spacing for a smaller perimeter".into());
            }
            ring.extend_from_slice(arc);
            for j in 1..count {
                let t = j as f64 / count as f64;
                ring.push([a[0] + t * delta[0], a[1] + t * delta[1]]);
            }
        }
        Ok(ring)
    }
}

// A radial fan on a long welt creates slivers and concentrates vertices at its centre.
// Sample the interior in the same plane as the convex footprint, then project onto the host.
fn fitted_cap(
    frame: &Frame,
    ring: &[Pair],
    spacing: f64,
    height: f64,
    start: usize,
    reverse: bool,
    points: &mut Vec<Point>,
    polygons: &mut Vec<Vec<usize>>,
) -> Result<(), String> {
    use spade::{DelaunayTriangulation, Point2, Triangulation};

    let mut net = DelaunayTriangulation::<Point2<f64>>::new();
    let mut ids = Vec::new();
    let mut low = [f64::INFINITY; 2];
    let mut high = [f64::NEG_INFINITY; 2];
    for (i, &p) in ring.iter().enumerate() {
        let vertex = net
            .insert(Point2::new(p[0], p[1]))
            .map_err(|_| "invalid cap boundary")?;
        if vertex.index() != ids.len() {
            return Err("duplicate cap corner".into());
        }
        ids.push(start + i);
        for axis in 0..2 {
            low[axis] = low[axis].min(p[axis]);
            high[axis] = high[axis].max(p[axis]);
        }
    }

    let steps: [usize; 2] = std::array::from_fn(|i| ((high[i] - low[i]) / spacing).ceil() as usize);
    if steps[0].saturating_mul(steps[1]).saturating_mul(ring.len()) > 20_000_000 {
        return Err("increase spacing for a smaller cap".into());
    }

    for x in 1..steps[0] {
        for y in 1..steps[1] {
            let p: Pair = std::array::from_fn(|i| {
                low[i] + (high[i] - low[i]) * [x, y][i] as f64 / steps[i] as f64
            });
            let near_edge = ring.iter().enumerate().any(|(j, a)| {
                let b = ring[(j + 1) % ring.len()];
                let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                dx * (p[1] - a[1]) - dy * (p[0] - a[0]) < 0.38 * spacing * dx.hypot(dy)
            });
            if near_edge {
                continue;
            }
            if points.len() >= 16384 {
                return Err("increase spacing to reduce cap density".into());
            }
            let vertex = net
                .insert(Point2::new(p[0], p[1]))
                .map_err(|_| "invalid interior cap sample")?;
            if vertex.index() != ids.len() {
                return Err("duplicate cap sample".into());
            }
            ids.push(points.len());
            points.push(frame.project(p, height)?);
        }
    }

    let first = polygons.len();
    for cell in net.inner_faces() {
        let [a, b, c] = cell.vertices().map(|v| v.position());
        let area = (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x);
        if area.abs() <= 1e-12 * spacing * spacing {
            continue;
        }
        let mut face = cell.vertices().map(|v| ids[v.index()]);
        if reverse {
            face.reverse();
        }
        polygons.push(face.to_vec());
    }
    if polygons.len() - first != 2 * ids.len() - ring.len() - 2 || polygons.len() > 16384 {
        return Err("cap coverage or density invalid; adjust spacing".into());
    }
    Ok(())
}

pub(super) fn build(mesh: &mut Mesh, r: &Value) -> Result<Value, String> {
    let spec = r.get("region").unwrap_or(r);
    if r.get("region").is_some()
        && (r.get("faces").is_some()
            || r.get("outline").is_some()
            || r.get("object").is_some_and(|id| id != &spec["object"]))
    {
        return Err("conflicting region and source fields".into());
    }
    if spec.get("faces").is_some() {
        if r.get("profile").is_some() || r["command"] == "profile_perimeter" {
            return Err("profile requires a projected outline".into());
        }
        let mut copy = r.clone();
        copy["object"] = spec["object"].clone();
        copy["faces"] = spec["faces"].clone();
        return crate::surface_build::extract(mesh, &copy);
    }
    let frame = Frame::new(mesh, spec)?;
    let outline = Outline::new(spec)?;
    let profile: Vec<Pair> = if let Some(value) = r.get("profile") {
        if r.get("offset").is_some() || r.get("thickness").is_some() {
            return Err("profile sets absolute heights, omit offset and thickness".into());
        }
        let rows: Vec<Pair> = serde_json::from_value(value.clone())
            .map_err(|_| "profile requires [inset,height] rows")?;
        if rows.len() < 2
            || rows.windows(2).any(|p| p[0] == p[1])
            || rows.last().unwrap()[1] <= rows[0][1]
        {
            return Err("use distinct rows from underside to higher top".into());
        }
        rows
    } else {
        if r["command"] == "profile_perimeter" {
            return Err("profile is required".into());
        }
        let offset = number(r, "offset", 0.)?;
        let thickness = number(r, "thickness", 0.)?;
        if thickness < 0. {
            return Err("negative thickness".into());
        }
        let mut rows = vec![[0., offset]];
        if thickness > 0. {
            rows.push([0., offset + thickness]);
        }
        rows
    };
    let mut points = Vec::new();
    let mut polygons = Vec::new();
    let n = outline.ring(0.)?.len();
    if profile.len() > 16384 / n {
        return Err("too many profile rows".into());
    }
    for (i, &[inset, height]) in profile.iter().enumerate() {
        let ring = outline.ring(inset)?;
        for p in ring {
            points.push(frame.project(p, height)?);
        }
        if i > 0 {
            bridge(&mut polygons, (i - 1) * n, i * n, n, false);
        }
    }
    // Project the cap interior too, so it follows curvature between opposite edges.
    let last = profile.len() - 1;
    let side_count = polygons.len();
    let triangles = r.get("triangulate_caps").map_or(Ok(false), |v| {
        v.as_bool().ok_or("triangulate_caps must be boolean")
    })?;
    for i in if last == 0 { vec![0] } else { vec![0, last] } {
        let [inset, height] = profile[i];
        let ring = outline.ring(inset)?;
        if triangles {
            fitted_cap(
                &frame,
                &ring,
                outline.spacing,
                height,
                i * n,
                i == 0,
                &mut points,
                &mut polygons,
            )?;
            continue;
        }
        let center: Pair =
            std::array::from_fn(|k| ring.iter().map(|p| p[k]).sum::<f64>() / n as f64);
        let radius = ring
            .iter()
            .map(|p| (p[0] - center[0]).hypot(p[1] - center[1]))
            .fold(0., f64::max);
        let layers = ((radius / outline.spacing).ceil() as usize).max(1);
        if layers > 16384 / n
            || points.len() + n * (layers - 1) + 1 > 16384
            || polygons.len() + n * layers > 16384
        {
            return Err("increase spacing to reduce cap density".into());
        }
        let mut start = i * n;
        let reverse = i != last;
        for j in 1..layers {
            let next = points.len();
            let t = j as f64 / layers as f64;
            for p in &ring {
                points.push(frame.project(
                    [p[0] + (center[0] - p[0]) * t, p[1] + (center[1] - p[1]) * t],
                    height,
                )?);
            }
            bridge(&mut polygons, start, next, n, reverse);
            start = next;
        }
        for k in 0..n {
            let mut triangle = vec![start + k, start + (k + 1) % n, points.len()];
            if reverse {
                triangle.reverse()
            }
            polygons.push(triangle);
        }
        points.push(frame.project(center, height)?);
    }
    let mut result = patches::add_surface(
        mesh,
        &json!({"name":r.get("name").cloned().unwrap_or(json!("Fitted layer")),"points":points,"polygons":polygons}),
    )?;
    let vertices = result["vertices"].as_array().unwrap();
    let rings = json!(vertices[..profile.len() * n].chunks(n).collect::<Vec<_>>());
    result["boundary"] = rings[last].clone();
    result["base"] = rings[0].clone();
    result["rings"] = rings;
    result["bands"] = json!(
        result["created_faces"].as_array().unwrap()[..side_count]
            .chunks(n)
            .collect::<Vec<_>>()
    );
    Ok(result)
}
fn bridge(faces: &mut Vec<Vec<usize>>, a: usize, b: usize, n: usize, reverse: bool) {
    for i in 0..n {
        let j = (i + 1) % n;
        let mut quad = vec![a + i, a + j, b + j, b + i];
        if reverse {
            quad.reverse()
        }
        faces.push(quad);
    }
}
