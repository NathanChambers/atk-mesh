//! FBX source curves remain independent of the evaluated, rest-aligned playback tracks.
use super::*;
use crate::rig::Rig;
use std::collections::BTreeMap;
use ufbx::{Matrix, Node, Scene};

pub(super) fn inspect(s: &Scene) -> Value {
    json!({"fps":s.settings.frames_per_second,"meshes":s.nodes.iter().filter(|n|n.mesh.is_some()).map(|n|n.element.name.as_ref()).collect::<Vec<&str>>(),
 "bones":s.nodes.iter().filter(|n|n.bone.is_some()).count(),
 "takes":s.anim_stacks.iter().map(|t|json!({"take":t.element.name.as_ref(),"frames":[t.time_begin*s.settings.frames_per_second,t.time_end*s.settings.frames_per_second]})).collect::<Vec<_>>()})
}
pub(super) fn selected(req: &Value, node: &Node) -> Result<bool, String> {
    let Some(names) = req.get("meshes") else {
        return Ok(true);
    };
    Ok(names
        .as_array()
        .ok_or("meshes must be a name list")?
        .iter()
        .any(|v| v.as_str() == Some(node.element.name.as_ref())))
}

fn pack(m: Matrix) -> [f64; 12] {
    [
        m.m00, m.m10, m.m20, m.m01, m.m11, m.m21, m.m02, m.m12, m.m22, m.m03, m.m13, m.m23,
    ]
}
fn unpack([m00, m10, m20, m01, m11, m21, m02, m12, m22, m03, m13, m23]: [f64; 12]) -> Matrix {
    Matrix {
        m00,
        m10,
        m20,
        m01,
        m11,
        m21,
        m02,
        m12,
        m22,
        m03,
        m13,
        m23,
    }
}
#[derive(Default)]
pub(super) struct Skin {
    weights: BTreeMap<u64, Value>,
    bind: BTreeMap<String, [f64; 12]>,
    reduced: usize,
    source_weights: BTreeMap<u64, Value>,
}
impl Skin {
    pub(super) fn add(&mut self, m: &ufbx::Mesh, ids: &[u64]) -> Result<(), String> {
        if m.skin_deformers.len() != 1 {
            return Err("select meshes with one skin deformer each".into());
        }
        let skin = &m.skin_deformers[0];
        let mut names = vec![];
        for cluster in &skin.clusters {
            let b = cluster.bone_node.as_ref().ok_or("missing cluster joint")?;
            let name = b.element.name.to_string();
            self.bind.insert(name.clone(), pack(cluster.bind_to_world));
            names.push(name);
        }
        for (&id, v) in ids.iter().zip(skin.vertices.iter()) {
            let start = v.weight_begin as usize;
            let mut ws = BTreeMap::new();
            for w in skin.weights.iter().skip(start).take(v.num_weights as usize) {
                if w.weight > 0. {
                    *ws.entry(&names[w.cluster_index as usize]).or_insert(0.0) += w.weight;
                }
            }
            let mut ws: Vec<_> = ws.into_iter().collect();
            ws.sort_by(|a, b| b.1.total_cmp(&a.1));
            self.source_weights.insert(
                id,
                json!(
                    ws.iter()
                        .map(|(bone, weight)| json!({"bone":bone,"weight":weight}))
                        .collect::<Vec<_>>()
                ),
            );
            if ws.len() > 4 {
                self.reduced += 1;
                ws.truncate(4);
            }
            let sum: f64 = ws.iter().map(|w| w.1).sum();
            if sum > 0. {
                self.weights.insert(
                    id,
                    json!(
                        ws.into_iter()
                            .map(|(bone, w)| json!({"bone":bone,"weight":w/sum}))
                            .collect::<Vec<_>>()
                    ),
                );
            }
        }
        Ok(())
    }
    pub(super) fn finish(
        mut self,
        mesh: &mut Mesh,
        s: &Scene,
        req: &Value,
    ) -> Result<Value, String> {
        if mesh.rig.is_some() {
            return Err(
                "character import requires a fresh rig. Use animation for companion files".into(),
            );
        }
        if let Some(names) = req["meshes"].as_array() {
            for name in names {
                if !s
                    .nodes
                    .iter()
                    .any(|n| n.mesh.is_some() && name.as_str() == Some(n.element.name.as_ref()))
                {
                    return Err(format!("mesh not found: {name}"));
                }
            }
        }
        let mut bones = vec![];
        let mut parents = BTreeMap::new();
        for n in &s.nodes {
            let parent = n
                .parent
                .as_ref()
                .and_then(|p| parents.get(&p.element.typed_id))
                .cloned()
                .flatten();
            let name = n.element.name.to_string();
            if n.bone.is_some() || self.bind.contains_key(&name) {
                let bind = self
                    .bind
                    .entry(name.clone())
                    .or_insert_with(|| pack(n.node_to_world));
                bones.push(json!({"name":name,"parent":parent,"position":&bind[9..]}));
                parents.insert(n.element.typed_id, Some(name));
            } else {
                parents.insert(n.element.typed_id, parent);
            }
        }
        mesh.rig = Some(
            serde_json::from_value(json!({"bones":bones,"weights":self.weights,"source_weights":self.source_weights,"bind":self.bind}))
                .map_err(|e| e.to_string())?,
        );
        let clips = if req.get("clips").is_some() {
            append(mesh, s, req)?
        } else {
            json!({})
        };
        Ok(
            json!({"bones":bones.len(),"weighted":self.weights.len(),"reduced_to_four":self.reduced,"animation":clips,"units":"cm","omitted":"materials, UVs, normals and animated scale"}),
        )
    }
}

