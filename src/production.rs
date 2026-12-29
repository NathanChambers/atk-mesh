use crate::{
    Mesh, diagnostics,
    geometry::{add, cross, dot, length, mul, sub},
    rig::{Interpolation, Keyframe, Rotation, sample_track},
    uv,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap as Map, BTreeSet as Set},
};

type Result<T> = std::result::Result<T, String>;
type Point = [f64; 3];

#[derive(Default, Clone, Serialize, Deserialize)]
pub(crate) struct Motion {
    #[serde(default)]
    pub parents: Map<u64, u64>,
    #[serde(default)]
    pub clips: Map<String, Clip>,
}
#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct Clip {
    pub duration: f64,
    pub tracks: Map<u64, Vec<Keyframe>>,
}
impl Motion {
    pub fn empty(&self) -> bool {
        self.parents.is_empty() && self.clips.is_empty()
    }
}
pub(crate) fn validate(m: &Mesh) -> Result<()> {
    let motion = &m.motion;
    if motion.empty() {
        return Ok(());
    }
    if m.rig.is_some() {
        return Err("rigid tracks and skinning require separate documents".into());
    }
    for (&child, &parent) in &motion.parents {
        if !m.objects.contains_key(&child) || !m.objects.contains_key(&parent) {
            return Err("unknown hierarchy object".into());
        }
        let mut p = parent;
        for depth in 0..=128 {
            if p == child || depth == 128 {
                return Err("cyclic or too deep hierarchy".into());
            }
            if let Some(next) = motion.parents.get(&p) {
                p = *next
            } else {
                break;
            }
        }
    }
    for (name, c) in &motion.clips {
        if name.trim().is_empty() || !(c.duration > 0. && (c.duration as f32).is_finite()) {
            return Err("invalid clip name or duration".into());
        }
        for (id, keys) in &c.tracks {
            if !m.objects.contains_key(id)
                || keys.is_empty()
                || keys.iter().any(|k| !(0.0..=c.duration).contains(&k.time))
                || keys
                    .windows(2)
                    .any(|k| k[0].time as f32 >= k[1].time as f32)
            {
                return Err(format!("invalid track for object {id}"));
            }
        }
    }
    Ok(())
}
pub(crate) fn offset(m: &Mesh, id: u64) -> Point {
    sub(
        m.objects[&id].origin,
        m.motion
            .parents
            .get(&id)
            .map_or([0.; 3], |p| m.objects[p].origin),
    )
}
pub(crate) fn local(m: &Mesh, id: u64, c: &Clip, time: f64) -> (Rotation, Point) {
    let (q, d) = c
        .tracks
        .get(&id)
        .map_or((Rotation::IDENTITY, [0.; 3]), |keys| {
            sample_track(keys, Interpolation::Linear, time)
        });
    (q, add(offset(m, id), d))
}
fn world(m: &Mesh, id: u64, c: &Clip, time: f64) -> (Rotation, Point) {
    let (q, p) = local(m, id, c, time);
    if let Some(parent) = m.motion.parents.get(&id) {
        let (r, t) = world(m, *parent, c, time);
        (r.compose(q), add(t, r.rotate(p)))
    } else {
        (q, p)
    }
}
fn field<T: serde::de::DeserializeOwned>(v: &Value, name: &str) -> Result<T> {
    serde_json::from_value(v[name].clone()).map_err(|e| format!("{name}: {e}"))
}
pub(crate) fn edit(m: &mut Mesh, op: &str, v: &Value) -> Result<Value> {
    match op {
        "decimate" => return reduce::decimate(m, v),
        "clip-create" => {
            let name: String = field(v, "clip")?;
            if m.motion.clips.contains_key(&name) {
                return Err("clip exists".into());
            }
            let duration = field(v, "duration")?;
            m.motion.clips.insert(
                name,
                Clip {
                    duration,
                    tracks: Map::new(),
                },
            );
        }
        "pivot-set" | "parent" | "keyframe" => {
            let id = field(v, "id")?;
            let object = m.objects.get_mut(&id).ok_or("unknown object")?;
            match op {
                "pivot-set" => object.origin = field(v, "pivot")?,
                "parent" => {
                    let p: u64 = field(v, "parent")?;
                    if p == 0 {
                        m.motion.parents.remove(&id);
                    } else {
                        m.motion.parents.insert(id, p);
                    }
                }
                _ => {
                    let c = m
                        .motion
                        .clips
                        .get_mut(&field::<String>(v, "clip")?)
                        .ok_or("unknown clip")?;
                    let keys = c.tracks.entry(id).or_default();
                    let incoming: Vec<Keyframe> = field(v, "keys")?;
                    if incoming.is_empty() {
                        return Err("empty key list".into());
                    }
                    for k in incoming {
                        let i = keys.partition_point(|a| a.time < k.time);
                        if keys.get(i).is_some_and(|a| a.time == k.time) {
                            keys[i] = k
                        } else {
                            keys.insert(i, k)
                        }
                    }
                }
            }
        }
        _ => return Err("unknown production command".into()),
    }
    validate(m)?;
    Ok(json!({"operation":op,"clip":v["clip"],"object":v["id"]}))
}
pub(crate) fn query(m: &Mesh, op: &str, v: &Value) -> Result<Value> {
    if op == "inspect-budget" {
        let mut owners = Map::new();
        for (id, o) in &m.objects {
            for x in &o.vertices {
                owners.insert(*x, *id);
            }
        }
        let mut groups = Set::new();
        let mut triangles = 0;
        for (f, face) in &m.faces {
            triangles += face.len() - 2;
            groups.insert((
                owners[&face[0]],
                m.face_textures.get(f).filter(|_| uv::complete(m, *f)),
            ));
        }
        let bytes: usize = m
            .textures
            .values()
            .map(|t| 4 * t.width * t.height * (1 + t.maps.len()))
            .sum();
        return Ok(
            json!({"vertices":m.vertices.len(),"faces":m.faces.len(),"triangles":triangles,"objects":m.objects.len(),"materials":m.textures.len(),"texture_bytes_rgba8":bytes,"estimated_draw_calls":groups.len()}),
        );
    }
    let c = m
        .motion
        .clips
        .get(&field::<String>(v, "clip")?)
        .ok_or("unknown clip")?;
    if op == "clip-sample" {
        let time: f64 = field(v, "time")?;
        if !(0.0..=c.duration).contains(&time) {
            return Err("time outside clip".into());
        }
        let mut poses = Vec::new();
        for &id in m.objects.keys() {
            let (q, p) = world(m, id, c, time);
            poses.push(json!({"object":id,"origin":p,"rotation_xyzw":q.0}));
        }
        return Ok(json!({"time":time,"poses":poses}));
    }
    let id: u64 = field(v, "id")?;
    let target: u64 = field(v, "target")?;
    if id == target || !m.objects.contains_key(&id) || !m.objects.contains_key(&target) {
        return Err("need two distinct objects".into());
    }
    let steps = v["steps"].as_u64().unwrap_or(12);
    if !(1..=240).contains(&steps) {
        return Err("steps must be 1..240".into());
    }
    let triangles = |id: u64| {
        diagnostics::triangles(
            m,
            &m.faces
                .iter()
                .filter_map(|(&f, p)| m.objects[&id].vertices.contains(&p[0]).then_some(f))
                .collect(),
        )
    };
    let moving = triangles(id)?;
    let fixed = triangles(target)?;
    use rstar::{AABB, RTree, primitives::GeomWithData};
    let tree = RTree::bulk_load(
        fixed
            .iter()
            .enumerate()
            .map(|(i, t)| {
                GeomWithData::new(rstar::primitives::Rectangle::from_corners(t.min, t.max), i)
            })
            .collect(),
    );
    let mut hits = Vec::new();
    for i in 0..=steps {
        let time = c.duration * i as f64 / steps as f64;
        let (q, p) = world(m, id, c, time);
        let (r, t) = world(m, target, c, time);
        let [x, y, z, w] = r.0;
        let inv = Rotation([-x, -y, -z, w]);
        'test: for tri in &moving {
            let mut a = tri.clone();
            a.points = tri.points.map(|x| {
                add(
                    m.objects[&target].origin,
                    inv.rotate(sub(add(p, q.rotate(sub(x, m.objects[&id].origin))), t)),
                )
            });
            let bounds = AABB::from_points(&a.points);
            a.min = bounds.lower();
            a.max = bounds.upper();
            for b in tree.locate_in_envelope_intersecting(bounds) {
                if let Some((kind, _)) = diagnostics::contact(&a, &fixed[b.data], 1e-8) {
                    hits.push(json!({"time":time,"kind":kind,"faces":[a.face,fixed[b.data].face]}));
                    break 'test;
                }
            }
        }
    }
    Ok(json!({"samples":steps+1,"contacts":hits}))
}
mod reduce;

pub(crate) fn pose(m: &Mesh, name: &str, time: f64) -> Result<(Mesh, f64)> {
    let c = m.motion.clips.get(name).ok_or("unknown rigid clip")?;
    if !(0.0..=c.duration).contains(&time) {
        return Err("time outside clip".into());
    }
    let mut posed = m.clone();
    for (&id, o) in &m.objects {
        let (q, p) = world(m, id, c, time);
        for i in &o.vertices {
            posed
                .vertices
                .insert(*i, add(p, q.rotate(sub(m.vertices[i], o.origin))));
        }
        posed.objects.get_mut(&id).unwrap().origin = p;
    }
    Ok((posed, time))
}
