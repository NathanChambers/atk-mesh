use crate::{Mesh, base64, comparison, geometry, projection::Camera, vector};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeSet;

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct FormGuide {
    points: Vec<[f64; 3]>,
    closed: bool,
    #[serde(default, skip_serializing_if = "Interpolation::is_polyline")]
    interpolation: Interpolation,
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
    fn samples(&self) -> Vec<[f64; 3]> {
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
    (minimum..=256).contains(&guide.points.len())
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
    let guide = FormGuide {
        points,
        closed,
        interpolation,
    };
    if !valid_guide(&guide) {
        return Err("guide requires 2..256 finite points (at least three for a closed guide), without repeated adjacent points or closing endpoint".into());
    }
    if mesh.form_guides.len() >= 64 && !mesh.form_guides.contains_key(name) {
        return Err("form guide budget exceeded (64)".into());
    }
    let result = json!({"name":name,"points":guide.points,"closed":guide.closed,"interpolation":guide.interpolation});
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

pub(super) fn overlay(
    mesh: &Mesh,
    request: &Value,
    camera: &Camera,
    result: &mut Value,
) -> Result<(), String> {
    let Some(value) = request.get("form_guides") else {
        return Ok(());
    };
    let names = match value {
        Value::Bool(false) => return Ok(()),
        Value::Bool(true) => None,
        _ => Some(
            serde_json::from_value(value.clone())
                .map_err(|_| "form_guides must be a boolean or a list of names")?,
        ),
    };
    let guides = select(mesh, names.as_ref())?;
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
        for index in 0..segment_count {
            let (Some([ax, ay, _]), Some([bx, by, _])) =
                (projected[index], projected[(index + 1) % projected.len()])
            else {
                continue;
            };
            comparison::line(&mut pixels, width, [ax, ay], [bx, by], [0, 130, 122]);
            comparison::line(
                &mut pixels,
                width,
                [ax, ay + 1.0],
                [bx, by + 1.0],
                [0, 130, 122],
            );
        }
        rendered.push(json!({"name":name,"closed":guide.closed,"projected":projected}));
    }
    result["png_base64"] = json!(base64::encode(&comparison::encode(width, height, &pixels)?));
    result["form_guides"] = json!(rendered);
    result.as_object_mut().unwrap().remove("svg");
    Ok(())
}
