//! Semantic matching and phase-normalized review. All authoring writes ordinary motion sources.
use super::*;
type Roles = BTreeMap<String, String>;
type V = [f64; 3];

fn roles(rig: &Rig, custom: Option<&Value>) -> Result<Roles, String> {
    let names: BTreeSet<_> = rig.bones.iter().map(|b| b.name.as_str()).collect();
    let mut map = Roles::new();
    let mut add = |role: String, alias: String| {
        if names.contains(role.as_str()) {
            map.insert(role.clone(), role);
        } else if names.contains(alias.as_str()) {
            map.insert(role, alias);
        }
    };
    for (n, a) in [
        ("Pelvis", "Hips"),
        ("Spine", "Spine"),
        ("Chest", "Chest"),
        ("Neck", "Neck"),
        ("Head", "Head"),
    ] {
        add(n.into(), a.into());
    }
    for (suffix, prefix) in [("L", "Left"), ("R", "Right")] {
        for (n, a) in [
            ("Thigh", "UpperLeg"),
            ("Shin", "Leg"),
            ("Foot", "Foot"),
            ("Toe", "ToeBase"),
            ("Clavicle", "Shoulder"),
            ("UpperArm", "Arm"),
            ("Forearm", "ForeArm"),
            ("Hand", "Hand"),
            ("Thumb", "HandThumb1"),
            ("Index", "HandIndex1"),
            ("Middle", "HandMiddle1"),
            ("Ring", "HandRing1"),
            ("Little", "HandPinky1"),
        ] {
            add(format!("{n}.{suffix}"), format!("{prefix}{a}"));
        }
    }
    map.extend(rig.roles.clone());
    if let Some(v) = custom {
        map.extend(serde_json::from_value::<Roles>(v.clone()).map_err(|e| e.to_string())?);
    }
    let mut used = BTreeSet::new();
    for n in map.values() {
        if !names.contains(n.as_str()) || !used.insert(n) {
            return Err(format!("unknown or duplicate role joint {n}"));
        }
    }
    Ok(map)
}
fn pos(rig: &Rig, n: &str) -> V {
    rig.bones.iter().find(|b| b.name == n).unwrap().position
}
fn size(rig: &Rig, map: &Roles) -> Result<f64, String> {
    let pelvis = map.get("Pelvis").ok_or("map Pelvis first")?;
    let foot = map.get("Foot.L").ok_or("map Foot.L first")?;
    let height = pos(rig, pelvis)[1] - pos(rig, foot)[1];
    if height < 1e-6 {
        return Err("expected a Y-up character with feet below pelvis".into());
    }
    Ok(height)
}
pub(crate) fn characterize(rig: &Rig) -> Result<Value, String> {
    let map = roles(rig, None)?;
    Ok(
        json!({"roles":map,"leg_height":size(rig,&map).ok(),"unmapped":rig.bones.iter().filter(|b|!map.values().any(|v|v==&b.name)).count()}),
    )
}
fn child(role: &str) -> Option<String> {
    let (prefix, side) = role.split_once('.')?;
    let next = match prefix {
        "Thigh" => "Shin",
        "Shin" => "Foot",
        "UpperArm" => "Forearm",
        "Forearm" => "Hand",
        "Hand" => "Middle",
        _ => return None,
    };
    Some(format!("{next}.{side}"))
}

