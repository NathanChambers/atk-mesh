use super::*;
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Bind {
    bones: Vec<String>,
    objects: Vec<u64>,
    radius: f64,
    influences: Option<usize>,
}

pub(super) fn automatic(
    mesh: &Mesh,
    settings: &Value,
) -> Result<BTreeMap<u64, Vec<Influence>>, String> {
    let rig = mesh.rig.as_ref().ok_or("define a rig first")?;
    let spec: Bind = serde_json::from_value(settings.clone()).map_err(|e| e.to_string())?;
    let limit = spec.influences.unwrap_or(4);
    if !(1..=4).contains(&limit)
        || spec.radius <= 0.
        || spec.bones.is_empty()
        || spec.objects.is_empty()
    {
        return Err("auto needs objects, bones, positive radius and 1..4 influences".into());
    }
    let mut segments = vec![];
    let mut seen = BTreeSet::new();
    for name in &spec.bones {
        if !seen.insert(name) {
            return Err("duplicate automatic binding bone".into());
        }
        let b = rig
            .bones
            .iter()
            .find(|b| b.name == *name)
            .ok_or_else(|| format!("unknown bone {name}"))?;
        let children: Vec<_> = rig
            .bones
            .iter()
            .filter(|c| c.parent.as_ref() == Some(name))
            .collect();
        let end = b.tail.unwrap_or_else(|| {
            if children.len() == 1 {
                children[0].position
            } else {
                b.position
            }
        });
        segments.push((name, b.position, sub(end, b.position)));
    }
    let mut weights = BTreeMap::new();
    for id in spec.objects {
        let obj = mesh
            .objects
            .get(&id)
            .ok_or_else(|| format!("unknown object {id}"))?;
        for v in &obj.vertices {
            let mut distances = vec![];
            for &(name, start, axis) in &segments {
                let p = sub(mesh.vertices[v], start);
                let t = (dot(p, axis) / dot(axis, axis).max(1e-12)).clamp(0., 1.);
                distances.push((length(sub(p, mul(axis, t))), name));
            }
            distances.sort_by(|a, b| a.0.total_cmp(&b.0));
            let nearest = distances[0].0;
            let mut row: Vec<_> = distances
                .into_iter()
                .take(limit)
                .filter_map(|(d, name)| {
                    let t = 1. - (d - nearest) / spec.radius;
                    (t > 0.).then(|| Influence {
                        bone: name.clone(),
                        weight: t * t,
                    })
                })
                .collect();
            let sum = row.iter().map(|i| i.weight).sum::<f64>();
            for w in &mut row {
                w.weight /= sum;
            }
            weights.insert(*v, row);
        }
    }
    Ok(weights)
}

pub(super) fn strain(mesh: &Mesh, request: &Value) -> Result<Value, String> {
    let name = request["clip"].as_str().ok_or("clip required")?;
    let samples = request["samples"].as_u64().unwrap_or(16);
    let rig = mesh.rig.as_ref().ok_or("missing rig")?;
    let clip = rig.clips.get(name).ok_or("unknown clip")?;
    if !(2..=120).contains(&samples) || mesh.faces.len() * samples as usize > 5000000 {
        return Err("use 2..120 samples up to 5M face samples".into());
    }
    let mut edges = BTreeSet::new();
    for f in mesh.faces.values() {
        for (&a, &b) in f.iter().zip(f.iter().cycle().skip(1)) {
            edges.insert((a.min(b), a.max(b)));
        }
    }
    let mut peak: BTreeMap<_, (f64, f64, f64)> = BTreeMap::new();
    for frame in 0..=samples {
        let time = frame as f64 / samples as f64 * clip.duration;
        let joints = sample_joints(rig, clip, time);
        let positions = pose_vertices(mesh, rig, &joints)?;
        for &(a, b) in &edges {
            let rest = length(sub(mesh.vertices[&a], mesh.vertices[&b]));
            if rest < 1e-8 {
                continue;
            }
            let ratio = length(sub(positions[&a], positions[&b])) / rest;
            let change = (ratio - 1.).abs();
            let row = peak.entry((a, b)).or_default();
            if change > row.0 {
                *row = (change, ratio, time);
            }
        }
    }
    let mut rows: Vec<_> = peak.into_iter().collect();
    rows.sort_by(|a, b| b.1.0.total_cmp(&a.1.0));
    Ok(
        json!({"edges":rows.len(),"worst":rows.iter().take(20).map(|(edge,(_,ratio,time))|json!({"vertices":edge,"ratio":ratio,"time":time})).collect::<Vec<_>>()}),
    )
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Smooth {
    objects: Vec<u64>,
    iterations: usize,
    strength: f64,
    #[serde(default)]
    locked: BTreeSet<u64>,
}
pub(super) fn smooth(mesh: &Mesh, v: &Value) -> Result<BTreeMap<u64, Vec<Influence>>, String> {
    let spec: Smooth = serde_json::from_value(v.clone()).map_err(|e| e.to_string())?;
    if spec.objects.is_empty()
        || !(1..=20).contains(&spec.iterations)
        || !(0.0..=1.).contains(&spec.strength)
    {
        return Err("smooth needs objects, strength 0..1 and 1..20 iterations".into());
    }
    let rig = mesh.rig.as_ref().ok_or("missing rig")?;
    let mut rows = BTreeMap::new();
    for id in spec.objects {
        for v in &mesh.objects.get(&id).ok_or("unknown object")?.vertices {
            if let Some(w) = rig.weights.get(v) {
                rows.insert(*v, w.clone());
            }
        }
    }
    if rows.is_empty() {
        return Err("no weighted vertices".into());
    }
    let mut adj = BTreeMap::<u64, BTreeSet<u64>>::new();
    for face in mesh.faces.values() {
        for (&a, &b) in face.iter().zip(face.iter().cycle().skip(1)) {
            if rows.contains_key(&a) && rows.contains_key(&b) {
                adj.entry(a).or_default().insert(b);
                adj.entry(b).or_default().insert(a);
            }
        }
    }
    for _ in 0..spec.iterations {
        let mut next = rows.clone();
        for (&id, neighbors) in &adj {
            if spec.locked.contains(&id) {
                continue;
            }
            let mut weights = BTreeMap::new();
            for &other in neighbors.iter().chain([&id]) {
                let factor = if id == other {
                    1. - spec.strength
                } else {
                    spec.strength / neighbors.len() as f64
                };
                for inf in &rows[&other] {
                    *weights.entry(inf.bone.clone()).or_insert(0.) += factor * inf.weight;
                }
            }
            let mut row: Vec<_> = weights
                .into_iter()
                .filter(|(_, w)| *w > 0.)
                .map(|(bone, weight)| Influence { bone, weight })
                .collect();
            row.sort_by(|a, b| b.weight.total_cmp(&a.weight));
            row.truncate(4);
            let sum = row.iter().map(|i| i.weight).sum::<f64>();
            for i in &mut row {
                i.weight /= sum;
            }
            next.insert(id, row);
        }
        rows = next;
    }
    Ok(rows)
}
