use super::{Path, Point, edges, fade, fade_length, positive, scope};
use crate::{Mesh, command_catalog::tool, geometry::*, normals, surface};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

pub(crate) fn schema() -> Value {
    let ids = json!({"type":"array","items":{"type":"integer"}});
    let stroke = json!({"type":"object","properties":{
        "points":{"type":"array","minItems":2,"maxItems":256,"description":"World-space fold path. Nearest vertex to first sample seeds the connected band. Supply seed to target a specific layer."},
        "end_width":{"type":"number","exclusiveMinimum":0,"description":"Interpolate half-width along the path to this value."},
        "guide":{"type":"string","description":"Named form guide. Supply seed for its target surface."},
        "vertices":{"type":"array","items":{"type":"integer"},"minItems":2,"maxItems":256,"description":"Ordered surface anchors instead of a guide."},
        "seed":{"type":"integer"},"width":{"type":"number","exclusiveMinimum":0,"description":"Half-width in metres."},
        "profile":{"type":"array","minItems":3,"maxItems":64,"items":{"type":"array","items":{"type":"number"},"minItems":2,"maxItems":2},"description":"Increasing [signed fraction, normal displacement in metres] from [-1,0] to [1,0]. Positive side follows tangent cross normal."},
        "fade_start":{"type":"number","minimum":0},"fade_end":{"type":"number","minimum":0}
    },"required":["width","profile"],"oneOf":[{"required":["points"]},{"required":["guide","seed"]},{"required":["vertices"]}]});
    tool(
        "sculpt_profile",
        "Shape a ridge and valley on a connected surface along world points, ordered vertices or a form guide. Add strokes from the same starting pose. Pins block traversal. Reports local sample spacing.",
        json!({"type":"object","properties":{"object":{"type":"integer"},"revision":{"type":"integer"},"pinned":ids,
        "smooth_passes":{"type":"integer","minimum":0,"maximum":8,"description":"Soften the combined displacement across adjacent affected vertices without relaxing the source surface."},
        "strokes":{"type":"array","minItems":1,"maxItems":64,"items":stroke}},"required":["object","strokes"]}),
    )
}

fn height(profile: &[[f64; 2]], t: f64) -> f64 {
    let j = profile
        .partition_point(|pair| pair[0] < t)
        .clamp(1, profile.len() - 1);
    let [x, a] = profile[j - 1];
    let [y, b] = profile[j];
    a + (b - a) * (t - x) / (y - x)
}