fn frame(rig: &Rig, clip: &Clip, phase: f64) -> BTreeMap<String, Joint> {
    sample_joints(rig, clip, phase * clip.duration)
        .into_iter()
        .map(|(k, v)| (k.to_owned(), v))
        .collect()
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Contacts {
    speed: Option<f64>,
    stance: Option<f64>,
    floor: f64,
}

fn support_window(path: &[V], height: f64) -> Result<(f64, f64, f64), String> {
    let n = path.len();
    let low = path.iter().map(|p| p[1]).fold(f64::INFINITY, f64::min);
    // Allow the ankle to rise during toe roll while the forefoot still supports the stride.
    let grounded = |i: usize| path[i % n][1] <= low + height * 0.07;
    let starts = (0..n).filter(|&i| grounded(i) && !grounded(i + n - 1));
    let windows = starts.map(|i| {
        let count = (i..i + n).take_while(|&j| grounded(j)).count();
        (count, i)
    });
    let (count, start) = windows.max().ok_or("no distinct ankle support window")?;
    let travel = path[start][2] - path[(start + count - 1) % n][2];
    if count < n / 16 || count * 5 > n * 4 || travel < height * 0.04 {
        return Err(
            "contacts need alternating forward locomotion with visible ankle travel".into(),
        );
    }
    Ok((start as f64 / n as f64, count as f64 / n as f64, travel))
}

fn contact_gait(
    src: &Rig,
    dst: &Rig,
    clip: &Clip,
    a: &Roles,
    b: &Roles,
    options: Contacts,
) -> Result<(f64, Value), String> {
    for role in ["Thigh.L", "Thigh.R", "Shin.L", "Shin.R", "Foot.L", "Foot.R"] {
        if !b.contains_key(role) {
            return Err(format!("contacts need target role {role}"));
        }
    }
    let right = a.get("Foot.R").ok_or("contacts need source Foot.R")?;
    let height = size(src, a)?;
    let leg = size(dst, b)?;
    let mut left_path = Vec::new();
    let mut right_path = Vec::new();
    let delta = sub(
        frame(src, clip, 1.)[&a["Pelvis"]].origin,
        frame(src, clip, 0.)[&a["Pelvis"]].origin,
    );
    for i in 0..120 {
        let phase = i as f64 / 120.;
        let joints = frame(src, clip, phase);
        let travel = [0., 0., phase * delta[2]];
        left_path.push(sub(joints[&a["Foot.L"]].origin, travel));
        right_path.push(sub(joints[right].origin, travel));
    }
    let (start, left, lz) = support_window(&left_path, height)?;
    let (other, right, rz) = support_window(&right_path, height)?;
    if ((start - other).abs() - 0.5).abs() > 0.15 {
        return Err("contacts require opposite footfalls about half a cycle apart".into());
    }
    let support = (left + right) * 0.5;
    let stance = options.stance.unwrap_or(support.clamp(0.24, 0.65));
    let sweep = (lz + rz) * 0.5 * leg / height;
    let stride = options.speed.map_or_else(
        || sweep.clamp(0.35 * leg, 0.78 * leg) / stance,
        |v| v * clip.duration,
    );
    let mut gait = json!({
        "left":[b["Thigh.L"],b["Shin.L"],b["Foot.L"]],
        "right":[b["Thigh.R"],b["Shin.R"],b["Foot.R"]],
        "pelvis":b["Pelvis"],"floor":options.floor,"stance":stance,"stride":stride
    });
    if let (Some(l), Some(r)) = (b.get("Toe.L"), b.get("Toe.R")) {
        gait["toes"] = json!([l, r]);
    }
    Ok((start, gait))
}

fn correct_support(
    dst: &Rig,
    vertices: &BTreeMap<u64, V>,
    roles: &Roles,
    poses: &mut [Value],
    ankles: &[[f64; 2]],
    threshold: f64,
    floor: f64,
) -> Result<(), String> {
    // Isolate each key so a correction never feeds the next solve.
    let mut scratch = Rig {
        preferences: BTreeMap::new(),
        bones: dst.bones.clone(),
        roles: Roles::new(),
        bind: BTreeMap::new(),
        weights: BTreeMap::new(),
        source_weights: BTreeMap::new(),
        clips: BTreeMap::new(),
    };
    let height = size(dst, roles)?;
    for (side, suffix) in ["L", "R"].iter().enumerate() {
        let joint = |name: &str| {
            roles
                .get(&format!("{name}.{suffix}"))
                .cloned()
                .ok_or_else(|| format!("contacts need {name}.{suffix}"))
        };
        let chain = [joint("Thigh")?, joint("Shin")?, joint("Foot")?];
        let foot = &chain[2];
        let toe = roles.get(&format!("Toe.{suffix}"));
        let sole: Vec<_> = dst
            .weights
            .iter()
            .filter(|(_, weights)| {
                weights
                    .iter()
                    .filter(|w| w.bone == *foot || Some(&w.bone) == toe)
                    .map(|w| w.weight)
                    .sum::<f64>()
                    >= 0.5
            })
            .collect();
        let low = ankles.iter().map(|y| y[side]).fold(f64::INFINITY, f64::min);
        for (pose, y) in poses.iter_mut().zip(ankles) {
            let rise = (y[side] - low) / threshold;
            if rise >= 1. {
                continue;
            }
            let mut tracks = BTreeMap::new();
            for (name, angles) in pose["rotations"]
                .as_object()
                .ok_or("missing transfer rotations")?
            {
                let rotation = serde_json::from_value(angles.clone()).map_err(|e| e.to_string())?;
                let translation = if name == &roles["Pelvis"] {
                    serde_json::from_value(pose["translations"][name].clone())
                        .map_err(|e| e.to_string())?
                } else {
                    [0.; 3]
                };
                tracks.insert(
                    name.clone(),
                    vec![Keyframe {
                        time: 0.,
                        rotation,
                        translation,
                    }],
                );
            }
            let snapshot = Clip {
                duration: 1.,
                looping: false,
                tracks,
                interpolation: BTreeMap::new(),
                motion: None,
                fbx: None,
            };
            let joints = sample_joints(&scratch, &snapshot, 0.);
            let mut target = joints[foot.as_str()].origin;
            let bottom = sole
                .iter()
                .map(|(id, w)| skin_point(vertices[id], w, &joints)[1])
                .reduce(f64::min)
                .unwrap_or(target[1] - pos(dst, foot)[1] + floor);
            let fade = 1. - rise * rise * (3. - 2. * rise);
            let requested = (floor - bottom).clamp(-0.07 * height, 0.07 * height) * fade;
            // Limit extension vertically so an unreachable floor cannot drag the shoe sideways.
            let hip = joints[chain[0].as_str()].origin;
            let knee = joints[chain[1].as_str()].origin;
            let reach = length(sub(knee, hip)) + length(sub(target, knee));
            let [x, _, z] = sub(target, hip);
            let lowest = hip[1] - (reach * reach - x * x - z * z).max(0.).sqrt();
            let correction = requested.max(lowest - target[1]);
            if correction.abs() < 1e-7 {
                continue;
            }
            target[1] += correction;
            let pole = joints[chain[1].as_str()].origin;
            let axis = sub(target, joints[chain[0].as_str()].origin);
            let bend = sub(pole, joints[chain[0].as_str()].origin);
            let projected = sub(
                bend,
                mul(axis, dot(axis, bend) / dot(axis, axis).max(1e-12)),
            );
            if length(projected) < 1e-7 {
                continue;
            }
            let input = IkBake {
                chain: chain.clone(),
                target,
                pole,
                start: 0.,
                end: 0.,
                fps: 60,
                tip_rotation: None,
            };
            scratch.clips.insert("support".into(), snapshot);
            solve_ik(&mut scratch, "support", &input, |_| (target, None, 1.))?;
            for name in &chain {
                pose["rotations"][name] =
                    json!(scratch.clips["support"].track(name, 0.).0.euler_xyz());
            }
        }
    }
    Ok(())
}

pub(crate) fn transfer(
    src: &Rig,
    dst: &Rig,
    vertices: &BTreeMap<u64, V>,
    spec: &Value,
) -> Result<Value, String> {
    let name = spec["clip"].as_str().ok_or("transfer.clip required")?;
    let clip = src.clips.get(name).ok_or("unknown source clip")?;
    let a = roles(src, spec.get("source_roles"))?;
    let b = roles(dst, spec.get("target_roles"))?;
    let scale = size(dst, &b)? / size(src, &a)?;
    let reverse: BTreeMap<_, _> = b.iter().map(|(k, v)| (v, k)).collect();
    let single = spec.get("phase").is_some();
    let phases: Vec<f64> = if single {
        vec![spec["phase"].as_f64().ok_or("phase must be numeric")?]
    } else if let Some(v) = spec.get("phases") {
        serde_json::from_value(v.clone()).map_err(|e| e.to_string())?
    } else {
        let native = clip
            .tracks
            .values()
            .map(Vec::len)
            .max()
            .unwrap_or(1)
            .saturating_sub(1);
        let default_count = if clip.fbx.is_some() {
            native.clamp(2, 240) as u64
        } else {
            24
        };
        let count = spec
            .get("samples")
            .map_or(default_count, |v| v.as_u64().unwrap_or(0));
        if !(2..=240).contains(&count) {
            return Err("use 2..240 transfer samples".into());
        }
        (0..count + u64::from(!clip.looping))
            .map(|i| i as f64 / count as f64)
            .collect()
    };
    if phases.is_empty() || phases.len() > 241 || phases.iter().any(|p| !(0.0..=1.).contains(p)) {
        return Err("use 1..241 normalized phases".into());
    }
    let mut align = BTreeMap::new();
    for (role, target) in &b {
        let Some(source) = a.get(role) else { continue };
        let mut offset = Rotation::IDENTITY;
        if let Some(next) = child(role)
            && let (Some(x), Some(y)) = (a.get(&next), b.get(&next))
        {
            let start = sub(pos(dst, y), pos(dst, target));
            let end = sub(pos(src, x), pos(src, source));
            if length(start) > 1e-8 && length(end) > 1e-8 {
                offset = Rotation::from_to(start, end, [0., 0., 1.]);
            }
        }
        align.insert(role, offset);
    }
    let mut omit: BTreeSet<String> =
        serde_json::from_value(spec.get("omit").cloned().unwrap_or(json!([])))
            .map_err(|e| e.to_string())?;
    for role in &omit {
        if !b.contains_key(role) {
            return Err(format!("unknown omitted role {role}"));
        }
    }
    let contacts = match spec.get("contacts") {
        None | Some(Value::Bool(false)) => None,
        Some(Value::Bool(true)) => Some(Contacts::default()),
        Some(v) => Some(serde_json::from_value::<Contacts>(v.clone()).map_err(|e| e.to_string())?),
    };
    let mut shift = spec
        .get("phase_offset")
        .map_or(0., |p| p.as_f64().unwrap_or(2.));
    if shift.abs() > 1. || (!clip.looping && shift != 0.) {
        return Err("phase_offset needs a looping clip and normalized phase".into());
    }
    let travel_scale: V = serde_json::from_value(
        spec.get("travel_scale")
            .cloned()
            .unwrap_or(json!([1, 1, 1])),
    )
    .map_err(|e| e.to_string())?;
    let mut gait = None;
    let mut support_floor = None;
    if let Some(options) = contacts {
        if options.speed.is_none() && options.stance.is_none() {
            if single
                || !clip.looping
                || !a.contains_key("Foot.R")
                || !omit.is_empty()
                || phases.len() < 2
            {
                return Err(
                    "support correction requires a complete two-foot looping transfer".into(),
                );
            }
            support_floor = Some(options.floor);
        } else {
            if !clip.looping
                || single
                || spec.get("phase_offset").is_some()
                || spec.get("travel_scale").is_some()
            {
                return Err(
                    "contacts require a looping cycle and control phase_offset and travel_scale"
                        .into(),
                );
            }
            let (start, settings) = contact_gait(src, dst, clip, &a, &b, options)?;
            shift = start;
            gait = Some(settings);
            for role in [
                "Pelvis", "Thigh.L", "Thigh.R", "Shin.L", "Shin.R", "Foot.L", "Foot.R", "Toe.L",
                "Toe.R",
            ] {
                omit.insert(role.into());
            }
        }
    }
    let mut ankles = vec![];
    let mut poses = vec![];
    for (index, &phase) in phases.iter().enumerate() {
        let sample = if shift == 0. {
            phase
        } else {
            (phase + shift).rem_euclid(1.)
        };
        let joints = frame(src, clip, sample);
        if support_floor.is_some() {
            ankles.push([
                joints[&a["Foot.L"]].origin[1],
                joints[&a["Foot.R"]].origin[1],
            ]);
        }
        let mut world = BTreeMap::new();
        let mut rotations = BTreeMap::new();
        for bone in &dst.bones {
            let parent = bone
                .parent
                .as_ref()
                .map_or(Rotation::IDENTITY, |p| world[p]);
            let mut rot = parent;
            if let Some(&role) = reverse.get(&bone.name)
                && !omit.contains(role)
                && let Some(n) = a.get(role)
            {
                rot = joints[n].rotation.compose(align[role]);
                let local = parent.inverse().compose(rot);
                rotations.insert(&bone.name, local.euler_xyz());
            }
            world.insert(bone.name.clone(), rot);
        }
        let mut travel = mul(
            sub(joints[&a["Pelvis"]].origin, pos(src, &a["Pelvis"])),
            scale,
        );
        if gait.is_some() {
            travel = [0.; 3];
        } else if spec["in_place"] == true {
            let delta = sub(
                frame(src, clip, 1.)[&a["Pelvis"]].origin,
                frame(src, clip, 0.)[&a["Pelvis"]].origin,
            );
            for axis in [0, 2] {
                travel[axis] -= scale * sample * delta[axis];
            }
        }
        for i in 0..3 {
            travel[i] *= travel_scale[i];
        }
        let ease = if spec["step"] == true {
            "step"
        } else if clip.fbx.is_some() {
            "linear"
        } else {
            "smooth"
        };
        poses.push(json!({"phase":if single{0.}else{phase},"label":format!("key{index}"),"rotations":rotations,"translations":{(b["Pelvis"].clone()):travel},"ease":ease}));
    }
    if let Some(floor) = support_floor {
        correct_support(
            dst,
            vertices,
            &b,
            &mut poses,
            &ankles,
            size(src, &a)? * 0.07,
            floor,
        )?;
    }
    let mut motion = json!({"poses":poses,"exact_keys":true});
    if let Some(gait) = gait {
        motion["gait"] = gait;
        motion["fps"] = json!(160);
    }
    Ok(
        json!({"duration":if single{1.}else{clip.duration},"looping":!single && clip.looping,"motion":motion}),
    )
}

#[derive(Deserialize)]
struct Reference {
    mesh: ReferenceMesh,
}
#[derive(Deserialize)]
struct ReferenceMesh {
    rig: Rig,
}
pub(crate) fn read_reference(directory: &std::path::Path, path: &str) -> Result<Rig, String> {
    let root = directory.canonicalize().map_err(|e| e.to_string())?;
    let file = root.join(path).canonicalize().map_err(|e| e.to_string())?;
    if !file.starts_with(&root) || !file.is_file() {
        return Err("reference must be a project file inside this workspace".into());
    }
    let data = std::fs::File::open(file).map_err(|e| e.to_string())?;
    if data.metadata().map_err(|e| e.to_string())?.len() > 256 * 1024 * 1024 {
        return Err("reference exceeds 256 MiB".into());
    }
    let project: Reference =
        serde_json::from_reader(std::io::BufReader::new(data)).map_err(|e| e.to_string())?;
    let mut rig = project.mesh.rig;
    rig.weights.clear();
    rig.source_weights.clear();
    let mut doc = crate::Document::empty();
    doc.mesh.rig = Some(rig);
    validate(&doc.mesh)?;
    Ok(doc.mesh.rig.take().unwrap())
}

fn intervals(flags: &[bool]) -> Vec<[f64; 2]> {
    let mut result = vec![];
    let mut start = None;
    for (i, &on) in flags.iter().chain(std::iter::once(&false)).enumerate() {
        if on && start.is_none() {
            start = Some(i);
        }
        if !on && let Some(a) = start.take() {
            result.push([a as f64 / flags.len() as f64, i as f64 / flags.len() as f64]);
        }
    }
    result
}
fn ranges(path: &[V]) -> V {
    std::array::from_fn(|axis| {
        path.iter()
            .map(|v| v[axis])
            .fold(f64::NEG_INFINITY, f64::max)
            - path.iter().map(|v| v[axis]).fold(f64::INFINITY, f64::min)
    })
}
pub(crate) fn analyze(
    rig: &Rig,
    name: &str,
    req: &Value,
    other: Option<&Rig>,
) -> Result<Value, String> {
    let clip = rig.clips.get(name).ok_or("unknown clip")?;
    let map = roles(rig, None)?;
    let h = size(rig, &map)?;
    let n = req.get("samples").map_or(60, |v| v.as_u64().unwrap_or(0)) as usize;
    if !(4..=240).contains(&n) {
        return Err("use 4..240 samples".into());
    }
    let frames: Vec<_> = (0..=n)
        .map(|i| frame(rig, clip, i as f64 / n as f64))
        .collect();
    let mut result = json!({"clip":name,"duration":clip.duration,"height":h,"units":"pelvis-to-ankle heights","roles":map});
    let reference = if let Some(compare) = req["compare"].as_str() {
        let r = other.unwrap_or(rig);
        let c = r.clips.get(compare).ok_or("unknown comparison clip")?;
        let m = roles(r, None)?;
        let height = size(r, &m)?;
        let fs: Vec<_> = (0..=n).map(|i| frame(r, c, i as f64 / n as f64)).collect();
        Some((m, height, fs))
    } else {
        None
    };
    let mut speed = vec![0.; n];
    let mut flight = vec![true; n];
    let bones: Vec<String> = if let Some(v) = req.get("bones") {
        serde_json::from_value(v.clone()).map_err(|e| e.to_string())?
    } else {
        map.keys().cloned().collect()
    };
    for role in &bones {
        if !map.contains_key(role) {
            return Err(format!("unknown role {role}"));
        }
    }
    for (role, bone) in &map {
        let path: Vec<_> = frames.iter().map(|f| mul(f[bone].origin, 1. / h)).collect();
        if matches!(role.as_str(), "Foot.L" | "Foot.R") {
            let floor = path.iter().map(|p| p[1]).fold(f64::INFINITY, f64::min);
            let plant: Vec<_> = path[..n].iter().map(|p| p[1] <= floor + 0.035).collect();
            for (air, p) in flight.iter_mut().zip(&plant) {
                *air &= !p;
            }
            result["low_ankle"][role] = json!(intervals(&plant));
        }
        if !bones.contains(role) {
            continue;
        }
        let mut activity = vec![];
        for (i, w) in path.windows(2).enumerate() {
            let d = length(sub(w[1], w[0]));
            speed[i] += d;
            activity.push(d);
        }
        let peak = activity
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(b.1))
            .unwrap()
            .0;
        let mut row = json!({"travel":ranges(&path),"peak_phase":peak as f64/n as f64});
        if req["paths"] == true {
            row["path"] = json!(path);
        }
        if let Some((m, height, fs)) = &reference
            && let Some(other) = m.get(role)
        {
            let errors: Vec<f64> = frames
                .iter()
                .zip(fs)
                .map(|(f, g)| {
                    let a = mul(
                        sub(
                            f[bone].origin,
                            if role == "Pelvis" {
                                frames[0][bone].origin
                            } else {
                                f[&map["Pelvis"]].origin
                            },
                        ),
                        1. / h,
                    );
                    let b = mul(
                        sub(
                            g[other].origin,
                            if role == "Pelvis" {
                                fs[0][other].origin
                            } else {
                                g[&m["Pelvis"]].origin
                            },
                        ),
                        1. / height,
                    );
                    length(sub(a, b))
                })
                .collect();
            row["relative_rms"] =
                json!((errors.iter().map(|v| v * v).sum::<f64>() / errors.len() as f64).sqrt());
        }
        result["metrics"][role] = row;
    }
    result["flight_estimate"] = json!(intervals(&flight));
    result["holds"] = json!(intervals(
        &speed.iter().map(|v| *v < 1e-5).collect::<Vec<_>>()
    ));
    result["beats"] = json!(
        (0..n)
            .filter(|&i| speed[i] > speed[(i + n - 1) % n] && speed[i] >= speed[(i + 1) % n])
            .map(|i| (i + 1) as f64 / n as f64)
            .collect::<Vec<_>>()
    );
    Ok(result)
}

