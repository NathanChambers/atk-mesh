use super::*;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(in crate::rig) struct Preference {
    pub(super) pole: Option<V>,
    rest: V,
    stiffness: f64,
    twist_share: Option<f64>,
    bend: Option<f64>,
}

pub(in crate::rig) fn validate_preferences(rig: &Rig) -> Result<(), String> {
    for (bone, p) in &rig.preferences {
        if !rig.bones.iter().any(|b| b.name == *bone) {
            return Err(format!("unknown preference bone {bone}"));
        }
        if !(0.0..=1.).contains(&p.stiffness)
            || !(0.0..=1.).contains(&p.twist_share.unwrap_or(1.))
            || !(0.0..=180.).contains(&p.bend.unwrap_or(180.))
        {
            return Err("stiffness and twist_share must be 0..1, bend 0..180".into());
        }
    }
    Ok(())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Mix {
    clip: String,
    phase: Option<f64>,
    rate: Option<f64>,
    mask: Option<BTreeMap<String, f64>>,
    weight: Option<f64>,
    transition: Option<f64>,
    #[serde(default)]
    inertial: bool,
}

fn at(clip: &Clip, bone: &Bone, phase: f64) -> (Rotation, V) {
    let p = if clip.looping {
        phase.rem_euclid(1.)
    } else {
        phase.clamp(0., 1.)
    };
    bone.sample(clip, p * clip.duration)
}

fn depends(rig: &Rig, source: &str, target: &str, seen: &mut BTreeSet<String>) -> bool {
    if source == target {
        return true;
    }
    if !seen.insert(source.into()) {
        return false;
    }
    let Some(motion) = rig.clips.get(source).and_then(|c| c.motion.as_ref()) else {
        return false;
    };
    motion["mixes"].as_array().is_some_and(|layers| {
        layers.iter().any(|layer| {
            depends(
                rig,
                layer["clip"].as_str().unwrap_or_default(),
                target,
                seen,
            )
        })
    })
}

pub(super) fn mix(
    rig: &Rig,
    name: &str,
    out: &mut Clip,
    layers: &[Mix],
    steps: usize,
) -> Result<(), String> {
    for layer in layers {
        if depends(rig, &layer.clip, name, &mut BTreeSet::new()) {
            return Err("cyclic animation mix".into());
        }
        let src = rig.clips.get(&layer.clip).ok_or("unknown mix clip")?;
        let duration = layer.transition.unwrap_or(0.);
        let weight = layer.weight.unwrap_or(1.);
        if !(0.0..=1.).contains(&weight) || duration < 0. || duration > out.duration {
            return Err("invalid mix weight or transition seconds".into());
        }
        if let Some(mask) = &layer.mask {
            for (key, w) in mask {
                if !rig.bones.iter().any(|b| b.name == *key) || !(0.0..=1.).contains(w) {
                    return Err(format!("invalid mask for {key}"));
                }
            }
        }
        for bone in &rig.bones {
            let key = &bone.name;
            let amount = weight
                * layer
                    .mask
                    .as_ref()
                    .map_or(1., |m| m.get(key).copied().unwrap_or(0.));
            if amount == 0. || (!src.tracks.contains_key(key) && !out.tracks.contains_key(key)) {
                continue;
            }
            let sample = |p: f64| {
                at(
                    src,
                    bone,
                    layer.phase.unwrap_or(0.) + p * layer.rate.unwrap_or(1.),
                )
            };
            let mut track = Vec::new();
            for i in 0..=steps {
                let p = i as f64 / steps as f64;
                let time = p * out.duration;
                let (base, pos) = at(out, bone, p);
                let (mut goal, mut point) = sample(p);
                let t = if duration > 0. {
                    (time / duration).min(1.)
                } else {
                    1.
                };
                let mut w = ease(t);
                if layer.inertial && t < 1. {
                    let dt = 1. / steps as f64;
                    let offset = |u| {
                        let (a, b) = at(out, bone, u);
                        let (c, d) = sample(u);
                        (c.inverse().compose(a), sub(b, d))
                    };
                    let (r0, v0) = offset(0.);
                    let (r1, v1) = offset(dt);
                    let slope = t * (1. - t).powi(2) * duration / (dt * out.duration);
                    let delta = r0.inverse().compose(r1);
                    let velocity = Rotation::IDENTITY.interpolate(delta, slope);
                    goal = goal
                        .compose(r0.interpolate(Rotation::IDENTITY, w))
                        .compose(velocity);
                    point = add(point, add(mul(v0, 1. - w), mul(sub(v1, v0), slope)));
                    w = 1.;
                }
                track.push(Keyframe {
                    time,
                    rotation: base.interpolate(goal, w * amount).euler_xyz(),
                    translation: lerp(pos, point, w * amount),
                });
            }
            out.interpolation.remove(key);
            out.tracks.insert(key.clone(), track);
        }
    }
    Ok(())
}

pub(super) fn reference(
    rig: &Rig,
    name: &str,
    relative: Option<&str>,
    chain: &[String; 3],
    steps: usize,
) -> Result<Vec<(V, Rotation)>, String> {
    let Some(key) = relative else {
        return Ok(Vec::new());
    };
    let mut cursor = Some(key);
    while let Some(id) = cursor {
        if chain.iter().any(|k| k == id) {
            return Err("cyclic IK reference".into());
        }
        cursor = rig
            .bones
            .iter()
            .find(|b| b.name == id)
            .ok_or("unknown reference bone")?
            .parent
            .as_deref();
    }
    let clip = &rig.clips[name];
    Ok((0..=steps)
        .map(|i| {
            let joints = sample_joints(rig, clip, clip.duration * i as f64 / steps as f64);
            (joints[key].origin, joints[key].rotation)
        })
        .collect())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Prop {
    pub bone: String,
    #[serde(default)]
    keys: Vec<Target>,
    pub grips: BTreeMap<String, Grip>,
    relative_to: Option<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Grip {
    pub chain: [String; 3],
    pub anchor: V,
    pub palm: V,
    pole: Option<V>,
    rotation: Option<V>,
    slack: Option<f64>,
    mix: Option<f64>,
}

fn unit(v: V) -> Result<V, String> {
    let d = length(v);
    if d < 1e-8 || !d.is_finite() {
        return Err("degenerate grip axis or zero length limb".into());
    }
    Ok(mul(v, 1. / d))
}

fn planar(axis: V, v: V) -> V {
    sub(v, mul(axis, dot(axis, v)))
}

pub(super) fn twist(r: Rotation, axis: V) -> f64 {
    let [x, y, z, w] = r.0;
    2. * (dot([x, y, z], axis) * w.signum()).atan2(w.abs())
}

fn axial(axis: V, radians: f64) -> Rotation {
    let (s, c) = (radians * 0.5).sin_cos();
    let [x, y, z] = mul(axis, s);
    Rotation([x, y, z, c])
}

fn limited(b: &Bone, r: Rotation) -> Rotation {
    b.rotation_limit.map_or(r, |limit| limit.apply(r))
}

fn solve(
    bones: [&Bone; 3],
    pref: &Preference,
    parent: Rotation,
    pivot: V,
    segments: [V; 2],
    contact: V,
    frame: Rotation,
    g: &Grip,
    previous: &mut Option<V>,
    clamps: &mut usize,
) -> Result<[Rotation; 3], String> {
    let [upper, lower] = segments;
    let [a, b] = segments.map(length);
    let axis = unit(lower)?;
    unit(upper)?;
    let pole = sub(
        g.pole
            .or(pref.pole)
            .ok_or("grip needs pole or rig preference")?,
        pivot,
    );
    let desired = frame.compose(Rotation::xyz(g.rotation.unwrap_or_default()));
    let slack = g
        .slack
        .unwrap_or(if g.rotation.is_some() { 0. } else { 180. });
    if !(0.0..=180.).contains(&slack) {
        return Err("grip slack must be 0..180 degrees".into());
    }
    let mut hand = desired;
    let mut result = [Rotation::IDENTITY; 3];
    // The palm offset moves the wrist target as its orientation relaxes.
    for iteration in 0..24 {
        let goal = sub(sub(contact, hand.rotate(g.palm)), pivot);
        let dir = unit(goal)?;
        let d = length(goal).clamp((a - b).abs().max(1e-7), a + b);
        let along = (a * a - b * b + d * d) / (2. * d);
        let mut bend = planar(dir, pole);
        if let Some(last) = *previous {
            let strength = (length(bend) / (0.15 * length(pole)).max(1e-6)).min(1.);
            bend = lerp(
                planar(dir, last),
                mul(bend, 1. / length(bend).max(1e-8)),
                strength,
            );
        }
        let plane = unit(bend).map_err(|_| "move grip pole off reach axis")?;
        let elbow = add(
            mul(dir, along),
            mul(plane, (a * a - along * along).max(0.).sqrt()),
        );
        let forearm = sub(mul(dir, d), elbow);
        let root = Rotation::from_to(parent.rotate(upper), elbow, plane).compose(parent);
        let mid = Rotation::from_to(root.rotate(lower), forearm, plane).compose(root);
        let rest = mid.compose(Rotation::xyz(pref.rest));
        let aligned =
            Rotation::from_to(desired.rotate(axis), rest.rotate(axis), plane).compose(desired);
        let bend_angle = dot(desired.rotate(axis), rest.rotate(axis))
            .clamp(-1., 1.)
            .acos()
            .to_degrees();
        let relax =
            (bend_angle - pref.bend.unwrap_or(0.)).max(0.).min(slack) / bend_angle.max(1e-9);
        let relaxed = desired.interpolate(aligned, relax);
        let roll = twist(mid.inverse().compose(relaxed), axis);
        let neutral = mid.compose(axial(axis, roll * pref.twist_share.unwrap_or(1.)));
        let wrist = neutral
            .inverse()
            .compose(relaxed)
            .interpolate(Rotation::xyz(pref.rest), pref.stiffness);
        result = [
            limited(bones[0], parent.inverse().compose(root)),
            limited(bones[1], root.inverse().compose(neutral)),
            limited(bones[2], wrist),
        ];
        let next = parent
            .compose(result[0])
            .compose(result[1])
            .compose(result[2]);
        if iteration == 23 || length(sub(next.rotate(g.palm), hand.rotate(g.palm))) < 1e-9 {
            let raw = [
                parent.inverse().compose(root),
                root.inverse().compose(neutral),
                wrist,
            ];
            if result
                .iter()
                .zip(raw)
                .any(|(a, b)| a.inverse().compose(b).0[3].abs() < 1. - 1e-9)
            {
                *clamps += 1;
            }
            *previous = Some(plane);
            break;
        }
        hand = next;
    }
    Ok(result)
}

pub(super) fn bake(
    rig: &mut Rig,
    name: &str,
    prop: Prop,
    steps: usize,
    driven: &mut BTreeSet<String>,
) -> Result<Vec<Value>, String> {
    let clip = &rig.clips[name];
    let duration = clip.duration;
    let bone = |id: &str| {
        rig.bones
            .iter()
            .find(|b| b.name == id)
            .ok_or_else(|| format!("unknown bone {id}"))
    };
    let weapon = bone(&prop.bone)?;
    if prop.grips.is_empty() {
        return Err("prop needs at least one grip".into());
    }
    if !driven.insert(prop.bone.clone()) {
        return Err("duplicate prop writer".into());
    }
    if prop
        .keys
        .iter()
        .any(|key| !(0.0..=1.).contains(&key.mix.unwrap_or(1.)))
    {
        return Err("prop mix must be 0..1".into());
    }
    let mut arms = Vec::new();
    for (label, g) in &prop.grips {
        if !(0.0..=1.).contains(&g.mix.unwrap_or(1.)) {
            return Err("grip mix must be 0..1".into());
        }
        let [a, b, c] = &g.chain;
        let bones = [bone(a)?, bone(b)?, bone(c)?];
        if bones[1].parent.as_ref() != Some(a) || bones[2].parent.as_ref() != Some(b) {
            return Err("grip requires a direct three-bone chain".into());
        }
        for id in &g.chain {
            if !driven.insert(id.clone()) {
                return Err(format!("multiple IK writers for {id}"));
            }
        }
        arms.push((
            label,
            g,
            bones,
            rig.preferences.get(c).cloned().unwrap_or_default(),
        ));
    }
    for (_, _, bones, _) in &arms {
        let mut cursor = bones[0].parent.as_deref();
        while let Some(id) = cursor {
            if id == prop.bone
                || arms
                    .iter()
                    .any(|(_, g, _, _)| g.chain.iter().any(|s| s == id))
            {
                return Err("grip chains must be independent of each other and the prop".into());
            }
            cursor = bone(id)?.parent.as_deref();
        }
    }
    let mut cursor = prop.relative_to.as_deref();
    while let Some(id) = cursor {
        if driven.contains(id) {
            return Err("cyclic or driven prop reference".into());
        }
        cursor = bone(id)?.parent.as_deref();
    }
    validate_phases(prop.keys.iter().map(|k| k.phase), clip.looping)?;
    let mut positions = Vec::new();
    let mut angles = Vec::new();
    let mut weights = Vec::new();
    for k in &prop.keys {
        let point = |value| Point {
            phase: k.phase,
            value,
            rate: None,
            hold: 0.,
            ease: Interpolation::Cubic,
        };
        if k.anchor.is_some() || k.plant {
            return Err("use grip anchors and repeated prop keys".into());
        }
        positions.push(point(k.position));
        angles.push(point(k.rotation.ok_or("prop keys need rotation")?));
        weights.push(point([k.mix.unwrap_or(1.); 3]));
    }
    let mut tracks = BTreeMap::<String, Vec<Keyframe>>::new();
    let mut planes = vec![None; arms.len()];
    let mut errors = vec![0f64; arms.len()];
    let mut clamps = vec![0usize; arms.len()];
    let mut frames = Vec::new();
    for i in 0..=steps {
        let p = i as f64 / steps as f64;
        let time = p * duration;
        let joints = sample_joints(rig, clip, time);
        let (origin, rotation, weight) = if positions.is_empty() {
            let j = &joints[prop.bone.as_str()];
            (j.origin, j.rotation, 1.)
        } else {
            let (base, r) = prop
                .relative_to
                .as_deref()
                .map_or(([0.; 3], Rotation::IDENTITY), |id| {
                    (joints[id].origin, joints[id].rotation)
                });
            let sample = |points: &[Point], angular| curve(points, p, clip.looping, angular);
            (
                add(base, r.rotate(sample(&positions, false))),
                r.compose(Rotation::xyz(sample(&angles, true))),
                sample(&weights, false)[0].clamp(0., 1.),
            )
        };
        frames.push((time, origin, rotation));
        for (index, (_, g, bones, pref)) in arms.iter().enumerate() {
            let parent = bones[0]
                .parent
                .as_deref()
                .map_or(Rotation::IDENTITY, |id| joints[id].rotation);
            let start = joints[bones[0].name.as_str()].origin;
            let offsets = std::array::from_fn(|i| {
                add(
                    sub(bones[i + 1].position, bones[i].position),
                    bones[i + 1].sample(clip, time).1,
                )
            });
            let target = add(origin, rotation.rotate(g.anchor));
            let solved = solve(
                *bones,
                pref,
                parent,
                start,
                offsets,
                target,
                rotation,
                g,
                &mut planes[index],
                &mut clamps[index],
            )?;
            let mut world = parent;
            let mut position = start;
            let mix = weight * g.mix.unwrap_or(1.);
            if !(0.0..=1.).contains(&mix) {
                return Err("grip mix must be 0..1".into());
            }
            for (j, b) in bones.iter().enumerate() {
                let (old, translation) = b.sample(clip, time);
                let local = old.interpolate(solved[j], mix);
                world = world.compose(local);
                position = add(
                    position,
                    world.rotate(if j == 2 { g.palm } else { offsets[j] }),
                );
                tracks.entry(b.name.clone()).or_default().push(Keyframe {
                    time,
                    rotation: local.euler_xyz(),
                    translation,
                });
            }
            if mix == 1. {
                errors[index] = errors[index].max(length(sub(position, target)))
            }
        }
    }
    let mut result = Vec::new();
    for (i, (label, _, _, _)) in arms.iter().enumerate() {
        result.push(
            json!({"grip":label,"clamped_samples":clamps[i],"max_error":errors[i],"check_reach_or_limits":errors[i]>1e-5}),
        );
    }
    let parent = weapon.parent.clone();
    let bind = sub(
        weapon.position,
        parent
            .as_deref()
            .map_or([0.; 3], |id| bone(id).unwrap().position),
    );
    let out = rig.clips.get_mut(name).unwrap();
    for (id, keys) in tracks {
        out.interpolation.remove(&id);
        out.tracks.insert(id, keys);
    }
    let mut keys = Vec::new();
    // Convert back to local space only after both arms have been solved.
    for (time, origin, rotation) in frames {
        let joints = sample_joints(rig, &rig.clips[name], time);
        let (base, r) = parent
            .as_deref()
            .map_or(([0.; 3], Rotation::IDENTITY), |id| {
                (joints[id].origin, joints[id].rotation.inverse())
            });
        keys.push(Keyframe {
            time,
            translation: sub(r.rotate(sub(origin, base)), bind),
            rotation: r.compose(rotation).euler_xyz(),
        });
    }
    let out = rig.clips.get_mut(name).unwrap();
    out.interpolation.remove(&prop.bone);
    out.tracks.insert(prop.bone, keys);
    Ok(result)
}

pub(in crate::rig) fn preferred_tip(
    pref: &Preference,
    middle: Rotation,
    tip: Rotation,
    lower: V,
) -> (Rotation, Rotation) {
    let axis = mul(lower, 1. / length(lower));
    let local = middle.inverse().compose(tip);
    let roll = twist(local, axis) * pref.twist_share.unwrap_or(0.);
    let mid = middle.compose(axial(axis, roll));
    let rest = Rotation::xyz(pref.rest);
    let mut wrist = mid.inverse().compose(tip);
    if let Some(bend) = pref.bend {
        let start = wrist.rotate(axis);
        let end = rest.rotate(axis);
        let angle = dot(start, end).clamp(-1., 1.).acos().to_degrees();
        if angle > bend {
            let aligned = Rotation::from_to(start, end, axis).compose(wrist);
            wrist = wrist.interpolate(aligned, 1. - bend / angle);
        }
    }
    (mid, mid.compose(wrist.interpolate(rest, pref.stiffness)))
}

// Recompile only downstream mixes, after their inputs, inside the same document edit.
pub(in crate::rig) fn refresh(rig: &mut Rig, changed: Option<&str>) -> Result<(), String> {
    let mut pending = BTreeMap::new();
    for (id, clip) in &rig.clips {
        let Some(source) = clip.motion.as_ref() else {
            continue;
        };
        if let Some(key) = changed {
            if key == id || !depends(rig, id, key, &mut BTreeSet::new()) {
                continue;
            }
        }
        let inputs: Vec<String> = source["mixes"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|m| m["clip"].as_str().map(String::from))
            .collect();
        pending.insert(id.clone(), inputs);
    }
    while !pending.is_empty() {
        let Some(id) = pending
            .iter()
            .find(|(_, inputs)| inputs.iter().all(|input| !pending.contains_key(input)))
            .map(|(id, _)| id.clone())
        else {
            return Err("cyclic animation mixes".into());
        };
        pending.remove(&id);
        let clip = &rig.clips[&id];
        compile(
            rig,
            &id,
            clip.duration,
            clip.looping,
            clip.motion.clone().unwrap(),
        )?;
    }
    Ok(())
}
