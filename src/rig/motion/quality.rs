use super::*;

fn peak(metrics: &mut Value, key: &str, value: f64, time: f64) {
    if value.abs() > metrics[key]["value"].as_f64().unwrap_or(-1.).abs() || metrics[key].is_null() {
        metrics[key] = json!({"value":value,"time":time});
    }
}

fn angle(a: Rotation, b: Rotation) -> f64 {
    let delta = a.inverse().compose(b);
    2. * delta.0[3].abs().min(1.).acos().to_degrees()
}

pub(in crate::rig) fn quality(rig: &Rig, request: &Value) -> Result<Value, String> {
    let name = request["clip"].as_str().ok_or("clip required")?;
    let clip = rig.clips.get(name).ok_or("unknown clip")?;
    let fps = request.get("fps").map_or(Ok(240), |value| {
        value.as_u64().ok_or("fps must be an integer")
    })?;
    let steps = (clip.duration * fps as f64).ceil() as usize;
    if !(1..=240).contains(&fps) || !(1..=10000).contains(&steps) {
        return Err("quality needs 1..240 fps and at most 10000 intervals".into());
    }
    let source = clip.motion.as_ref().unwrap_or(&Value::Null);
    let prop: Option<controls::Prop> =
        serde_json::from_value(request.get("prop").unwrap_or(&source["prop"]).clone())
            .map_err(|e| e.to_string())?;
    let mut result = json!({"intervals":steps,"duration":clip.duration,"grips":{},"bones":{}});
    let mut last = BTreeMap::new();
    let mut speeds = BTreeMap::<&str, V>::new();
    let dt = clip.duration / steps as f64;
    let mut first = BTreeMap::new();
    let mut feet = Vec::new();
    let mut floor = BTreeMap::new();
    let mut support = Vec::new();
    for b in &rig.bones {
        if b.name.to_lowercase().contains("foot")
            || rig
                .roles
                .iter()
                .any(|(role, id)| role.to_lowercase().contains("foot") && id == &b.name)
        {
            feet.push(b.name.as_str())
        }
    }
    for i in 0..=steps + usize::from(clip.looping) {
        let time = if i > steps { dt } else { i as f64 * dt };
        let joints = sample_joints(rig, clip, time);
        for b in &rig.bones {
            let id = b.name.as_str();
            let j = &joints[id];
            let report = &mut result["bones"][id];
            if i == 0 {
                first.insert(id, (j.origin, j.rotation));
            }
            if i == steps && clip.looping {
                peak(
                    report,
                    "seam_distance",
                    length(sub(j.origin, first[id].0)),
                    time,
                );
                peak(report, "seam_degrees", angle(j.rotation, first[id].1), time);
            }
            if let Some((pos, rotation)) = last.insert(id, (j.origin, j.rotation)) {
                let v = mul(sub(j.origin, pos), 1. / dt);
                peak(report, "speed", length(v), time);
                peak(
                    report,
                    "degrees_per_second",
                    angle(rotation, j.rotation) / dt,
                    time,
                );
                if let Some(old) = speeds.insert(id, v) {
                    peak(report, "acceleration", length(sub(v, old)) / dt, time);
                    if length(old) * length(v) > 1e-8 {
                        peak(
                            report,
                            "turn_degrees",
                            (dot(old, v) / (length(old) * length(v)))
                                .clamp(-1., 1.)
                                .acos()
                                .to_degrees(),
                            time,
                        );
                    }
                }
            }
            if b.rotation_limit.is_some() {
                peak(
                    report,
                    "clamp_degrees",
                    angle(clip.track(id, time).0, b.sample(clip, time).0),
                    time,
                );
            }
        }
        if let Some(prop) = &prop {
            let weapon = joints
                .get(prop.bone.as_str())
                .ok_or("unknown quality prop")?;
            for (label, g) in &prop.grips {
                let [_, mid, tip] = &g.chain;
                let hand = joints.get(tip.as_str()).ok_or("unknown grip hand")?;
                let fore = joints.get(mid.as_str()).ok_or("unknown grip middle")?;
                let axis = fore
                    .rotation
                    .inverse()
                    .rotate(sub(hand.origin, fore.origin));
                let axis = mul(axis, 1. / length(axis).max(1e-10));
                let local = fore.rotation.inverse().compose(hand.rotation);
                let gap = sub(
                    add(hand.origin, hand.rotation.rotate(g.palm)),
                    add(weapon.origin, weapon.rotation.rotate(g.anchor)),
                );
                let report = &mut result["grips"][label];
                peak(report, "gap", length(gap), time);
                peak(
                    report,
                    "bend",
                    dot(axis, local.rotate(axis))
                        .clamp(-1., 1.)
                        .acos()
                        .to_degrees(),
                    time,
                );
                peak(
                    report,
                    "twist",
                    controls::twist(local, axis).to_degrees(),
                    time,
                );
            }
        }
        let mut frame = Vec::new();
        for &foot in &feet {
            let pos = joints[foot].origin;
            let min = floor.entry(foot).or_insert(pos[1]);
            *min = min.min(pos[1]);
            frame.push((foot, pos, speeds.get(foot).copied().unwrap_or_default()));
        }
        let pelvis = rig.roles.get("pelvis").map_or("Pelvis", String::as_str);
        support.push((time, frame, joints.get(pelvis).map(|j| j.origin)));
    }
    let velocity: V =
        serde_json::from_value(request.get("velocity").cloned().unwrap_or(json!([0, 0, 0])))
            .map_err(|e| e.to_string())?;
    let tolerance = request["height"].as_f64().unwrap_or(0.001);
    if tolerance < 0. {
        return Err("height must be nonnegative".into());
    }
    for (time, frame, pelvis) in support {
        let mut points = Vec::new();
        for (id, pos, v) in frame {
            if pos[1] - floor[id] > tolerance {
                continue;
            }
            let v = add(v, velocity);
            if time > 0. {
                peak(
                    &mut result["bones"][id],
                    "low_slide_speed",
                    v[0].hypot(v[2]),
                    time,
                )
            }
            points.push([pos[0], 0., pos[2]]);
        }
        if let (Some(p), Some(&a), Some(&b)) = (pelvis, points.first(), points.last()) {
            let ab = sub(b, a);
            let ap = sub([p[0], 0., p[2]], a);
            let t = (dot(ap, ab) / dot(ab, ab).max(1e-12)).clamp(0., 1.);
            peak(
                &mut result,
                "pelvis_to_support",
                length(sub(ap, mul(ab, t))),
                time,
            );
        }
    }
    if let Some(bones) = request["bones"].as_array() {
        result["bones"]
            .as_object_mut()
            .unwrap()
            .retain(|key, _| bones.iter().any(|b| b == key));
    }
    Ok(result)
}