fn curves(take: &ufbx::AnimStack, first: f64, last: f64, fps: f64) -> Result<Value, String> {
    let mut result = json!({});
    let mut count = 0;
    for (layer, l) in take.layers.iter().enumerate() {
        for p in &l.anim_props {
            for (axis, c) in p.anim_value.curves.iter().enumerate() {
                let Some(curve) = c else { continue };
                let begin = curve.keyframes.partition_point(|k| k.time < first - 1e-7);
                let mut keys = vec![];
                for k in curve
                    .keyframes
                    .iter()
                    .skip(begin)
                    .take_while(|k| k.time <= last + 1e-7)
                {
                    count += 1;
                    if count > 300000 {
                        return Err("narrow the source range to at most 300000 curve keys".into());
                    }
                    keys.push(json!([
                        k.time * fps,
                        k.value,
                        format!("{:?}", k.interpolation),
                        k.left.dx,
                        k.left.dy,
                        k.right.dx,
                        k.right.dy
                    ]));
                }
                if !keys.is_empty() {
                    result[p.element.name.as_ref()]
                        [format!("{layer}:{}:{axis}", p.prop_name.as_ref())] = json!(keys);
                }
            }
        }
    }
    Ok(result)
}

pub(super) fn append(mesh: &mut Mesh, scene: &Scene, req: &Value) -> Result<Value, String> {
    let rig = mesh.rig.as_mut().ok_or("import a character first")?;
    let fps = scene.settings.frames_per_second;
    if !fps.is_finite() || fps <= 0. {
        return Err("invalid FBX timebase".into());
    }
    let clips = req["clips"]
        .as_array()
        .filter(|c| !c.is_empty())
        .ok_or("clips must specify named take ranges")?;
    let mut budget = 250000usize;
    let mut names = vec![];
    for spec in clips {
        let name = spec["name"].as_str().ok_or("clip needs a name")?;
        if rig.clips.contains_key(name) {
            return Err(format!("clip already exists: {name}"));
        }
        let take = scene
            .anim_stacks
            .iter()
            .find(|t| {
                spec["take"].as_str() == Some(t.element.name.as_ref())
                    || spec.get("take").is_none() && scene.anim_stacks.len() == 1
            })
            .ok_or("unknown or ambiguous take. Use inspect")?;
        let frames = match spec.get("frames") {
            Some(v) => serde_json::from_value::<[f64; 2]>(v.clone()).map_err(|e| e.to_string())?,
            None => [
                (take.time_begin * fps).round(),
                (take.time_end * fps).round(),
            ],
        };
        let [a, b] = frames;
        if a >= b
            || a.fract() != 0.
            || b.fract() != 0.
            || b - a > 10000.
            || a < (take.time_begin * fps).floor() - 0.01
            || b > (take.time_end * fps).ceil() + 0.01
        {
            return Err(format!("invalid frame range {frames:?} for {name}"));
        }
        let steps = (b - a) as usize;
        budget = budget
            .checked_sub((steps + 1) * rig.bones.len())
            .ok_or("narrow FBX take ranges to 250000 joint samples per import")?;
        let tracks = bake(scene, rig, take, a, steps, fps)?;
        let source = json!({"take":take.element.name.as_ref(),"fps":fps,"frames":frames,"curves":curves(take,a/fps,b/fps,fps)?});
        let clip=serde_json::from_value(json!({"duration":steps as f64/fps,"looping":spec["looping"].as_bool().unwrap_or(false),"tracks":tracks,"fbx":source})).map_err(|e|e.to_string())?;
        rig.clips.insert(name.to_string(), clip);
        names.push(name);
    }
    Ok(
        json!({"clips":names,"fps":fps,"note":"World poses sampled at source fps. Scale omitted. query_animation kind fbx for original channels."}),
    )
}