pub(crate) fn apply(mesh: &mut Mesh, request: &Value) -> Result<Value, String> {
    let ids = scope(mesh, request)?;
    let passes = match request.get("smooth_passes") {
        None => 0,
        Some(n) => n
            .as_u64()
            .filter(|&v| v <= 8)
            .ok_or("smooth_passes must be 0..8")?,
    };
    let pinned: BTreeSet<u64> = request
        .get("pinned")
        .map(|v| serde_json::from_value(v.clone()))
        .transpose()
        .map_err(|_| "pinned must contain vertex IDs")?
        .unwrap_or_default();
    if !pinned.is_subset(&ids) {
        return Err("pin outside object".into());
    }
    let strokes = request["strokes"]
        .as_array()
        .filter(|s| (1..=64).contains(&s.len()))
        .ok_or("expected 1..64 strokes")?;
    let mut adj = BTreeMap::<u64, BTreeSet<u64>>::new();
    let mut normals = BTreeMap::<u64, Point>::new();
    for face in mesh.faces.values().filter(|f| ids.contains(&f[0])) {
        let n = normals::face(mesh, face);
        for (a, b) in edges(face) {
            let sum = normals.entry(a).or_default();
            *sum = add(*sum, n);
            adj.entry(a).or_default().insert(b);
            adj.entry(b).or_default().insert(a);
        }
    }
    let mut offsets = BTreeMap::<u64, Point>::new();
    let mut reports = Vec::new();
    for s in strokes {
        let width = positive(s, "width")?;
        let profile: Vec<[f64; 2]> = serde_json::from_value(s["profile"].clone())
            .map_err(|_| "expected [fraction,height] pairs")?;
        if !(3..=64).contains(&profile.len())
            || profile[0] != [-1., 0.]
            || profile.last() != Some(&[1., 0.])
            || profile.windows(2).any(|p| p[1][0] <= p[0][0])
        {
            return Err("use 3..64 increasing profile pairs from [-1,0] to [1,0]".into());
        }
        let end_width = if s.get("end_width").is_some() { positive(s, "end_width")? } else { width };
        let samples = s.get("points").map(|value| {
            let points: Vec<Point> = serde_json::from_value(value.clone()).map_err(|_| "expected XYZ points")?;
            if !(2..=256).contains(&points.len()) || s.get("guide").is_some() || s.get("vertices").is_some() {
                return Err("supply 2..256 points alone or with a seed");
            }
            Ok(points)
        }).transpose()?;

        let anchors: Vec<u64> = if let Some(points) = &samples {
            let seed = if let Some(value) = s.get("seed") {
                value.as_u64().ok_or("invalid seed")?
            } else {
                let distance = |id: &u64| length(sub(mesh.vertices[id], points[0]));
                let nearest = ids.iter().min_by(|a,b| distance(a).total_cmp(&distance(b))).ok_or("empty object")?;
                if distance(nearest) >= width {
                    return Err("first fold sample is outside the brush width".into());
                }
                *nearest
            };
            vec![seed]
        } else if s.get("vertices").is_some() {
            if s.get("guide").is_some() || s.get("seed").is_some() {
                return Err("choose vertices or guide with seed".into());
            }
            let a: Vec<u64> =
                serde_json::from_value(s["vertices"].clone()).map_err(|_| "expected vertex IDs")?;
            if !(2..=256).contains(&a.len()) {
                return Err("expected 2..256 anchors".into());
            }
            a
        } else {
            vec![s["seed"].as_u64().ok_or("guide requires a seed vertex")?]
        };
        if anchors
            .iter()
            .any(|id| !ids.contains(id) || pinned.contains(id))
        {
            return Err("anchors must be unpinned vertices on this object".into());
        }
        let path = if let Some(points) = samples {
            Path::from_samples(points, false)?
        } else if anchors.len() == 1 {
            Path::read(mesh, s)?
        } else {
            Path::from_samples(anchors.iter().map(|id| mesh.vertices[id]).collect(), false)?
        };
        let start = fade_length(s, "fade_start")?;
        let end = fade_length(s, "fade_end")?;
        let total = *path.lengths.last().unwrap();
        if path.closed && (start > 0. || end > 0.) {
            return Err("closed guides cannot taper at endpoints".into());
        }
        // Flood only inside the stroke band. Nearby sheets outside the seeded island stay untouched.
        let mut stack = vec![anchors[0]];
        let mut seen = BTreeSet::new();
        let mut band = BTreeSet::new();
        let mut spacing = vec![];
        while let Some(id) = stack.pop() {
            if !seen.insert(id) || pinned.contains(&id) {
                continue;
            }
            let p = mesh.vertices[&id];
            let (distance, tangent, offset, arc) = path.project(p);
            let width = width + (end_width - width) * (arc / total);
            if distance >= width {
                continue;
            }
            band.insert(id);
            let normal = normals::unit(*normals.get(&id).ok_or("isolated stroke vertex")?);
            let across = normals::unit(cross(tangent, normal));
            let sign = dot(across, offset);
            let t = if sign < 0. {
                -distance / width
            } else {
                distance / width
            };
            let amount = height(&profile, t) * fade(arc, start) * fade(total - arc, end);
            let delta = offsets.entry(id).or_default();
            *delta = add(*delta, mul(normal, amount));
            let mut step = 0_f64;
            for &next in &adj[&id] {
                step = step.max(dot(across, sub(mesh.vertices[&next], p)).abs());
                if !seen.contains(&next) {
                    stack.push(next)
                }
            }
            spacing.push(step);
        }
        if anchors.iter().any(|id| !band.contains(id)) {
            return Err(
                "anchors disconnected inside stroke band; check seed, width and pins".into(),
            );
        }
        spacing.sort_by(f64::total_cmp);
        let typical = spacing[spacing.len() / 2];
        let interval = profile
            .windows(2)
            .map(|p| width.min(end_width) * (p[1][0] - p[0][0]))
            .fold(width, f64::min);
        reports.push(json!({"vertices":band.len(),"median_cross_step":typical,"min_profile_interval":interval,
            "coarse":typical>interval || typical==0.}));
    }
    // Blend the edit field, not the garment. Unaffected points (including taper ends)
    // stay fixed and contribute a zero offset to their immediate neighbours.
    offsets.retain(|_, d| *d != [0.; 3]);
    for _ in 0..passes {
        offsets = offsets
            .iter()
            .map(|(&id, &delta)| {
                let neighbors = &adj[&id];
                let sum = neighbors
                    .iter()
                    .filter_map(|k| offsets.get(k))
                    .copied()
                    .fold([0.; 3], add);
                (id, lerp(delta, mul(sum, 1. / neighbors.len() as f64), 0.55))
            })
            .collect();
    }
    let changes: Vec<_> = offsets
        .into_iter()
        .filter(|(_, delta)| *delta != [0.; 3])
        .map(|(vertex, delta)| json!({"vertex":vertex,"delta":delta}))
        .collect();
    if changes.is_empty() {
        return Err("no displacement; check path resolution, taper and profile heights".into());
    }
    let mut result = surface::move_vertices(
        mesh,
        &json!({"object":request["object"],"offsets":changes,"validate_faces":true}),
    )?;
    result["profiles"] = json!(reports);
    Ok(result)
}
