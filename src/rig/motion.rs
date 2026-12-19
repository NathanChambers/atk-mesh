//! Compile normalized authoring data into the ordinary local tracks consumed by every player.
use super::*;
mod controls;
mod quality;
pub(super) use controls::{Preference, preferred_tip, refresh, validate_preferences};
pub(super) use quality::quality;
type V = [f64; 3];

#[derive(Clone, Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
struct Pose {
    phase: f64,
    label: String,
    from: Option<String>,
    base: Option<String>,
    mirror: bool,
    only: BTreeSet<String>,
    mix: Option<f64>,
    offsets: BTreeMap<String, V>,
    ease: String,
    hold: Option<f64>,
    arms: BTreeMap<String, V>,
    rotations: BTreeMap<String, V>,
    translations: BTreeMap<String, V>,
    rotation_rates: BTreeMap<String, V>,
    translation_rates: BTreeMap<String, V>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Target {
    phase: f64,
    position: V,
    rotation: Option<V>,
    #[serde(default)]
    plant: bool,
    mix: Option<f64>,
    anchor: Option<V>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Constraint {
    relative_to: Option<String>,
    chain: [String; 3],
    pole: Option<V>,
    targets: Vec<Target>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Twist {
    driver: String,
    axis: V,
    fraction: f64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Layer {
    name: String,
    #[serde(default)]
    muted: bool,
    weight: Option<f64>,
    delay: Option<f64>,
    poses: Vec<Pose>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Corrective {
    driver: String,
    axis: V,
    range: [f64; 2],
    translation: V,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Source {
    prop: Option<controls::Prop>,
    #[serde(default)]
    mixes: Vec<controls::Mix>,
    #[serde(default)]
    exact_keys: bool,
    #[serde(default)]
    correctives: BTreeMap<String, Corrective>,
    #[serde(default)]
    layers: Vec<Layer>,
    #[serde(default)]
    twists: BTreeMap<String, Twist>,
    #[serde(default)]
    library: BTreeMap<String, Pose>,
    #[serde(default)]
    cadence: BTreeMap<String, u32>,
    #[serde(default)]
    arm_chains: BTreeMap<String, [String; 2]>,
    #[serde(default = "rate")]
    fps: u32,
    #[serde(default)]
    poses: Vec<Pose>,
    #[serde(default)]
    lag: BTreeMap<String, f64>,
    #[serde(default)]
    ik: Vec<Constraint>,
    gait: Option<Gait>,
}

fn rate() -> u32 {
    60
}

pub(super) fn merge(value: &mut Value, patch: &Value) {
    if let Some(fields) = patch.as_object() {
        if !value.is_object() {
            *value = json!({});
        }
        for (key, field) in fields {
            if field.is_null() {
                value.as_object_mut().unwrap().remove(key);
            } else {
                merge(&mut value[key], field);
            }
        }
    } else {
        *value = patch.clone();
    }
}

#[derive(Clone, Copy)]
struct Point {
    ease: Interpolation,
    hold: f64,
    phase: f64,
    value: V,
    rate: Option<V>,
}

fn validate_phases(phases: impl Iterator<Item = f64>, looping: bool) -> Result<(), String> {
    let mut previous = -1.;
    for p in phases {
        if !(0.0..=1.).contains(&p) || p <= previous || (looping && p == 1.) {
            return Err("phases must increase in [0,1]. Omit phase 1 for looping clips".into());
        }
        previous = p;
    }
    Ok(())
}

// Unwrap local Euler differences before baking. Playback still uses quaternion tracks.
fn difference(a: V, b: V, angular: bool) -> V {
    let delta = sub(b, a);
    if angular {
        delta.map(|x| (x + 180.).rem_euclid(360.) - 180.)
    } else {
        delta
    }
}

fn tangent(points: &[Point], i: usize, looping: bool, angular: bool) -> V {
    if let Some(rate) = points[i].rate {
        return rate;
    }
    let n = points.len();
    if !looping && (i == 0 || i + 1 == n) {
        return [0.; 3];
    }
    let prev = points[(i + n - 1) % n];
    let mid = points[i];
    let next = points[(i + 1) % n];
    let a = mul(
        difference(prev.value, mid.value, angular),
        1. / (mid.phase - prev.phase + if i == 0 { 1. } else { 0. }),
    );
    let b = mul(
        difference(mid.value, next.value, angular),
        1. / (next.phase - mid.phase + if i + 1 == n { 1. } else { 0. }),
    );
    std::array::from_fn(|k| {
        if a[k] * b[k] <= 0. {
            0.
        } else {
            2. * a[k] * b[k] / (a[k] + b[k])
        }
    })
}

fn curve(points: &[Point], phase: f64, looping: bool, angular: bool) -> V {
    let n = points.len();
    if n == 0 {
        return [0.; 3];
    }
    let p = if looping { phase.rem_euclid(1.) } else { phase };
    if n == 1 || (!looping && p <= points[0].phase) {
        return points[0].value;
    }
    if !looping && p >= points[n - 1].phase {
        return points[n - 1].value;
    }
    let split = points.partition_point(|k| k.phase <= p);
    let i = (split + n - 1) % n;
    let j = split % n;
    let start = points[i].phase - if split == 0 { 1. } else { 0. };
    let span = points[j].phase + if split == n { 1. } else { 0. } - start;
    let elapsed = p - start;
    if elapsed <= points[i].hold || matches!(points[i].ease, Interpolation::Step) {
        return points[i].value;
    }
    let span = span - points[i].hold;
    let u = (elapsed - points[i].hold) / span;
    let delta = difference(points[i].value, points[j].value, angular);
    if matches!(points[i].ease, Interpolation::Linear) {
        return add(points[i].value, mul(delta, u));
    }
    let linear = add(points[i].value, mul(delta, u * u * (3. - 2. * u)));
    let slope = sub(
        mul(tangent(points, i, looping, angular), 1. - u),
        mul(tangent(points, j, looping, angular), u),
    );
    add(linear, mul(slope, span * u * (1. - u)))
}

// Rotate the arm into a hanging reference frame before applying shoulder
// swing. Conjugating the bend keeps the hinge in that same frame.
fn expand_arms(rig: &Rig, source: &mut Source) -> Result<(), String> {
    let mut writers = BTreeSet::new();
    let mut sides = BTreeSet::new();
    for pose in &source.poses {
        sides.extend(pose.arms.keys().cloned());
    }
    for side in sides {
        let [upper, lower] = source
            .arm_chains
            .get(&side)
            .cloned()
            .unwrap_or_else(|| [format!("UpperArm.{side}"), format!("Forearm.{side}")]);
        let elbow = rig
            .bones
            .iter()
            .find(|b| b.name == lower)
            .ok_or_else(|| format!("missing arm bone {lower}"))?;
        if elbow.parent.as_deref() != Some(upper.as_str()) {
            return Err("arm_chains must name a shoulder and its child elbow".into());
        }
        for bone in [&upper, &lower] {
            if !writers.insert(bone.clone())
                || source.poses.iter().any(|p| p.rotations.contains_key(bone))
            {
                return Err(format!("arms and rotations may not share {bone}"));
            }
        }
        let axis = sub(elbow.position, position(rig, &upper)?);
        if axis[0].hypot(axis[1]) < 1e-8 {
            return Err("arm needs a nonzero bind direction in the XY plane".into());
        }
        let sign = match side.as_str() {
            "L" => 1.,
            "R" => -1.,
            _ => axis[0].signum(),
        };
        let hang = Rotation::xyz([0., 0., -axis[0].atan2(-axis[1]).to_degrees()]);
        for pose in &mut source.poses {
            if let Some(&[swing, bend, spread]) = pose.arms.get(&side) {
                let shoulder = Rotation::xyz([swing, 0., spread * sign]).compose(hang);
                let forearm = hang
                    .inverse()
                    .compose(Rotation::xyz([-bend, 0., 0.]))
                    .compose(hang);
                pose.rotations.insert(upper.clone(), shoulder.euler_xyz());
                pose.rotations.insert(lower.clone(), forearm.euler_xyz());
            }
        }
    }
    Ok(())
}

// Resolve reusable keys before arm conversion and channel interpolation.
fn opposite(name: &str) -> String {
    for (a, b) in [(".L", ".R"), (".R", ".L")] {
        if let Some(prefix) = name.strip_suffix(a) {
            return format!("{prefix}{b}");
        }
    }
    name.into()
}

fn layer(
    dst: &mut BTreeMap<String, V>,
    src: &BTreeMap<String, V>,
    pose: &Pose,
    rotation: bool,
    arms: bool,
) {
    for (name, &raw) in src {
        let mut name = name.clone();
        let mut value = raw;
        if pose.mirror {
            if arms {
                name = match name.as_str() {
                    "L" => "R".into(),
                    "R" => "L".into(),
                    _ => name,
                };
            } else {
                name = opposite(&name);
                value = if rotation {
                    [raw[0], -raw[1], -raw[2]]
                } else {
                    [-raw[0], raw[1], raw[2]]
                };
            }
        }
        if !pose.only.is_empty() && !pose.only.contains(&name) {
            continue;
        }
        let start = dst.get(&name).copied().unwrap_or_default();
        dst.insert(
            name,
            add(
                start,
                mul(difference(start, value, rotation), pose.mix.unwrap_or(1.)),
            ),
        );
    }
}

fn resolve(source: &mut Source) -> Result<(), String> {
    let mut library = std::mem::take(&mut source.library);
    let mut keys = 0usize;
    for p in &mut source.poses {
        if !matches!(p.ease.as_str(), "" | "smooth" | "linear" | "step")
            || !(0.0..=1.).contains(&p.mix.unwrap_or(1.))
        {
            return Err("pose ease must be smooth, linear or step and mix in 0..1".into());
        }
        if let Some(key) = &p.from {
            let src = library
                .get(key)
                .ok_or_else(|| format!("unknown pose {key}"))?;
            let mut base = Pose::default();
            if let Some(key) = &p.base {
                base = library
                    .get(key)
                    .ok_or_else(|| format!("unknown base {key}"))?
                    .clone();
            }
            layer(&mut base.rotations, &src.rotations, p, true, false);
            layer(&mut base.translations, &src.translations, p, false, false);
            layer(&mut base.arms, &src.arms, p, false, true);
            base.rotations.append(&mut p.rotations);
            base.translations.append(&mut p.translations);
            base.arms.append(&mut p.arms);
            p.rotations = base.rotations;
            p.translations = base.translations;
            p.arms = base.arms;
        } else if p.mirror || p.base.is_some() || p.mix.is_some() || !p.only.is_empty() {
            return Err("mirror, base, mix and only require from".into());
        }
        for (name, offset) in &p.offsets {
            let v = p.rotations.entry(name.clone()).or_default();
            *v = add(*v, *offset);
        }
        keys += p.rotations.len() + p.translations.len() + p.arms.len();
        if keys > 100000 {
            return Err("too many expanded pose channels".into());
        }
        if !p.label.is_empty() {
            if library.insert(p.label.clone(), p.clone()).is_some() {
                return Err(format!("duplicate pose name {}", p.label));
            }
        }
    }
    Ok(())
}

pub(super) fn compile(
    rig: &mut Rig,
    name: &str,
    duration: f64,
    looping: bool,
    value: Value,
) -> Result<Value, String> {
    let mut source: Source =
        serde_json::from_value(value.clone()).map_err(|e| format!("invalid motion: {e}"))?;
    resolve(&mut source)?;
    expand_arms(rig, &mut source)?;
    let fps = source.fps;
    let steps = (duration * fps as f64).ceil() as usize;
    if !(1..=240).contains(&fps)
        || !(1..=10000).contains(&steps)
        || duration <= 0.
        || looping && steps < 2
    {
        return Err("motion needs a positive duration, 1..240 fps and at most 10000 intervals (at least two for loops)".into());
    }
    validate_phases(source.poses.iter().map(|p| p.phase), looping)?;
    let mut channels = BTreeMap::<String, (Vec<Point>, Vec<Point>)>::new();
    for pose in &source.poses {
        for (map, rates, angular) in [
            (&pose.rotations, &pose.rotation_rates, true),
            (&pose.translations, &pose.translation_rates, false),
        ] {
            if rates.keys().any(|bone| !map.contains_key(bone)) {
                return Err("a rate needs a value for that bone at the same pose".into());
            }
            for (bone, &v) in map {
                if !rig.bones.iter().any(|b| b.name == *bone) {
                    return Err(format!("unknown pose bone {bone}"));
                }
                let (rot, pos) = channels.entry(bone.clone()).or_default();
                let keys = if angular { rot } else { pos };
                let hold = pose.hold.unwrap_or(0.);
                if !(0.0..=1.).contains(&hold) {
                    return Err("hold must be a fraction of the cycle".into());
                }
                keys.push(Point {
                    ease: match pose.ease.as_str() {
                        "linear" => Interpolation::Linear,
                        "step" => Interpolation::Step,
                        _ => Interpolation::Cubic,
                    },
                    hold,
                    phase: pose.phase,
                    value: v,
                    rate: rates.get(bone).copied(),
                });
            }
        }
    }
    if source.lag.keys().any(|k| !channels.contains_key(k)) {
        return Err("lag requires an authored bone channel".into());
    }
    for (bone, every) in &source.cadence {
        if !channels.contains_key(bone) || *every == 0 {
            return Err("cadence needs an authored bone and positive frame count".into());
        }
    }
    let mut interpolation = BTreeMap::new();
    let mut tracks = BTreeMap::new();
    for (bone, (rot, pos)) in channels {
        let delay = source.lag.get(&bone).copied().unwrap_or_default();
        let mut keys = Vec::new();
        for frame in 0..=steps {
            let every = source.cadence.get(&bone).copied().unwrap_or(1) as usize;
            if every > 1
                || rot
                    .iter()
                    .chain(&pos)
                    .any(|k| matches!(k.ease, Interpolation::Step))
            {
                interpolation.insert(bone.clone(), Interpolation::Step);
            }
            if frame != steps && frame % every != 0 {
                continue;
            }
            let phase = frame as f64 / steps as f64;
            let t = if looping && frame == steps {
                -delay
            } else {
                phase - delay
            };
            keys.push(Keyframe {
                time: duration * phase,
                rotation: curve(&rot, t, looping, true),
                translation: curve(&pos, t, looping, false),
            });
            if rot.len() <= 1 && pos.len() <= 1 {
                break;
            }
        }
        if source.exact_keys
            && delay == 0.
            && keys.len() > 1
            && source.cadence.get(&bone).copied().unwrap_or(1) == 1
        {
            for point in rot.iter().chain(&pos) {
                let phase = point.phase;
                if (phase * steps as f64 - (phase * steps as f64).round()).abs() < 1e-7 {
                    continue;
                }
                keys.push(Keyframe {
                    time: phase * duration,
                    rotation: curve(&rot, phase, looping, true),
                    translation: curve(&pos, phase, looping, false),
                });
            }
            keys.sort_by(|a, b| a.time.total_cmp(&b.time));
            keys.dedup_by(|a, b| a.time == b.time);
        }
        tracks.insert(bone, keys);
    }
    let mut layer_names = BTreeSet::new();
    for layer in source.layers {
        if !layer_names.insert(layer.name.clone()) || layer.name.is_empty() {
            return Err("layer names must be unique".into());
        }
        let weight = layer.weight.unwrap_or(1.);
        if !(0.0..=1.).contains(&weight) || layer.poses.is_empty() {
            return Err("layer requires poses and weight 0..1".into());
        }
        validate_phases(layer.poses.iter().map(|p| p.phase), looping)?;
        let mut changes = BTreeMap::<String, (Vec<Point>, Vec<Point>)>::new();
        for p in &layer.poses {
            if p.from.is_some()
                || !p.arms.is_empty()
                || !p.offsets.is_empty()
                || p.mirror
                || p.mix.is_some()
                || p.base.is_some()
                || !p.only.is_empty()
            {
                return Err("layers use explicit additive rotations and translations".into());
            }
            for (angular, map, rates) in [
                (true, &p.rotations, &p.rotation_rates),
                (false, &p.translations, &p.translation_rates),
            ] {
                for (key, &v) in map {
                    if !rig.bones.iter().any(|b| b.name == *key) {
                        return Err(format!("unknown layer bone {key}"));
                    }
                    let (r, t) = changes.entry(key.clone()).or_default();
                    let ease = match p.ease.as_str() {
                        "" | "smooth" => Interpolation::Cubic,
                        "linear" => Interpolation::Linear,
                        "step" => Interpolation::Step,
                        _ => return Err("unknown layer easing".into()),
                    };
                    let points = if angular { r } else { t };
                    points.push(Point {
                        phase: p.phase,
                        value: v,
                        rate: rates.get(key).copied(),
                        ease,
                        hold: p.hold.unwrap_or_default(),
                    });
                }
            }
        }
        if layer.muted || weight == 0. {
            continue;
        }
        for (key, (rot, pos)) in changes {
            let mode = interpolation.get(&key).copied().unwrap_or_default();
            let mut output = Vec::new();
            for frame in 0..=steps {
                let t = frame as f64 / steps as f64;
                let time = duration * t;
                let phase = t - layer.delay.unwrap_or_default();
                let (r, v) = tracks
                    .get(&key)
                    .map_or((Rotation::IDENTITY, [0.; 3]), |keys| {
                        sample_track(keys, mode, time)
                    });
                let delta = Rotation::xyz(mul(curve(&rot, phase, looping, true), weight));
                output.push(Keyframe {
                    time,
                    rotation: r.compose(delta).euler_xyz(),
                    translation: add(v, mul(curve(&pos, phase, looping, false), weight)),
                });
            }
            if rot
                .iter()
                .chain(&pos)
                .any(|k| matches!(k.ease, Interpolation::Step))
            {
                interpolation.insert(key.clone(), Interpolation::Step);
            }
            tracks.insert(key, output);
        }
    }
    let mut constraints = source.ik;
    let targets:BTreeSet<_>=constraints.iter().flat_map(|c|c.chain.iter().cloned()).collect();
    for c in &constraints{
        let mut cursor=c.relative_to.as_deref();
        while let Some(id)=cursor{
            if targets.contains(id) || source.prop.as_ref().is_some_and(|prop|prop.bone==id || prop.grips.values().any(|g|g.chain.iter().any(|b|b==id))){
                return Err("relative_to requires an independently posed reference".into());
            }
            cursor=rig.bones.iter().find(|b|b.name==id).ok_or("unknown IK reference")?.parent.as_deref();
        }
    }
    let gait = source.gait;
    let mut clip = Clip {
        fbx: None,
        duration,
        looping,
        tracks,
        motion: Some(value),
        interpolation,
    };
    controls::mix(rig,name,&mut clip,&source.mixes,steps)?;
    if let Some(g) = &gait {
        g.prepare(rig, &mut clip, steps)?;
    }
    rig.clips.insert(name.into(), clip);
    let mut results = Vec::new();
    let mut driven = BTreeSet::new();
    if let Some(g) = &gait {
        g.bake(rig, name, fps, &mut driven, &mut results)?;
    }
    for c in constraints.drain(..) {
        if c.targets.is_empty() {
            return Err("IK needs target keys".into());
        }
        validate_phases(c.targets.iter().map(|k| k.phase), looping)?;
        let mut positions = Vec::new();
        let mut blends = Vec::new();
        let mut rotations = Vec::new();
        for (i, k) in c.targets.iter().enumerate() {
            let next = c
                .targets
                .get(i + 1)
                .or_else(|| if looping { c.targets.first() } else { None });
            if k.plant
                && next.is_none_or(|v| {
                    v.position != k.position
                        || v.rotation != k.rotation
                        || v.anchor != k.anchor
                        || v.mix.unwrap_or(1.) != 1.
                })
            {
                return Err(
                    "plant:true holds to the next target. Repeat the position and rotation there"
                        .into(),
                );
            }
            let mix = k.mix.unwrap_or(1.);
            if !(0.0..=1.).contains(&mix) || k.plant && mix != 1. {
                return Err("mix must be 0..1 and plants require full IK".into());
            }
            blends.push(Point {
                ease: Interpolation::Cubic,
                hold: 0.,
                phase: k.phase,
                value: [mix; 3],
                rate: None,
            });
            let position = match k.anchor {
                Some(anchor) => sub(
                    k.position,
                    Rotation::xyz(k.rotation.ok_or("anchor requires a rotation")?).rotate(anchor),
                ),
                None => k.position,
            };
            positions.push(Point {
                ease: Interpolation::Cubic,
                hold: 0.,
                phase: k.phase,
                value: position,
                rate: None,
            });
            if let Some(v) = k.rotation {
                rotations.push(Point {
                    ease: Interpolation::Cubic,
                    hold: 0.,
                    phase: k.phase,
                    value: v,
                    rate: None,
                });
            }
        }
        let pole = c.pole.or_else(||rig.preferences.get(&c.chain[2])?.pole).ok_or("IK requires pole or rig preference")?;
        let input = chain(c.chain, pole, duration, fps, &mut driven)?;
        let relative = controls::reference(rig,name,c.relative_to.as_deref(),&input.chain,steps)?;
        let report = solve_ik(rig, name, &input, |time| {
            let p = time / duration;
            let mut goal = curve(&positions,p,looping,false);
            let mut orientation = (!rotations.is_empty()).then(|| curve(&rotations,p,looping,true));
            if let Some((origin,frame)) = relative.get((p*steps as f64).round() as usize) {
                goal = add(*origin,frame.rotate(goal));
                orientation = orientation.map(|v| frame.compose(Rotation::xyz(v)).euler_xyz());
            }
            (goal,orientation,curve(&blends,p,looping,false)[0])
        })?;
        results.push(report);
    }
    if let Some(prop) = source.prop {
        results.extend(controls::bake(rig,name,prop,steps,&mut driven)?);
    }
    let clip = rig.clips.get_mut(name).unwrap();
    for (helper, rule) in source.twists {
        if !rig.bones.iter().any(|b| b.name == helper) || clip.tracks.contains_key(&helper) {
            return Err(format!(
                "twist helper {helper} must be a separate, undriven bone"
            ));
        }
        let len = length(rule.axis);
        if len < 1e-9 || !len.is_finite() || rule.fraction.abs() > 1. {
            return Err("twist requires a nonzero axis and fraction in -1..1".into());
        }
        let axis = mul(rule.axis, 1. / len);
        let input = clip
            .tracks
            .get(&rule.driver)
            .ok_or("twist driver needs a track")?;
        let keys = input
            .iter()
            .map(|k| {
                let [x, y, z, w] = Rotation::xyz(k.rotation).0;
                let projection = dot([x, y, z], axis);
                let half = if projection.hypot(w) < 1e-9 {
                    0.
                } else {
                    (projection * w.signum()).atan2(w.abs()) * rule.fraction
                };
                let [a, b, c] = mul(axis, half.sin());
                Keyframe {
                    time: k.time,
                    rotation: Rotation([a, b, c, half.cos()]).euler_xyz(),
                    translation: [0.; 3],
                }
            })
            .collect();
        clip.interpolation
            .insert(helper.clone(), clip.interpolation(&rule.driver));
        clip.tracks.insert(helper, keys);
    }
    for (helper, rule) in source.correctives {
        let [start, end] = rule.range;
        let len = length(rule.axis);
        if !rig.bones.iter().any(|b| b.name == helper)
            || clip.tracks.contains_key(&helper)
            || len < 1e-8
            || !len.is_finite()
            || start == end
        {
            return Err("use a free corrective helper, axis and distinct angle endpoints".into());
        }
        let axis = mul(rule.axis, 1. / len);
        let driver = clip
            .tracks
            .get(&rule.driver)
            .ok_or("missing corrective driver")?;
        let mut track = Vec::new();
        for key in driver {
            let [x, y, z, w] = Rotation::xyz(key.rotation).0;
            let angle = 2.
                * (dot(axis, [x, y, z]) * w.signum())
                    .atan2(w.abs())
                    .to_degrees();
            let weight = ease((angle - start) / (end - start));
            track.push(Keyframe {
                time: key.time,
                rotation: [0.; 3],
                translation: mul(rule.translation, weight),
            });
        }
        clip.interpolation
            .insert(helper.clone(), clip.interpolation(&rule.driver));
        clip.tracks.insert(helper, track);
    }
    let labels: Vec<_> = source
        .poses
        .iter()
        .filter(|p| !p.label.is_empty())
        .map(|p| json!([p.phase, p.label]))
        .collect();
    Ok(
        json!({"name":name,"poses":source.poses.len(),"labels":labels,"samples":steps+1,"constraints":results,"review":{"command":"query_animation","clip":name,"kind":"motion"}}),
    )
}

fn chain(
    names: [String; 3],
    pole: V,
    end: f64,
    fps: u32,
    driven: &mut BTreeSet<String>,
) -> Result<IkBake, String> {
    for name in &names {
        if !driven.insert(name.clone()) {
            return Err(format!("multiple IK writers for {name}"));
        }
    }
    Ok(IkBake {
        chain: names,
        pole,
        start: 0.,
        end,
        fps,
        target: [0.; 3],
        tip_rotation: None,
    })
}

// Y-up, +Z-forward in-place stride. Distances are native mesh units.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Gait {
    stride: f64,
    stance: f64,
    #[serde(default)]
    floor: f64,
    left: Option<[String; 3]>,
    right: Option<[String; 3]>,
    pelvis: Option<String>,
    width: Option<f64>,
    lift: Option<f64>,
    sink: Option<f64>,
    bounce: Option<f64>,
    sway: Option<f64>,
    heel: Option<f64>,
    toe: Option<f64>,
    roll: Option<f64>,
    toes: Option<[String; 2]>,
    strike: Option<f64>,
    poles: Option<[V; 2]>,
}

impl Gait {
    fn legs(&self) -> [[String; 3]; 2] {
        [
            self.left
                .clone()
                .unwrap_or_else(|| ["Thigh.L", "Shin.L", "Foot.L"].map(String::from)),
            self.right
                .clone()
                .unwrap_or_else(|| ["Thigh.R", "Shin.R", "Foot.R"].map(String::from)),
        ]
    }

    fn prepare(&self, rig: &Rig, clip: &mut Clip, steps: usize) -> Result<(), String> {
        if !clip.looping || self.stride <= 0. || !(0.1..=0.85).contains(&self.stance) {
            return Err("gait needs looping:true, positive stride and stance in 0.1..0.85".into());
        }
        let pelvis = self.pelvis.as_deref().unwrap_or("Pelvis");
        let origin = position(rig, pelvis)?;
        let height = origin[1] - self.floor;
        if height <= 0. || self.width.is_some_and(|v| v <= 0.) || self.lift.is_some_and(|v| v < 0.)
        {
            return Err(
                "gait needs a pelvis above floor, positive width and nonnegative lift".into(),
            );
        }
        let run = self.stance < 0.5;
        let sink = self.sink.unwrap_or(height * if run { 0.09 } else { 0.062 });
        let bounce = self
            .bounce
            .unwrap_or(height * if run { 0.04 } else { 0.018 });
        let sway = self
            .sway
            .unwrap_or(height * if run { 0.011 } else { 0.021 });
        let mut keys = Vec::new();
        for i in 0..=steps {
            let time = clip.duration * (i as f64 / steps as f64);
            let phase = if i == steps {
                0.
            } else {
                i as f64 / steps as f64
            };
            let (rotation, translation) = clip.track(pelvis, time);
            let side = (std::f64::consts::TAU * (phase - 0.23)).cos();
            let down = (2. * std::f64::consts::TAU * (phase - if run { 0.12 } else { 0.06 })).cos();
            keys.push(Keyframe {
                time,
                rotation: rotation.euler_xyz(),
                translation: add(translation, [side * sway, -sink - 0.5 * bounce * down, 0.]),
            });
        }
        clip.tracks.insert(pelvis.into(), keys);
        Ok(())
    }

    fn bake(
        &self,
        rig: &mut Rig,
        name: &str,
        fps: u32,
        driven: &mut BTreeSet<String>,
        results: &mut Vec<Value>,
    ) -> Result<(), String> {
        let duration = rig.clips[name].duration;
        for (index, names) in self.legs().into_iter().enumerate() {
            let foot = position(rig, &names[2])?;
            let height = position(rig, &names[0])?[1] - self.floor;
            if height <= 0. || foot[1] <= self.floor {
                return Err("hip and ankle must be above the gait floor".into());
            }
            let pole = self
                .poles
                .map_or(add(foot, [0., height * 0.5, height * 4.]), |a| a[index]);
            if let Some(toes) = &self.toes {
                let toe = &toes[index];
                if !rig
                    .bones
                    .iter()
                    .any(|b| b.name == *toe && b.parent.as_ref() == Some(&names[2]))
                {
                    return Err("gait toes must be children of their feet".into());
                }
                let clip = rig.clips.get_mut(name).unwrap();
                if clip.tracks.contains_key(toe) {
                    return Err("toe roll conflicts with authored toe channel".into());
                }
                let steps = (duration * fps as f64).ceil() as usize;
                let keys = (0..=steps)
                    .map(|i| {
                        let t = i as f64 / steps as f64;
                        let phase = (t + 0.5 * index as f64).fract();
                        let pitch = self.target(foot, height, index, phase).1[0];
                        let flex = 1. - ease((phase - self.stance) / ((1. - self.stance) * 0.3));
                        Keyframe {
                            time: t * duration,
                            rotation: [-pitch.max(0.) * flex, 0., 0.],
                            translation: [0.; 3],
                        }
                    })
                    .collect();
                clip.tracks.insert(toe.clone(), keys);
            }
            let input = chain(names, pole, duration, fps, driven)?;
            let report = solve_ik(rig, name, &input, |time| {
                let phase = (time / duration + 0.5 * index as f64).fract();
                let (target, rotation) = self.target(foot, height, index, phase);
                (target, Some(rotation), 1.)
            })?;
            results.push(report);
        }
        Ok(())
    }

    fn target(&self, foot: V, height: f64, index: usize, phase: f64) -> (V, V) {
        let run = self.stance < 0.5;
        let ankle = foot[1] - self.floor;
        let roll = self.roll.unwrap_or(if run { 34. } else { 22. });
        let heel = self.strike.unwrap_or(if run { -3. } else { -8. });
        let mut travel = self.stride * (self.stance * 0.5 - phase);
        let mut lift = 0.;
        let pitch = if phase <= self.stance {
            let u = phase / self.stance;
            heel * (1. - ease(u * 4.)) + roll * ease((u - 0.68) / 0.32)
        } else {
            let u = (phase - self.stance) / (1. - self.stance);
            // Match contact velocity at both ends, with a short backswing before passing.
            let envelope = u * (1. - u);
            let progress = u - envelope * (1. - 2. * u) / (1. + 6. * envelope);
            travel += self.stride * progress;
            lift = self.lift.unwrap_or(height * if run { 0.17 } else { 0.052 })
                * (std::f64::consts::PI * u).sin().powi(2);
            let peak = if run { 58. } else { 30. };
            roll + (peak - roll) * ease(u / 0.3) + (heel - peak) * ease((u - 0.3) / 0.58)
        };
        let angle = pitch.to_radians();
        let contact = if pitch >= 0. {
            self.toe.unwrap_or(ankle * 1.25)
        } else {
            -self.heel.unwrap_or(ankle * 0.5)
        };
        let x = self
            .width
            .map_or(foot[0], |w| if index == 0 { w * 0.5 } else { -w * 0.5 });
        let y = self.floor + ankle * angle.cos() + contact * angle.sin() + lift;
        let z = foot[2] + travel + ankle * angle.sin() + contact * (1. - angle.cos());
        ([x, y, z], [pitch, 0., 0.])
    }
}

fn ease(t: f64) -> f64 {
    let x = t.clamp(0., 1.);
    x * x * (3. - 2. * x)
}

fn position(rig: &Rig, name: &str) -> Result<V, String> {
    rig.bones
        .iter()
        .find(|b| b.name == name)
        .map(|b| b.position)
        .ok_or_else(|| format!("unknown motion bone {name}"))
}

pub(super) fn contacts(
    rig: &Rig,
    clip: &Clip,
    frames: &[BTreeMap<&str, Joint>],
) -> Result<Value, String> {
    let Some(value) = &clip.motion else {
        return Ok(Value::Null);
    };
    let source: Source = serde_json::from_value(value.clone()).map_err(|e| e.to_string())?;
    let mut reports = Vec::new();
    if let Some(g) = source.gait {
        let pelvis = g.pelvis.as_deref().unwrap_or("Pelvis");
        for (index, leg) in g.legs().into_iter().enumerate() {
            let foot = position(rig, &leg[2])?;
            let height = position(rig, &leg[0])?[1] - g.floor;
            let mut errors = Vec::new();
            let mut offsets = Vec::new();
            let mut peak: f64 = 0.;
            for (i, joints) in frames.iter().enumerate() {
                let phase = (i as f64 / (frames.len() - 1) as f64 + index as f64 * 0.5).fract();
                let (target, _) = g.target(foot, height, index, phase);
                let error = sub(joints[leg[2].as_str()].origin, target);
                peak = peak.max(length(error));
                if phase <= g.stance {
                    errors.push(error);
                    let center = joints.get(pelvis).ok_or("unknown gait pelvis")?.origin;
                    offsets.push(center[0] - joints[leg[2].as_str()].origin[0]);
                }
            }
            let drift = errors
                .iter()
                .map(|v| length(sub(*v, errors[0])))
                .fold(0., f64::max);
            reports.push(json!({"tip":leg[2],"stance_samples":errors.len(),"max_target_error":peak,"stance_drift":drift,"speed":g.stride/clip.duration,
                "stance_pelvis_x_min":offsets.iter().copied().reduce(f64::min),"stance_pelvis_x_max":offsets.iter().copied().reduce(f64::max)}));
        }
    }
    for c in source.ik {
        let tip = &c.chain[2];
        for (i, k) in c.targets.iter().enumerate().filter(|(_, k)| k.plant) {
            let end = c
                .targets
                .get(i + 1)
                .map_or_else(|| 1. + c.targets[0].phase, |n| n.phase);
            let mut errors = Vec::new();
            for (j, frame) in frames.iter().enumerate() {
                let mut p = j as f64 / (frames.len() - 1) as f64;
                if p < k.phase {
                    p += 1.;
                }
                if p <= end {
                    let mut goal=k.position;
                    if let (Some(anchor),Some(rotation))=(k.anchor,k.rotation){
                        goal=sub(goal,Rotation::xyz(rotation).rotate(anchor));
                    }
                    if let Some(id)=c.relative_to.as_deref(){
                        let reference=frame.get(id).ok_or("missing IK reference")?;
                        goal=add(reference.origin,reference.rotation.rotate(goal));
                    }
                    errors.push(length(sub(frame.get(tip.as_str()).ok_or("unknown IK tip")?.origin,goal)));
                }
            }
            reports.push(json!({"tip":tip,"start":k.phase,"end":end,"stance_samples":errors.len(),"max_target_error":errors.into_iter().reduce(f64::max)}));
        }
    }
    Ok(json!(reports))
}