fn bake(
    s: &Scene,
    rig: &Rig,
    take: &ufbx::AnimStack,
    start: f64,
    steps: usize,
    fps: f64,
) -> Result<Value, String> {
    let mut ids = BTreeMap::new();
    for n in &s.nodes {
        let name = n.element.name.as_ref();
        if rig.bind.contains_key(name) && ids.insert(name, n.element.typed_id as usize).is_some() {
            return Err(format!("ambiguous FBX node {name}"));
        }
    }
    let mut nodes = vec![];
    let mut needed = BTreeSet::new();
    for b in &rig.bones {
        let id = *ids
            .get(b.name.as_str())
            .ok_or_else(|| format!("missing FBX joint or bind for {}", b.name))?;
        let mut n = &s.nodes[id];
        loop {
            needed.insert(n.element.typed_id);
            let Some(parent) = n.parent.as_ref() else {
                break;
            };
            n = parent;
        }
        let bind = unpack(rig.bind[&b.name]);
        if ufbx::matrix_determinant(&bind).abs() < 1e-16 {
            return Err(format!("singular bind for {}", b.name));
        }
        let parent = b.parent.as_ref().map(|p| ids[p.as_str()]);
        nodes.push((id, parent, ufbx::matrix_invert(&bind), b));
    }
    let order: Vec<_> = s
        .nodes
        .iter()
        .filter(|n| needed.contains(&n.element.typed_id))
        .collect();
    let mut worlds = vec![Matrix::default(); s.nodes.len()];
    let mut inverse = worlds.clone();
    let mut tracks = BTreeMap::<&str, Vec<Value>>::new();
    for i in 0..=steps {
        let time = (start + i as f64) / fps;
        for n in &order {
            let m = ufbx::transform_to_matrix(&ufbx::evaluate_transform(&take.anim, n, time));
            worlds[n.element.typed_id as usize] = match &n.parent {
                Some(p) => ufbx::matrix_mul(&worlds[p.element.typed_id as usize], &m),
                None => m,
            };
        }
        for &(id, parent, inv, b) in &nodes {
            let world = ufbx::matrix_mul(&worlds[id], &inv);
            inverse[id] = ufbx::matrix_invert(&world);
            let local = parent.map_or(world, |p| ufbx::matrix_mul(&inverse[p], &world));
            let [x, y, z] = b.position;
            let point = coordinates(ufbx::transform_position(&local, ufbx::Vec3 { x, y, z }));
            let translation = crate::geometry::sub(point, b.position);
            let rotation = coordinates(ufbx::quat_to_euler(
                ufbx::matrix_to_transform(&local).rotation,
                ufbx::RotationOrder::Xyz,
            ));
            tracks
                .entry(&b.name)
                .or_default()
                .push(json!({"time":i as f64/fps,"rotation":rotation,"translation":translation}));
        }
    }
    Ok(json!(tracks))
}
