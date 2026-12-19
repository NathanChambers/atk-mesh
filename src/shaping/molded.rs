use super::{axis, cap_geometry, center, objects};
use crate::{Mesh, command_catalog::tool};
use serde::Deserialize;
use serde_json::{Value, json};
use std::f64::consts::FRAC_PI_2;

pub(crate) fn schema() -> Value {
    let pair = json!({"type":"array","items":{"type":"number"},"minItems":2,"maxItems":2});
    tool(
        "mold_panel",
        "Create a rounded panel from a rear center, local size and corner radius. Bevel is [rear,front]. Features use local centers and finished size plus clearance on each side. Omit depth for through cuts. Groove is [height,width,inset].",
        json!({
 "type":"object","required":["name","size","radius","depth"],"properties":{
 "name":{"type":"string"},"center":{"type":"array"},"axis":{"enum":["X","Y","Z"]},"origin":{"type":"array"},
 "size":pair,"depth":{"type":"number"},"radius":{"type":"number"},"bevel":pair,
 "taper":{"type":"number","description":"Smooth inset of front relative to rear."},"segments":{"type":"integer"},"subdivisions":{"type":"integer"},"support":{"type":"number"},"groove":{"type":"array"},
 "features":{"type":"array","items":{"type":"object","required":["center","size","radius"],"properties":{
 "center":pair,"size":pair,"radius":{"type":"number"},"clearance":{"type":"number"},"depth":{"type":"number"},"sink":pair}}}}}),
    )
}

#[derive(Deserialize)]
struct Panel {
    size: [f64; 2],
    radius: f64,
    depth: f64,
    #[serde(default)]
    bevel: [f64; 2],
    #[serde(default)]
    segments: Option<usize>,
    #[serde(default)]
    subdivisions: usize,
    #[serde(default)]
    support: f64,
    #[serde(default)]
    taper: f64,
    #[serde(default)]
    groove: Option<[f64; 3]>,
    #[serde(default)]
    features: Vec<Feature>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Feature {
    center: [f64; 2],
    size: [f64; 2],
    radius: f64,
    depth: Option<f64>,
    #[serde(default)]
    clearance: f64,
    #[serde(default)]
    sink: [f64; 2],
}

type Outline = Vec<[f64; 2]>;
fn rounded(
    center: [f64; 2],
    size: [f64; 2],
    radius: f64,
    offset: f64,
    n: usize,
) -> Result<Outline, String> {
    let [x, y] = size.map(|v| v * 0.5 - radius);
    if x < 0. || y < 0. || radius + offset <= 0. || radius <= 0. {
        return Err("corner radius must fit the panel and exceed the inset".into());
    }
    let mut points = vec![];
    for (k, [cx, cy]) in [[x, y], [-x, y], [-x, -y], [x, -y]].into_iter().enumerate() {
        let end = if (k % 2 == 0 && x == 0.) || (k % 2 == 1 && y == 0.) {
            n
        } else {
            n + 1
        };
        for i in 0..end {
            let angle = (k as f64 + i as f64 / n as f64) * FRAC_PI_2;
            let (s, c) = angle.sin_cos();
            points.push([
                center[0] + cx + (radius + offset) * c,
                center[1] + cy + (radius + offset) * s,
            ]);
        }
    }
    Ok(points)
}

struct Builder<'a> {
    mesh: &'a mut Mesh,
    owner: u64,
    center: [f64; 3],
    axis: usize,
}
impl Builder<'_> {
    fn ring(&mut self, points: &Outline, z: f64) -> Result<Vec<u64>, String> {
        let mut ids = vec![];
        for &[x, y] in points {
            let mut point = self.center;
            point[self.axis] += z;
            point[(self.axis + 1) % 3] += x;
            point[(self.axis + 2) % 3] += y;
            let id = self.mesh.add_vertex(point)?;
            self.mesh
                .objects
                .get_mut(&self.owner)
                .unwrap()
                .vertices
                .insert(id);
            ids.push(id);
        }
        Ok(ids)
    }
    fn bridge(&mut self, a: &[u64], b: &[u64]) -> Result<(), String> {
        for i in 0..a.len() {
            let j = (i + 1) % a.len();
            self.mesh.add_face(vec![a[i], a[j], b[j], b[i]])?;
        }
        Ok(())
    }
    fn cap(
        &mut self,
        outer: Outline,
        mut ids: Vec<u64>,
        holes: Vec<(Outline, Vec<u64>)>,
        back: bool,
    ) -> Result<(), String> {
        let mut shapes = vec![];
        for (points, ring) in holes {
            shapes.push(points);
            ids.extend(ring.into_iter().rev());
        }
        let (_, tris) = cap_geometry(outer, shapes, true)?;
        for tri in tris {
            let mut face = tri.map(|i| ids[i]);
            if back {
                face.reverse();
            }
            // Keep the triangulation of a machined plane out of its highlights.
            let id = self.mesh.add_face(face.to_vec())?;
            self.mesh.flat_faces.insert(id);
        }
        Ok(())
    }
}

