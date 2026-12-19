use super::*;
use crate::{Document, base64, comparison, render};

fn count(value: Option<&Value>, default: usize, max: usize) -> Result<usize, String> {
    let n = match value {
        Some(v) => v.as_u64().unwrap_or(0) as usize,
        None => default,
    };
    if n < 2 || n > max {
        return Err(format!("use 2..{max} samples"));
    }
    Ok(n)
}

fn names(rig: &Rig, request: &Value, field: &str) -> Result<Vec<String>, String> {
    let names: Vec<String> =
        serde_json::from_value(request.get(field).cloned().unwrap_or(json!([])))
            .map_err(|e| e.to_string())?;
    for n in &names {
        if !rig.bones.iter().any(|b| b.name == *n) {
            return Err(format!("unknown bone {n}"));
        }
    }
    Ok(names)
}

pub(super) fn query(
    mesh: &Mesh,
    request: &Value,
    kind: &Value,
    revision: u64,
) -> Result<Value, String> {
    let name = request["clip"].as_str().ok_or("clip required")?;
    let (rig, clip, _) = find_sample(mesh, name, 0.)?;
    if kind == "source" {
        return Ok(
            json!({"clip":clip_summary(name,clip),"motion":clip.motion,"revision":revision}),
        );
    }
    if kind != "motion" {
        return Err("query_animation kind is source or motion".into());
    }
    let steps = count(request.get("samples"), 32, 240)?;
    let dt = clip.duration / steps as f64;
    let mut bones = names(rig, request, "bones")?;
    if bones.is_empty() {
        for bone in &rig.bones {
            if bone.parent.is_none()
                || ["pelvis", "head", "foot", "hand"]
                    .iter()
                    .any(|s| bone.name.to_lowercase().contains(s))
            {
                bones.push(bone.name.clone());
            }
        }
    }
    let mut paths = BTreeMap::new();
    let mut floor_min = f64::INFINITY;
    let mut floor_max = f64::NEG_INFINITY;
    let mut frames = Vec::new();
    let mut loop_error: f64 = 0.;
    let mut first = None;
    for i in 0..=steps {
        let time = clip.duration * (i as f64 / steps as f64);
        let joints = sample_joints(rig, clip, time);
        let vertices = pose_vertices(mesh, rig, &joints)?;
        let y = vertices
            .values()
            .map(|p| p[1])
            .fold(f64::INFINITY, f64::min);
        floor_min = floor_min.min(y);
        floor_max = floor_max.max(y);
        if i == 0 {
            first = Some(vertices);
        } else if i == steps {
            for (id, p) in first.as_ref().unwrap() {
                loop_error = loop_error.max(length(sub(*p, vertices[id])));
            }
        }
        frames.push(joints);
    }
    let mut peak_speed = 0.;
    for bone in &bones {
        let path: Vec<_> = frames.iter().map(|f| f[bone.as_str()].origin).collect();
        let velocities: Vec<_> = path
            .windows(2)
            .map(|w| mul(sub(w[1], w[0]), 1. / dt))
            .collect();
        let (peak, speed) = velocities
            .iter()
            .enumerate()
            .map(|(i, &v)| (i, length(v)))
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .unwrap();
        let acceleration = velocities
            .windows(2)
            .map(|w| length(sub(w[1], w[0])) / dt)
            .fold(0., f64::max);
        let min = path.iter().map(|p| p[1]).fold(f64::INFINITY, f64::min);
        let max = path.iter().map(|p| p[1]).fold(f64::NEG_INFINITY, f64::max);
        let mut info = json!({"vertical_range":max-min,"peak_speed":speed,"peak_time":peak as f64*dt,"peak_acceleration":acceleration,"endpoint_error":length(sub(path[0],path[steps])),"seam_velocity_delta":length(sub(velocities[0],velocities[steps-1]))});
        if request["paths"] == true {
            info["path"] = json!(path);
        }
        if speed > peak_speed {
            peak_speed = speed;
        }
        paths.insert(bone, info);
    }
    let contacts = motion::contacts(rig, clip, &frames)?;
    Ok(
        json!({"clip":clip_summary(name,clip),"revision":revision,"interval":dt,"bones":paths,"min_y":floor_min,"highest_min_y":floor_max,"peak_speed":peak_speed,"endpoint_vertex_error":loop_error,"contacts":contacts}),
    )
}

