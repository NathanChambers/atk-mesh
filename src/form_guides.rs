use crate::{Mesh, base64, comparison, geometry, projection::Camera, vector};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeSet;

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct FormGuide {
    #[serde(default, deserialize_with = "load_marking", skip_serializing_if = "Option::is_none")]
    marking: Option<Marking>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    joints: Vec<JointFrame>,
    points: Vec<[f64; 3]>,
    pub(super) closed: bool,
    #[serde(default, skip_serializing_if = "Interpolation::is_polyline")]
    interpolation: Interpolation,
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
        let Some(axis) = direction(self.axis) else { return false; };
        self.pad.is_none_or(|pad| direction(pad).is_some_and(|pad| geometry::length(geometry::cross(axis, pad)) > 1e-6))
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

fn load_marking<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<Option<Marking>, D::Error> {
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

impl FormGuide {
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
    let minimum = if guide.closed { 3 } else { 2 };
    let valid_shape = match guide.marking {
        Some(Marking::Joint) => !guide.closed && guide.interpolation.is_polyline() && guide.joints.len() + 1 == guide.points.len() && guide.joints.iter().all(JointFrame::valid),
        _ if !guide.joints.is_empty() => false,
        Some(Marking::AttachmentFootprint) => guide.closed,
        Some(Marking::AttachmentAxis) => !guide.closed && guide.points.len() == 2,
        _ => true,
    };
    valid_shape && (minimum..=256).contains(&guide.points.len())
        && guide.points.iter().flatten().all(|point| point.is_finite())
        && guide.points.windows(2).all(|pair| pair[0] != pair[1])
        && (!guide.closed || guide.points.first() != guide.points.last())
}

pub(super) fn validate(mesh: &Mesh) -> Result<(), String> {
    if mesh.form_guides.len() > 64 {
        return Err("form guide budget exceeded (64)".into());
    }
    for (name, guide) in &mesh.form_guides {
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
        Some(value) => serde_json::from_value(value.clone()).map_err(|_| "unknown guide marking")?,
        None => previous.and_then(|guide| guide.marking),
    };
    let joints = match request.get("joints") {
        Some(value) => serde_json::from_value(value.clone()).map_err(|_| "joints must contain axis vectors and optional pad vectors")?,
        None if matches!(marking, Some(Marking::Joint)) => previous.map(|guide| guide.joints.clone()).unwrap_or_default(),
        None => Vec::new(),
    };
    let mut guide = FormGuide {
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
        let bend: Bend = serde_json::from_value(value.clone()).map_err(|_| "bend requires a zero-based joint index and degrees")?;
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

pub(super) fn capture_guides<'a>(mesh: &'a Mesh, value: &Value) -> Result<Vec<(&'a str, &'a FormGuide)>, String> {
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
        for index in 0..segment_count {
            let (Some([ax, ay, _]), Some([bx, by, _])) =
                (projected[index], projected[(index + 1) % projected.len()])
            else {
                continue;
            };
            comparison::line(&mut pixels, width, [ax, ay], [bx, by], color);
            comparison::line(
                &mut pixels,
                width,
                [ax, ay + 1.0],
                [bx, by + 1.0],
                color,
            );
        }
        if matches!(guide.marking, Some(Marking::AttachmentAxis)) {
            if let [Some([x, y, _]), Some([tip_x, tip_y, _])] = projected.as_slice() {
                let dx = tip_x - x;
                let dy = tip_y - y;
                let length = dx.hypot(dy);
                if length > 1.0 {
                    let scale = 6.0_f64.min(length * 0.4) / length;
                    for side in [-0.5, 0.5] {
                        let wing = [tip_x - scale * (dx + side * dy), tip_y - scale * (dy - side * dx)];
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
            stroke(geometry::sub(*pivot, frame.axis), geometry::add(*pivot, frame.axis), [40, 168, 195]);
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
