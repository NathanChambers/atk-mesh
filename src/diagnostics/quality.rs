use super::*;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Quality {
    ground_y: Option<f64>,
    max_aspect: Option<f64>,
    #[serde(default)]
    gaps: Vec<Gap>,
    #[serde(default)]
    openings: Vec<[[f64; 3]; 2]>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Gap {
    a: Value,
    b: Value,
    #[serde(default)]
    min: f64,
    max: f64,
}

pub(super) fn review(
    mesh: &Mesh,
    options: &Value,
    triangles: &[Triangle],
    selected: &BTreeSet<u64>,
    epsilon: f64,
) -> Result<Value, String> {
    let q: Quality =
        serde_json::from_value(options.clone()).map_err(|e| format!("quality: {e}"))?;
    if q.max_aspect.is_some_and(|v| v < 1.0)
        || q.gaps.len() > 16
        || q.openings.len() > 32
        || (q.ground_y.is_none()
            && q.max_aspect.is_none()
            && q.gaps.is_empty()
            && q.openings.is_empty())
    {
        return Err(
            "quality requires ground_y, max_aspect >= 1 up to 16 gaps or up to 32 openings".into(),
        );
    }
    let mut warnings = Vec::new();
    if !q.openings.is_empty() && triangles.is_empty() {
        return Err("opening probes need geometry".into());
    }
    for (index, &[start, end]) in q.openings.iter().enumerate() {
        if length(sub(end, start)) <= epsilon {
            return Err(format!("opening {index} must be longer than tolerance"));
        }
        let nearest = triangles
            .iter()
            .filter_map(|triangle| {
                let point = segment_triangle(start, end, triangle.points, 1e-10)?;
                Some((length(sub(point, start)), triangle, point))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((distance, triangle, point)) = nearest {
            warnings.push(
                json!({"kind":"blocked_opening","opening":index,"object":triangle.object,
                "face":triangle.face,"location":point,"distance":distance}),
            );
        }
    }
    for (index, gap) in q.gaps.iter().enumerate() {
        if gap.min < 0.0 || gap.max < gap.min {
            return Err(format!("quality gap {index} requires 0 <= min <= max"));
        }
        let measurement = clearance(mesh, &json!({"a":gap.a,"b":gap.b}))?;
        let distance = measurement["distance"]
            .as_f64()
            .ok_or("invalid clearance")?;
        if distance + epsilon < gap.min || distance > gap.max + epsilon {
            warnings.push(json!({"kind":if distance < gap.min {"too_close"} else {"too_far"},
                "gap":index,"distance":distance,"min":gap.min,"max":gap.max,"closest":measurement["closest"]}));
        }
    }
    let mut below = BTreeMap::new();
    let mut slivers = BTreeMap::new();
    for t in triangles.iter().filter(|t| selected.contains(&t.face)) {
        if let Some(y) = q.ground_y {
            let depth = y - t.min[1];
            if depth > epsilon {
                let worst = below.entry(t.object).or_insert((0.0, t.face));
                if depth > worst.0 {
                    *worst = (depth, t.face);
                }
            }
        }
        if let Some(limit) = q.max_aspect {
            let [a, b, c] = t.points;
            let longest = length(sub(a, b))
                .max(length(sub(b, c)))
                .max(length(sub(c, a)));
            let aspect = longest * longest / length(cross(sub(b, a), sub(c, a)));
            if aspect > limit {
                let worst = slivers.entry(t.object).or_insert((0.0, t.face, 0usize));
                worst.2 += 1;
                if aspect > worst.0 {
                    worst.0 = aspect;
                    worst.1 = t.face;
                }
            }
        }
    }
    for (object, (depth, face)) in below {
        warnings.push(json!({"kind":"below_ground","object":object,"depth":depth,"face":face}));
    }
    for (object, (aspect, face, count)) in slivers {
        warnings.push(
            json!({"kind":"sliver","object":object,"aspect":aspect,"face":face,"triangles":count}),
        );
    }
    let mut counts = BTreeMap::new();
    for warning in &warnings {
        *counts
            .entry(warning["kind"].as_str().unwrap().to_owned())
            .or_insert(0usize) += 1;
    }
    let total = warnings.len();
    warnings.truncate(64);
    Ok(
        json!({"warnings":warnings,"total":total,"truncated":total>64,"counts":counts,"openings_checked":q.openings.len(),"gaps_checked":q.gaps.len()}),
    )
}
