use super::*;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Seed {
    object: u64,
    faces: BTreeSet<u64>,
    origin: P,
    normal: P,
    up: P,
    scale: f64,
    max_move: f64,
    #[serde(default)]
    falloff: usize,
}

pub(super) fn generate(
    mesh: &mut Mesh,
    m: &mut Model,
    r: &Value,
    options: &Value,
    steps: u64,
    h: f64,
) -> Result<Value, String> {
    if options.get("network").is_some()
        || options.get("density").is_some()
        || options.get("redistribute").is_some()
    {
        return Err("a seed preserves the selected quad layout".into());
    }
    let seed: Seed =
        serde_json::from_value(options["seed"].clone()).map_err(|e| format!("seed: {e}"))?;
    let object = seed.object;
    if seed.faces.is_empty()
        || seed.faces.len() > 16384
        || seed.scale <= 0.
        || seed.max_move <= 0.
        || seed.falloff > 128
    {
        return Err(
            "seed requires selected faces, positive scale, movement and falloff <=128".into(),
        );
    }
    let (_, faces, boundary) = crate::patches::source(mesh, &options["seed"])?;
    let interior = faces
        .iter()
        .flat_map(|i| &mesh.faces[i])
        .filter(|i| !boundary.contains(i))
        .copied()
        .collect();
    crate::layout::claim(mesh, &faces, &interior, None)?;
    let z = unit(seed.normal);
    let x = unit(cross(seed.up, z));
    let y = cross(z, x);
    if length(x) < 0.9 {
        return Err("seed needs independent normal and up".into());
    }
    let local = |p| {
        let d = sub(p, seed.origin);
        mul([dot(d, x), dot(d, y), dot(d, z)], 1. / seed.scale)
    };
    let world = |p: P| {
        add(
            seed.origin,
            mul(
                add(add(mul(x, p[0]), mul(y, p[1])), mul(z, p[2])),
                seed.scale,
            ),
        )
    };
    let mut cage = Cage::default();
    let mut ids = BTreeMap::new();
    let mut vertices = Vec::new();
    for id in &faces {
        let row = &mesh.faces[id];
        if row.len() != 4 {
            return Err(format!("seed face {id} must be a quad"));
        }
        let q = std::array::from_fn(|i| {
            *ids.entry(row[i]).or_insert_with(|| {
                vertices.push(row[i]);
                cage.points.push(local(mesh.vertices[&row[i]]));
                vertices.len() - 1
            })
        });
        cage.quads.push(q);
    }
    cage.validate()?;
    let pins: BTreeSet<u64> = serde_json::from_value(r.get("pinned").cloned().unwrap_or(json!([])))
        .map_err(|_| "expected pinned vertex IDs")?;
    if pins.iter().any(|i| !ids.contains_key(i)) {
        return Err("seed pin outside selected faces".into());
    }
    let mask = if r.get("center").is_some() || r.get("radius").is_some() {
        let c: P = serde_json::from_value(r["center"].clone()).map_err(|_| "expected center")?;
        Some((
            c,
            r["radius"]
                .as_f64()
                .filter(|v| *v > 0.)
                .ok_or("expected radius")?,
        ))
    } else {
        None
    };
    let before = cage.points.clone();
    let graph = cage.neighbors();
    let mut distance = vec![seed.falloff + 1; vertices.len()];
    let mut queue = std::collections::VecDeque::new();
    for id in &boundary {
        let i = ids[id];
        distance[i] = 0;
        queue.push_back(i);
    }
    while let Some(i) = queue.pop_front() {
        for &j in &graph[i] {
            if distance[j] > distance[i] + 1 {
                distance[j] = distance[i] + 1;
                queue.push_back(j);
            }
        }
    }
    let field = &m.reference;
    let mut weights = Vec::new();
    for (i, &v) in vertices.iter().enumerate() {
        let t = distance[i] as f64 / (seed.falloff + 1) as f64;
        let w = mask.map_or(1., |(c, rad)| {
            (1. - length(sub(mesh.vertices[&v], c)) / rad).max(0.)
        });
        weights.push(if pins.contains(&v) { 0. } else { t * w });
        let q = field.project(before[i], seed.max_move / seed.scale);
        cage.points[i] = lerp(before[i], q, weights[i]);
    }
    let initial = subdivision::refined_positions(&before, &cage.quads)?;
    let (base, initial_error) = review::error(field, &initial);
    review::fit(field, &mut cage, &weights, steps, h)?;
    let target = cage.points.clone();
    let mut best = None;
    let mut rejection = String::new();
    for factor in [1., 0.5, 0.25, 0.125, 0.0625] {
        for (i, &v) in vertices.iter().enumerate() {
            if weights[i] == 0. {
                continue;
            }
            let delta = sub(target[i], before[i]);
            let limit = seed.max_move / seed.scale * weights[i];
            let step = if length(delta) > limit {
                mul(unit(delta), limit)
            } else {
                delta
            };
            let p = add(before[i], mul(step, factor));
            cage.points[i] = p;
            mesh.vertices.insert(v, world(p));
        }
        let refined = subdivision::refined_positions(&cage.points, &cage.quads)?;
        let (cost, error) = review::error(field, &refined);
        if cost >= base {
            rejection = "no reduction in subdivision error".into();
            continue;
        }
        if let Err(e) = check_geometry(mesh, object) {
            rejection = e;
            continue;
        }
        best = Some(
            json!({"subdivision_before":initial_error,"subdivision_after":error,"fraction":factor}),
        );
        break;
    }
    let fit = best.ok_or_else(|| format!("seed fit rejected: {rejection}"))?;
    let quality = crate::surface_intent::query(
        mesh,
        &json!({"object":object,"faces":faces,"command":"inspect_topology"}),
        0,
    )?;
    let faces: Vec<_> = faces.into_iter().collect();
    cage.points = vertices.iter().map(|v| mesh.vertices[v]).collect();
    cage.info = json!({"method":"seed","boundary":boundary});
    let mut result = json!({"object":object,"vertices":vertices,"faces":faces,"fit":fit,"quality":quality,"layout":cage.info});
    if r["include_geometry"] == true {
        result["points"] = json!(cage.points);
        result["quads"] = json!(cage.quads);
    }
    let guides = dependencies(mesh, &m.recipe, options);
    m.output = Some(Output {
        object,
        vertices,
        faces,
        options: options.clone(),
        cage,
        guides,
    });
    m.dirty = mask.is_some() || !pins.is_empty();
    Ok(result)
}