// Render each cell through the same camera/material path as a normal capture.
// This is a review image, never a pickable editor view.
pub(crate) fn sheet(doc: &Document, request: &Value) -> Result<Value, String> {
    let mesh = &doc.mesh;
    let name = request["clip"].as_str().ok_or("sheet requires clip")?;
    let (rig, clip, _) = find_sample(mesh, name, 0.)?;
    let settings = &request["sheet"];
    if !settings.is_object()
        || request.get("time").is_some()
        || request.get("subdivision").is_some()
    {
        return Err("use sheet:{frames,columns,trails} instead of time or subdivision".into());
    }
    let animated = settings["animated"] == true;
    let n = count(settings.get("frames"), 8, if animated { 96 } else { 24 })?;
    let other = settings["compare"]
        .as_str()
        .map(|other| find_sample(mesh, other, 0.).map(|(_, clip, _)| (other, clip)))
        .transpose()?;
    let panels = 1 + usize::from(other.is_some());
    let cols = if animated {
        1
    } else {
        count(settings.get("columns"), n.min(4), n)?
    };
    let rows = n.div_ceil(cols);
    let trails = names(rig, settings, "trails")?;
    let mut cell = request.clone();
    let fields = cell.as_object_mut().unwrap();
    fields.entry("width").or_insert(json!(224));
    fields.entry("height").or_insert(json!(288));
    fields.insert("clean".into(), json!(true));
    let options = render::Options::parse(&cell)?;
    let (w, h) = (options.width, options.height);
    let (width, height) = (w * cols * panels, h * rows);
    if width * height > (if animated { 24_000_000 } else { 8_000_000 })
        || width > 8192
        || (!animated && height > 8192)
    {
        return Err("reduce sheet size to 8 MP and 8192 per side".into());
    }
    let mut pixels = vec![228; 3 * width * height];
    let mut times = Vec::new();
    let start = settings
        .get("start")
        .map_or(0., |v| v.as_f64().unwrap_or(-1.));
    let end = settings
        .get("end")
        .map_or(clip.duration, |v| v.as_f64().unwrap_or(-1.));
    if start < 0. || end > clip.duration || end <= start {
        return Err("sheet needs 0 <= start < end <= duration".into());
    }
    let intervals = if clip.looping && start == 0. && end == clip.duration {
        n
    } else {
        n - 1
    };
    let mut clips = vec![(name, clip)];
    clips.extend(other);
    let mut bounds = render::FrameBounds::animation(&cell)?;
    for i in 0..n {
        let time = start + (end - start) * i as f64 / intervals as f64;
        times.push(time);
        if let Some(bounds) = &mut bounds {
            for &(label, target) in &clips {
                let t = time / clip.duration * target.duration;
                let (_, _, t) = find_sample(mesh, label, t)?;
                let joints = sample_joints(rig, target, t);
                let vertices = pose_vertices(mesh, rig, &joints)?;
                bounds.include_pose(mesh, &vertices, &cell)?;
            }
        }
    }
    if let Some(bounds) = bounds {
        bounds.fit(&mut cell)?;
    }
    let camera = crate::projection::Camera::parse(&cell)?.metadata();
    let mut previous: [Option<Vec<u8>>; 2] = [None, None];
    for (i, &time) in times.iter().enumerate() {
        let phase = time / clip.duration;
        for (panel, &(name, clip)) in clips.iter().enumerate() {
            let time = phase * clip.duration;
            let (posed, _) = sample_pose(mesh, name, time)?;
            let (image, view) = doc.render_mesh_view(&posed, &cell)?;
            let png = base64::decode(image["png_base64"].as_str().ok_or("expected PNG")?)?;
            let (_, _, mut rgb) = comparison::decode(&png)?;
            if settings["onion"] == true {
                if let Some(ghost) = previous[panel].replace(rgb.clone()) {
                    for (v, old) in rgb.iter_mut().zip(ghost) {
                        *v = ((3 * u16::from(*v) + u16::from(old)) / 4) as u8;
                    }
                }
            }
            if !trails.is_empty() {
                for k in 0..=32 {
                    let joints = sample_joints(
                        rig,
                        clip,
                        find_sample(mesh, name, time - clip.duration * 0.18 * k as f64 / 32.)?.2,
                    );
                    for bone in &trails {
                        let [x, y, _] = view.camera.raster_point(joints[bone.as_str()].origin)?;
                        if x >= 1. && y >= 1. && x < w as f64 - 1. && y < h as f64 - 1. {
                            let a = 3 * (y as usize * w + x as usize);
                            rgb[a..a + 6].copy_from_slice(&[255, 55, 15, 255, 160, 35]);
                        }
                    }
                }
            }
            if let Some(channel) = settings["curve"].as_str() {
                if !rig.bones.iter().any(|b| b.name == channel) || h < 80 || w < 80 {
                    return Err("curve needs a known bone and at least 80px per side".into());
                }
                let span = w - 16;
                let points: Vec<_> = (0..=64)
                    .map(|k| {
                        sample_joints(rig, clip, clip.duration * k as f64 / 64.)[channel].origin[1]
                    })
                    .collect();
                let lo = points.iter().copied().fold(f64::INFINITY, f64::min);
                let hi = points.iter().copied().fold(f64::NEG_INFINITY, f64::max);
                let cursor = (span as f64 * time / clip.duration) as usize;
                for x in 0..span {
                    let q = x as f64 * 64. / span as f64;
                    let i = q.floor() as usize;
                    let y = points[i] + (points[i + 1] - points[i]) * q.fract();
                    let level = (22. * (y - lo) / (hi - lo).max(1e-9)) as usize;
                    for row in 0..30 {
                        let offset = 3 * ((h - 5 - row) * w + 8 + x);
                        let color = if x.abs_diff(cursor) <= 1 {
                            [255, 167, 44]
                        } else if row.abs_diff(level + 3) <= 1 {
                            [78, 224, 196]
                        } else {
                            [28, 36, 50]
                        };
                        rgb[offset..offset + 3].copy_from_slice(&color);
                    }
                }
            }
            if settings["support"] == true {
                let joints = sample_joints(rig, clip, time);
                for bone in &rig.bones {
                    let lower = bone.name.to_ascii_lowercase();
                    if !["foot", "toe", "pelvis", "hips"]
                        .iter()
                        .any(|s| lower.contains(s))
                    {
                        continue;
                    }
                    let point = joints[bone.name.as_str()].origin;
                    let [x, y, _] = view.camera.raster_point([point[0], 0., point[2]])?;
                    let color = if lower.contains("pelvis") || lower.contains("hips") {
                        [255, 145, 20]
                    } else if point[1] <= bone.position[1] + 1. {
                        [10, 185, 90]
                    } else {
                        [70, 120, 220]
                    };
                    if x >= 4. && x < w as f64 - 4. && y >= 2. && y < h as f64 - 2. {
                        for row in y as usize - 1..=y as usize + 1 {
                            for col in x as usize - 3..=x as usize + 3 {
                                let offset = 3 * (row * w + col);
                                rgb[offset..offset + 3].copy_from_slice(&color);
                            }
                        }
                    }
                }
            }
            for y in 0..h {
                let a = ((i / cols * h + y) * width + (i % cols * panels + panel) * w) * 3;
                pixels[a..a + w * 3].copy_from_slice(&rgb[y * w * 3..(y + 1) * w * 3]);
            }
        }
    }
    if animated {
        let speed = settings
            .get("speed")
            .map_or(1., |s| s.as_f64().unwrap_or(0.));
        if speed <= 0. {
            return Err("speed must be positive".into());
        }
        let webp = super::preview::animation(&pixels, width, h, n, (end - start) / speed)?;
        return Ok(
            json!({"width":width,"height":h,"camera":camera,"revision":doc.revision,"animation":{"times":times,"clip":name,"panels":panels},"webp_base64":base64::encode(&webp)}),
        );
    }
    let png = render::encode_png(width, height, png::ColorType::Rgb, &pixels)?;
    Ok(
        json!({"width":width,"height":height,"camera":camera,"mode":options.name(),"revision":doc.revision,"animation":{"clip":name,"times":times,"columns":cols},"png_base64":base64::encode(&png)}),
    )
}