pub(super) fn snapshot(clip: &Clip, phase: f64, label: &str) -> Value {
    let mut p = json!({"phase":phase,"label":label,"rotations":{},"translations":{}});
    for bone in clip.tracks.keys() {
        let (rot, v) = clip.track(bone, phase * clip.duration);
        p["rotations"][bone] = json!(rot.euler_xyz());
        if length(v) > 1e-9 {
            p["translations"][bone] = json!(v);
        }
    }
    p
}
pub(super) fn block(rig: &Rig, name: &str, phases: &Value) -> Result<Value, String> {
    let clip = rig.clips.get(name).ok_or("unknown clip")?;
    let phases: Vec<f64> = serde_json::from_value(phases.clone()).map_err(|e| e.to_string())?;
    if phases.is_empty() || phases.len() > 241 {
        return Err("supply 1..241 blocking phases".into());
    }
    let poses: Vec<_> = phases
        .into_iter()
        .enumerate()
        .map(|(i, p)| snapshot(clip, p, &format!("key{i}")))
        .collect();
    Ok(json!({"poses":poses,"exact_keys":true}))
}
#[derive(Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
struct Edit {
    label: String,
    phase: Option<f64>,
    rotate: BTreeMap<String, V>,
    world: BTreeMap<String, V>,
    shift: V,
    pins: Vec<String>,
    targets: BTreeMap<String, V>,
    poles: BTreeMap<String, V>,
    balance: Option<f64>,
    patch: Value,
}
pub(super) fn sculpt(rig: &mut Rig, name: &str, v: &Value) -> Result<Value, String> {
    let edit: Edit = serde_json::from_value(v.clone()).map_err(|e| e.to_string())?;
    let clip = rig.clips.get(name).ok_or("unknown clip")?;
    let (duration, looping) = (clip.duration, clip.looping);
    let mut source = clip
        .motion
        .clone()
        .ok_or("block the clip before editing poses")?;
    if source.get("gait").is_some()
        || source.get("ik").is_some()
        || source.get("layers").is_some()
        || source.get("lag").is_some()
    {
        return Err("block procedural or layered clips before spatial edits".into());
    }
    let poses = source["poses"].as_array_mut().ok_or("missing pose list")?;
    let idx = if let Some(p) = poses.iter().position(|p| p["label"] == edit.label) {
        p
    } else if let Some(phase) = edit.phase {
        if edit.label.is_empty() || !(0.0..=1.).contains(&phase) {
            return Err("provide a label and phase in 0..1".into());
        }
        let index = poses.partition_point(|p| p["phase"].as_f64().unwrap_or(0.) < phase);
        poses.insert(index, snapshot(clip, phase, &edit.label));
        index
    } else {
        return Err("specify an existing label or a new label with phase".into());
    };
    let phase = poses[idx]["phase"].as_f64().ok_or("invalid pose phase")?;
    let time = phase * duration;
    let before = frame(rig, clip, phase);
    let map = roles(rig, None)?;
    let mut shift = edit.shift;
    let mut targets = edit.targets;
    for tip in &edit.pins {
        let joint = before.get(tip).ok_or("unknown pin")?;
        if targets.insert(tip.clone(), joint.origin).is_some() {
            return Err("cannot pin and move the same joint".into());
        }
    }
    if let Some(weight) = edit.balance {
        if !(0.0..=1.).contains(&weight) || edit.pins.is_empty() {
            return Err("balance requires pins and weight in 0..1".into());
        }
        let center = mul(
            edit.pins
                .iter()
                .fold([0.; 3], |sum, k| add(sum, before[k].origin)),
            1. / edit.pins.len() as f64,
        );
        let delta = sub(
            center,
            before[map.get("Pelvis").ok_or("map Pelvis first")?].origin,
        );
        for axis in [0, 2] {
            shift[axis] += weight * delta[axis];
        }
    }
    let p = &mut poses[idx];
    if !edit.patch.is_null() {
        if !edit.patch.is_object() {
            return Err("pose patch must be an object".into());
        }
        motion::merge(p, &edit.patch);
    }
    if shift != [0.; 3] {
        let pelvis = map.get("Pelvis").ok_or("map Pelvis first")?;
        let parent = rig
            .bones
            .iter()
            .find(|b| &b.name == pelvis)
            .unwrap()
            .parent
            .as_ref();
        let delta = parent.map_or(shift, |n| before[n].rotation.inverse().rotate(shift));
        p["translations"][pelvis] = json!(add(clip.track(pelvis, time).1, delta));
    }
    for (n, delta) in &edit.rotate {
        if !before.contains_key(n) {
            return Err(format!("unknown joint {n}"));
        }
        p["rotations"][n] = json!(
            clip.track(n, time)
                .0
                .compose(Rotation::xyz(*delta))
                .euler_xyz()
        );
    }
    for (n, angles) in &edit.world {
        let b = rig
            .bones
            .iter()
            .find(|b| b.name == *n)
            .ok_or("unknown world joint")?;
        let parent = b
            .parent
            .as_ref()
            .map_or(Rotation::IDENTITY, |q| before[q].rotation);
        p["rotations"][n] = json!(parent.inverse().compose(Rotation::xyz(*angles)).euler_xyz());
    }
    let mut reports = vec![];
    for (tip, target) in targets {
        let parent = |n: &str| {
            rig.bones
                .iter()
                .find(|b| b.name == n)
                .and_then(|b| b.parent.clone())
                .ok_or("tip needs two ancestors")
        };
        let middle = parent(&tip)?;
        let root = parent(&middle)?;
        let pole = edit
            .poles
            .get(&tip)
            .copied()
            .unwrap_or(before[&middle].origin);
        let orientation = before.get(&tip).ok_or("unknown tip")?.rotation.euler_xyz();
        let chain = [root, middle, tip];
        motion::compile(rig, name, duration, looping, source.clone())?;
        let input = IkBake {
            chain: chain.clone(),
            target,
            pole,
            start: time,
            end: time,
            fps: 60,
            tip_rotation: Some(orientation),
        };
        let result = solve_ik(rig, name, &input, |_| (target, Some(orientation), 1.))?;
        reports.push(result);
        for n in chain {
            source["poses"][idx]["rotations"][&n] =
                json!(rig.clips[name].track(&n, time).0.euler_xyz());
        }
    }
    let mut result = motion::compile(rig, name, duration, looping, source)?;
    result["targets"] = json!(reports);
    result["phase"] = json!(phase);
    Ok(result)
}