pub(crate) fn create(mesh: &mut Mesh, r: &Value) -> Result<Value, String> {
    let p: Panel = serde_json::from_value(r.clone()).map_err(|e| e.to_string())?;
    let [rear, front] = p.bevel;
    let d = p.depth;
    let n = p.segments.unwrap_or(4);
    if !(1..=16).contains(&n) || p.subdivisions > 3 || p.features.len() > 32 {
        return Err("segments 1..16, subdivisions 0..3, up to 32 features".into());
    }
    if rear < 0. || front < 0. || p.support < 0. || d <= rear + front + 2. * p.support {
        return Err("invalid bevel, depth or support loop spacing".into());
    }
    let n = n << p.subdivisions;
    let mut stages = vec![(0., rear)];
    if rear > 0. {
        for i in 1..=n {
            let t = FRAC_PI_2 * i as f64 / n as f64;
            stages.push((rear * (1. - t.cos()), rear * (1. - t.sin())));
        }
    }
    if p.support > 0. {
        stages.push((rear + p.support, 0.));
    }
    if let Some([z, w, inset]) = p.groove {
        let start = z - w / 2.;
        if start <= rear + p.support || start + w >= d - front - p.support || w <= 0. || inset <= 0.
        {
            return Err("groove must fit between support loops".into());
        }
        stages.extend([
            (start, 0.),
            (start + w * 0.25, inset),
            (start + w * 0.75, inset),
            (start + w, 0.),
        ]);
    }
    if p.support > 0. {
        stages.push((d - front - p.support, 0.));
    }
    stages.push((d - front, 0.));
    if front > 0. {
        for i in 1..=n {
            let t = FRAC_PI_2 * i as f64 / n as f64;
            stages.push((d - front + front * t.sin(), front * (1. - t.cos())));
        }
    }
    if p.taper < 0. {
        return Err("taper must be nonnegative".into());
    }
    if p.taper > 0. {
        for i in 1..=n {
            let z = rear + (d - front - rear) * i as f64 / (n + 1) as f64;
            if p.groove.is_some_and(|[h, w, _]| (z - h).abs() <= w * 0.5) {
                continue;
            }
            if stages.iter().all(|(height, _)| (z - height).abs() > 1e-8) {
                stages.push((z, 0.));
            }
        }
        stages.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (z, inset) in &mut stages {
            let t = ((*z - rear) / (d - front - rear)).clamp(0., 1.);
            *inset += p.taper * t * t * (3. - 2. * t);
        }
    }
    let max_inset = stages.iter().map(|p| p.1).fold(0., f64::max);
    let envelope = rounded([0.; 2], p.size, p.radius, -max_inset, n)?;
    let mut b = Builder {
        axis: axis(r)?,
        center: center(r)?,
        owner: objects::destination_object(mesh, r)?,
        mesh,
    };
    let mut previous = vec![];
    let mut bottom = vec![];
    for &(z, inset) in &stages {
        let ring = b.ring(&rounded([0.; 2], p.size, p.radius, -inset, n)?, z)?;
        if previous.is_empty() {
            bottom = ring.clone();
        } else {
            b.bridge(&previous, &ring)?;
        }
        previous = ring;
    }
    let mut top_holes = vec![];
    let mut bottom_holes = vec![];
    for feature in &p.features {
        let [width, height] = feature.sink;
        let cut = feature.depth.unwrap_or(d);
        if feature.clearance < 0.
            || width < 0.
            || height < 0.
            || (width == 0.) != (height == 0.)
            || height >= cut
            || feature.depth.is_some() && cut >= d
        {
            return Err("invalid pocket depth, clearance or countersink".into());
        }
        let shape = |extra| {
            rounded(
                feature.center,
                feature.size,
                feature.radius,
                feature.clearance + extra,
                n,
            )
        };
        let mouth = shape(width)?;
        if !super::outline_contains(&envelope, mouth[0]) || super::outlines_touch(&envelope, &mouth)
        {
            return Err("feature crosses a bevel or groove".into());
        }
        let mut start = b.ring(&mouth, d)?;
        top_holes.push((mouth, start.clone()));
        let wall = shape(0.)?;
        if width > 0. {
            let neck = b.ring(&wall, d - height)?;
            b.bridge(&start, &neck)?;
            start = neck;
        }
        let floor = b.ring(&wall, d - cut)?;
        b.bridge(&start, &floor)?;
        if feature.depth.is_some() {
            b.cap(wall, floor, vec![], false)?;
        } else {
            bottom_holes.push((wall, floor));
        }
    }
    b.cap(
        rounded([0.; 2], p.size, p.radius, -rear, n)?,
        bottom,
        bottom_holes,
        true,
    )?;
    b.cap(
        rounded([0.; 2], p.size, p.radius, -front - p.taper, n)?,
        previous.clone(),
        top_holes,
        false,
    )?;
    let obj = b.mesh.objects.get_mut(&b.owner).unwrap();
    obj.smooth_angle = Some(55.);
    obj.area_weighted = true;
    b.mesh.selection = previous.into_iter().collect();
    Ok(json!({"object":b.owner,"features":p.features.len(),"rings":stages.len(),"segments":n}))
}
