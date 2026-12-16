use crate::{Mesh, base64, comparison, geometry, projection::Camera, vector};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeSet;

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct FormGuide {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) role: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) parent: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(super) sections: Vec<Section>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    thickness: Option<Thickness>,
    #[serde(
        default,
        deserialize_with = "load_marking",
        skip_serializing_if = "Option::is_none"
    )]
    marking: Option<Marking>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    joints: Vec<JointFrame>,
    pub(super) points: Vec<[f64; 3]>,
    pub(super) closed: bool,
    #[serde(default, skip_serializing_if = "Interpolation::is_polyline")]
    interpolation: Interpolation,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Thickness {
    direction: [f64; 3],
    widths: Vec<f64>,
}

impl Thickness {
    fn valid(&self, count: usize) -> bool {
        direction(self.direction).is_some()
            && (self.widths.len() == 1 || self.widths.len() == count)
            && self
                .widths
                .iter()
                .all(|width| width.is_finite() && *width >= 0.)
    }

    fn envelope(&self, guide: &FormGuide) -> [Vec<[f64; 3]>; 2] {
        let axis = direction(self.direction).expect("validated thickness direction");
        let samples = guide.samples();
        let spans = guide.points.len() - usize::from(!guide.closed);
        let steps = (samples.len() - usize::from(!guide.closed)) / spans;
        let mut sides = [
            Vec::with_capacity(samples.len()),
            Vec::with_capacity(samples.len()),
        ];
        for (index, point) in samples.into_iter().enumerate() {
            let span = index / steps;
            let t = (index % steps) as f64 / steps as f64;
            let start = self.widths[span % self.widths.len()];
            let end = self.widths[(span + 1) % self.widths.len()];
            let offset = geometry::mul(axis, (start + (end - start) * t) * 0.5);
            sides[0].push(geometry::sub(point, offset));
            sides[1].push(geometry::add(point, offset));
        }
        sides
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct JointFrame {
    axis: [f64; 3],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pad: Option<[f64; 3]>,
}

fn direction(v: [f64; 3]) -> Option<[f64; 3]> {
    let length = geometry::length(v);
    if !length.is_finite() || length <= 1e-12 {
        return None;
    }
    Some(geometry::mul(v, 1.0 / length))
}

impl JointFrame {
    fn valid(&self) -> bool {
        let Some(axis) = direction(self.axis) else {
            return false;
        };
        self.pad.is_none_or(|pad| {
            direction(pad).is_some_and(|pad| geometry::length(geometry::cross(axis, pad)) > 1e-6)
        })
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Bend {
    joint: usize,
    degrees: f64,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Marking {
    Joint,
    EdgeFlow,
    CrispTransition,
    BlendedTransition,
    AttachmentFootprint,
    AttachmentAxis,
}

fn load_marking<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<Marking>, D::Error> {
    let value = Value::deserialize(deserializer)?;
    if value == "correspondence" {
        return Ok(None);
    }
    serde_json::from_value(value).map_err(serde::de::Error::custom)
}

impl Marking {
    fn color(self) -> [u8; 3] {
        match self {
            Self::Joint => [155, 108, 220],
            Self::EdgeFlow => [38, 116, 225],
            Self::CrispTransition => [220, 64, 34],
            Self::BlendedTransition => [220, 146, 30],
            Self::AttachmentFootprint | Self::AttachmentAxis => [65, 154, 66],
        }
    }
}

#[derive(Clone, Copy, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Interpolation {
    #[default]
    Polyline,
    Spline,
}

impl Interpolation {
    fn is_polyline(&self) -> bool {
        matches!(self, Self::Polyline)
    }
}

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Section {
    pub at: f64,
    #[serde(default)]
    pub thickness: Option<f64>,
    #[serde(default)]
    pub release: Option<f64>,
    #[serde(default)]
    pub projection: f64,
    #[serde(default)]
    pub roll_degrees: f64,
    #[serde(default)]
    pub curvature: Option<f64>,
    #[serde(default)]
    pub clearance: f64,
    #[serde(default)]
    pub inset: Option<f64>,
}

impl FormGuide {
    pub(super) fn section(&self, at: f64, width: f64, release: f64, inset: f64) -> [f64; 7] {
        let values = |p: &Section| {
            [
                p.thickness.unwrap_or(width),
                p.release.unwrap_or(release),
                p.projection,
                p.roll_degrees,
                p.curvature.unwrap_or(1.),
                p.clearance,
                p.inset.unwrap_or(inset),
            ]
        };
        let hi = self.sections.partition_point(|s| s.at < at);
        if self.sections.is_empty() {
            return [width, release, 0., 0., 1., 0., inset];
        }
        if hi == 0 {
            return values(&self.sections[0]);
        }
        let lo = &self.sections[hi - 1];
        if hi == self.sections.len() {
            return values(lo);
        }
        let upper = &self.sections[hi];
        let t = (at - lo.at) / (upper.at - lo.at);
        let a = values(lo);
        let b = values(upper);
        std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
    }
    pub(super) fn envelope(&self) -> Result<[Vec<[f64; 3]>; 2], String> {
        let profile = self
            .thickness
            .as_ref()
            .ok_or("weighted construction needs guide thickness")?;
        Ok(profile.envelope(self))
    }

    fn bend(&mut self, bend: Bend) -> Result<(), String> {
        let frame = self.joints.get(bend.joint).ok_or("unknown joint index")?;
        let axis = direction(frame.axis).ok_or("invalid joint axis")?;
        let pivot = self.points[bend.joint];
        let (sin, cos) = bend.degrees.to_radians().sin_cos();
        let rotate = |v| {
            let along = geometry::mul(axis, geometry::dot(axis, v) * (1.0 - cos));
            let across = geometry::mul(geometry::cross(axis, v), sin);
            geometry::add(geometry::add(geometry::mul(v, cos), across), along)
        };
        for point in &mut self.points[bend.joint + 1..] {
            *point = geometry::add(pivot, rotate(geometry::sub(*point, pivot)));
        }
        for frame in &mut self.joints[bend.joint..] {
            frame.axis = rotate(frame.axis);
            frame.pad = frame.pad.map(rotate);
        }
        Ok(())
    }

    pub(crate) fn route(&self, sampling:&str)->Result<Vec<[f64;3]>,String>{
        match sampling{
            "controls"=>Ok(self.points.clone()),
            "samples"=>Ok(self.samples()),
            _=>Err("sampling must be controls or samples".into())
        }
    }

    pub(super) fn samples(&self) -> Vec<[f64; 3]> {
        if self.interpolation.is_polyline() || self.points.len() == 2 {
            return self.points.clone();
        }
        let len = self.points.len();
        let edges = if self.closed { len } else { len - 1 };
        let mut samples = Vec::with_capacity(edges * 8 + usize::from(!self.closed));
        for i in 0..edges {
            let a = self.points[if self.closed {
                (i + len - 1) % len
            } else {
                i.saturating_sub(1)
            }];
            let b = self.points[i];
            let c = self.points[(i + 1) % len];
            let d = self.points[if self.closed {
                (i + 2) % len
            } else {
                (i + 2).min(len - 1)
            }];
            for step in 0..8 {
                let t = step as f64 / 8.0;
                samples.push(std::array::from_fn(|axis| {
                    let [a, b, c, d] = [a[axis], b[axis], c[axis], d[axis]];
                    ((2.0 * b - 2.0 * c + (c - a + d - b) * 0.5) * t * t * t)
                        + ((3.0 * c - 3.0 * b - (c - a) - (d - b) * 0.5) * t * t)
                        + (c - a) * 0.5 * t
                        + b
                }));
            }
        }
        if !self.closed {
            samples.push(self.points[len - 1]);
        }
        samples
    }
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.trim() == name
        && name.len() <= 96
        && !name.chars().any(char::is_control)
}

fn valid_guide(guide: &FormGuide) -> bool {
    if guide.role.as_deref().is_some_and(|s| {
        !matches!(
            s,
            "boundary"
                | "ridge"
                | "valley"
                | "fold"
                | "attachment"
                | "free_edge"
                | "flow"
                | "landmark"
        )
    }) {
        return false;
    }
    if guide.sections.len() > 256 || guide.sections.windows(2).any(|w| w[0].at >= w[1].at) {
        return false;
    }
    for s in &guide.sections {
        if !(0.0..=1.).contains(&s.at)
            || s.thickness.is_some_and(|x| x <= 0.)
            || s.release.is_some_and(|x| !(0.0..=1.).contains(&x))
            || s.inset.is_some_and(|x| !(0.2..=0.8).contains(&x))
            || s.curvature.is_some_and(|x| !(0.25..=2.).contains(&x))
            || s.roll_degrees.abs() > 75.
            || s.clearance < 0.
        {
            return false;
        }
    }
    let minimum = if guide.closed { 3 } else { 2 };
    let valid_shape = match guide.marking {
        Some(Marking::Joint) => {
            !guide.closed
                && guide.interpolation.is_polyline()
                && guide.joints.len() + 1 == guide.points.len()
                && guide.joints.iter().all(JointFrame::valid)
        }
        _ if !guide.joints.is_empty() => false,
        Some(Marking::AttachmentFootprint) => guide.closed,
        Some(Marking::AttachmentAxis) => !guide.closed && guide.points.len() == 2,
        _ => true,
    };
    valid_shape
        && (minimum..=256).contains(&guide.points.len())
        && guide
            .thickness
            .as_ref()
            .is_none_or(|profile| profile.valid(guide.points.len()))
        && guide.points.iter().flatten().all(|point| point.is_finite())
        && guide.points.windows(2).all(|pair| pair[0] != pair[1])
        && (!guide.closed || guide.points.first() != guide.points.last())
}

pub(super) fn validate(mesh: &Mesh) -> Result<(), String> {
    if mesh.form_guides.len() > 64 {
        return Err("form guide budget exceeded (64)".into());
    }
    for (name, guide) in &mesh.form_guides {
        let mut parent = guide.parent.as_ref();
        let mut seen = BTreeSet::from([name]);
        while let Some(key) = parent {
            if !seen.insert(key) {
                return Err("guide parent cycle".into());
            }
            parent = mesh
                .form_guides
                .get(key)
                .ok_or_else(|| format!("missing parent guide {key}"))?
                .parent
                .as_ref();
        }
        if !valid_name(name) || !valid_guide(guide) {
            return Err(format!("invalid saved form guide {name:?}"));
        }
    }
    Ok(())
}

pub(super) fn edit(mesh: &mut Mesh, command: &str, request: &Value) -> Result<Value, String> {
    let name = request["name"].as_str().filter(|name| valid_name(name))
        .ok_or("guide name must contain 1..96 bytes without surrounding whitespace or control characters")?;
    if command == "form_guide_remove" {
        mesh.form_guides.remove(name).ok_or("unknown form guide")?;
        return Ok(json!({"name":name,"removed":true}));
    }

    let previous = mesh.form_guides.get(name);
    let closed = request
        .get("closed")
        .map_or(Ok(previous.is_some_and(|guide| guide.closed)), |value| {
            value.as_bool().ok_or("closed must be a boolean")
        })?;
    let interpolation = request.get("interpolation").map_or_else(
        || Ok(previous.map_or(Interpolation::Polyline, |guide| guide.interpolation)),
        |value| {
            serde_json::from_value(value.clone())
                .map_err(|_| "interpolation must be polyline or spline")
        },
    )?;
    let points = match (request.get("points"), request.get("trace")) {
        (Some(points), None) => {
            let points = points
                .as_array()
                .ok_or("points must be an array of XYZ positions")?;
            points.iter().map(vector).collect::<Result<Vec<_>, _>>()?
        }
        (None, Some(trace)) => trace_points(trace)?,
        (None, None) => previous
            .ok_or("a new guide requires points or trace")?
            .points
            .clone(),
        _ => return Err("provide either points or trace".into()),
    };
    let marking = match request.get("marking") {
        Some(value) => {
            serde_json::from_value(value.clone()).map_err(|_| "unknown guide marking")?
        }
        None => previous.and_then(|guide| guide.marking),
    };
    let joints = match request.get("joints") {
        Some(value) => serde_json::from_value(value.clone())
            .map_err(|_| "joints must contain axis vectors and optional pad vectors")?,
        None if matches!(marking, Some(Marking::Joint)) => previous
            .map(|guide| guide.joints.clone())
            .unwrap_or_default(),
        None => Vec::new(),
    };
    let thickness: Option<Thickness> = match request.get("thickness") {
        Some(value) => serde_json::from_value(value.clone())
            .map_err(|_| "thickness requires direction and widths")?,
        None => previous.and_then(|guide| guide.thickness.clone()),
    };
    if thickness
        .as_ref()
        .is_some_and(|profile| !profile.valid(points.len()))
    {
        return Err(
            "thickness needs a nonzero direction and one nonnegative full width or one per point"
                .into(),
        );
    }

    let attr = |key: &str, old: Option<&String>| -> Result<Option<String>, String> {
        match request.get(key) {
            None => Ok(old.cloned()),
            Some(Value::Null) => Ok(None),
            Some(v) => Ok(Some(
                v.as_str()
                    .ok_or("expected guide role or parent name")?
                    .to_owned(),
            )),
        }
    };
    let mut guide = FormGuide {
        role: attr("role", previous.and_then(|g| g.role.as_ref()))?,
        parent: attr("parent", previous.and_then(|g| g.parent.as_ref()))?,
        sections: match request.get("sections") {
            Some(v) => {
                serde_json::from_value(v.clone()).map_err(|e| format!("guide sections: {e}"))?
            }
            None => previous.map(|g| g.sections.clone()).unwrap_or_default(),
        },
        thickness,
        joints,
        marking,
        points,
        closed,
        interpolation,
    };
    if matches!(guide.marking, Some(Marking::Joint)) && !valid_guide(&guide) {
        return Err("joint guides need an open polyline and one valid frame per segment; axis and optional pad must be nonzero and nonparallel".into());
    }
    if !valid_guide(&guide) {
        return Err("guide requires 2..256 finite points (at least three for a closed guide), without repeated adjacent points or closing endpoint. Attachment footprints must be closed and axes must have exactly two endpoints".into());
    }
    if let Some(value) = request.get("bend") {
        let bend: Bend = serde_json::from_value(value.clone())
            .map_err(|_| "bend requires a zero-based joint index and degrees")?;
        guide.bend(bend)?;
        if !valid_guide(&guide) {
            return Err("bend produced invalid guide geometry".into());
        }
    }
    if mesh.form_guides.len() >= 64 && !mesh.form_guides.contains_key(name) {
        return Err("form guide budget exceeded (64)".into());
    }
    let mut result = serde_json::to_value(&guide).unwrap();
    result["name"] = json!(name);
    result["interpolation"] = json!(interpolation);
    mesh.form_guides.insert(name.to_owned(), guide);
    Ok(result)
}

fn trace_points(trace: &Value) -> Result<Vec<[f64; 3]>, String> {
    let camera_options = trace["camera"]
        .as_object()
        .ok_or("trace requires camera options")?;
    let camera = Camera::parse(&Value::Object(camera_options.clone()))?;
    let samples: Vec<[f64; 3]> = serde_json::from_value(trace["samples"].clone())
        .map_err(|_| "trace samples must be [pixel_x,pixel_y,depth]")?;
    let mut points = Vec::with_capacity(samples.len());
    for [x, y, depth] in samples {
        if x < 0.0 || x >= camera.width as f64 || y < 0.0 || y >= camera.height as f64 {
            return Err("trace samples must lie inside the camera canvas".into());
        }
        let (origin, direction) = camera.ray([x, y]);
        let point = geometry::add(origin, geometry::mul(direction, depth));
        camera.project(point)?;
        points.push(point);
    }
    Ok(points)
}

pub(super) fn query(mesh: &Mesh, request: &Value, revision: u64) -> Result<Value, String> {
    let names = request
        .get("names")
        .map(|value| {
            serde_json::from_value::<BTreeSet<String>>(value.clone())
                .map_err(|_| "names must contain guide names")
        })
        .transpose()?;
    let include_samples = request.get("samples").map_or(Ok(false), |value| {
        value.as_bool().ok_or("samples must be a boolean")
    })?;
    let guides = select(mesh, names.as_ref())?;
    Ok(
        json!({"revision":revision,"guides":guides.into_iter().map(|(name, guide)| {
        let mut item = json!({"name":name,"points":guide.points,"closed":guide.closed,"interpolation":guide.interpolation});
        if let Some(role)=&guide.role {item["role"]=json!(role);}
        if let Some(parent)=&guide.parent {item["parent"]=json!(parent);}
        if !guide.sections.is_empty(){item["sections"]=json!(guide.sections);}
        if let Some(marking) = guide.marking {
            item["marking"] = json!(marking);
        }
        if !guide.joints.is_empty() {
            item["joints"] = json!(guide.joints);
            item["segment_lengths"] = json!(guide.points.windows(2).map(|p| geometry::length(geometry::sub(p[1], p[0]))).collect::<Vec<_>>());
        }
        if include_samples {
            item["samples"] = json!(guide.samples());
        }
        if let Some(profile) = &guide.thickness {
            item["thickness"] = json!(profile);
            if include_samples {
                item["envelope"] = json!(profile.envelope(guide));
            }
        }
        item
    }).collect::<Vec<_>>() }),
    )
}

fn select<'a>(
    mesh: &'a Mesh,
    names: Option<&BTreeSet<String>>,
) -> Result<Vec<(&'a str, &'a FormGuide)>, String> {
    if let Some(names) = names {
        return names
            .iter()
            .map(|name| {
                let (name, guide) = mesh
                    .form_guides
                    .get_key_value(name)
                    .ok_or_else(|| format!("unknown form guide {name:?}"))?;
                Ok((name.as_str(), guide))
            })
            .collect();
    }
    Ok(mesh
        .form_guides
        .iter()
        .map(|(name, guide)| (name.as_str(), guide))
        .collect())
}

pub(super) fn capture_guides<'a>(
    mesh: &'a Mesh,
    value: &Value,
) -> Result<Vec<(&'a str, &'a FormGuide)>, String> {
    let names = match value {
        Value::Bool(false) => return Ok(Vec::new()),
        Value::Bool(true) => None,
        _ => Some(
            serde_json::from_value(value.clone())
                .map_err(|_| "form_guides must be a boolean or a list of names")?,
        ),
    };
    select(mesh, names.as_ref())
}

pub(super) fn overlay(
    mesh: &Mesh,
    request: &Value,
    camera: &Camera,
    result: &mut Value,
) -> Result<(), String> {
    let Some(value) = request.get("form_guides") else {
        return Ok(());
    };
    let guides = capture_guides(mesh, value)?;
    if guides.is_empty() {
        return Ok(());
    }
    let encoded = result["png_base64"].as_str().ok_or("missing capture")?;
    let (width, height, mut pixels) = comparison::decode(&base64::decode(encoded)?)?;
    let mut rendered = Vec::new();
    for (name, guide) in guides {
        let projected: Vec<_> = guide
            .samples()
            .into_iter()
            .map(|point| camera.project(point).ok())
            .collect();
        let segment_count = if guide.closed {
            projected.len()
        } else {
            projected.len() - 1
        };
        let color = guide.marking.map_or([0, 130, 122], Marking::color);
        if let Some(profile) = &guide.thickness {
            for side in profile.envelope(guide) {
                for index in 0..segment_count {
                    let start = camera.project(side[index]);
                    let end = camera.project(side[(index + 1) % side.len()]);
                    if let (Ok([ax, ay, _]), Ok([bx, by, _])) = (start, end) {
                        comparison::line(&mut pixels, width, [ax, ay], [bx, by], color);
                    }
                }
            }
        }
        for index in 0..segment_count {
            let (Some([ax, ay, _]), Some([bx, by, _])) =
                (projected[index], projected[(index + 1) % projected.len()])
            else {
                continue;
            };
            comparison::line(&mut pixels, width, [ax, ay], [bx, by], color);
            comparison::line(&mut pixels, width, [ax, ay + 1.0], [bx, by + 1.0], color);
        }
        if matches!(guide.marking, Some(Marking::AttachmentAxis)) {
            if let [Some([x, y, _]), Some([tip_x, tip_y, _])] = projected.as_slice() {
                let dx = tip_x - x;
                let dy = tip_y - y;
                let length = dx.hypot(dy);
                if length > 1.0 {
                    let scale = 6.0_f64.min(length * 0.4) / length;
                    for side in [-0.5, 0.5] {
                        let wing = [
                            tip_x - scale * (dx + side * dy),
                            tip_y - scale * (dy - side * dx),
                        ];
                        comparison::line(&mut pixels, width, wing, [*tip_x, *tip_y], color);
                    }
                }
            }
        }
        for (pivot, frame) in guide.points.iter().zip(&guide.joints) {
            let mut stroke = |a, b, color| {
                if let (Ok([x, y, _]), Ok([u, v, _])) = (camera.project(a), camera.project(b)) {
                    comparison::line(&mut pixels, width, [x, y], [u, v], color);
                }
            };
            stroke(
                geometry::sub(*pivot, frame.axis),
                geometry::add(*pivot, frame.axis),
                [40, 168, 195],
            );
            if let Some(pad) = frame.pad {
                stroke(*pivot, geometry::add(*pivot, pad), [230, 155, 56]);
            }
        }
        rendered.push(json!({"name":name,"closed":guide.closed,"projected":projected}));
    }
    result["png_base64"] = json!(base64::encode(&comparison::encode(width, height, &pixels)?));
    result["form_guides"] = json!(rendered);
    result.as_object_mut().unwrap().remove("svg");
    Ok(())
}
