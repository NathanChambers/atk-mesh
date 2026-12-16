use super::*;

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Constraint {
    kind: String,
    start: P,
    end: P,
    #[serde(default)]
    margin: f64,
    #[serde(default)]
    adjust: Vec<String>,
    #[serde(default)]
    travel: P,
    #[serde(default = "priority")]
    priority: u8,
}
fn priority() -> u8 {
    1
}

impl Constraint {
    fn measure(&self, f: &Field) -> (f64, P) {
        let mut worst = (f64::NEG_INFINITY, self.start);
        for i in 0..=32 {
            let p = lerp(self.start, self.end, i as f64 / 32.);
            let d = f.value(p);
            let error = self.margin + if self.kind == "wall" { d } else { -d };
            if error > worst.0 {
                worst = (error, p)
            }
        }
        worst
    }
}

fn score(f: &Field, cs: &[Constraint]) -> [f64; 4] {
    let mut result = [0.; 4];
    for c in cs {
        let error = c.measure(f).0.max(0.);
        result[c.priority as usize] += error * error;
    }
    result
}

pub(super) fn resolve(mesh: &Mesh, r: &Value) -> Result<(Field, Value), String> {
    let mut field: Field =
        serde_json::from_value(r.clone()).map_err(|e| format!("structure: {e}"))?;
    for part in &mut field.parts {
        if let Some(id) = &part.guide {
            let g = mesh
                .form_guides
                .get(id)
                .ok_or_else(|| format!("missing guide {id}"))?;
            part.path = g.route("samples")?;
            part.closed = g.closed;
        }
    }
    field.validate()?;
    let cs: Vec<Constraint> =
        serde_json::from_value(r.get("constraints").cloned().unwrap_or(json!([])))
            .map_err(|e| format!("constraints: {e}"))?;
    if cs.len() > 64 {
        return Err("maximum 64 constraints".into());
    }
    let mut free = BTreeMap::new();
    for c in &cs {
        if !matches!(c.kind.as_str(), "wall" | "clearance" | "depth")
            || c.margin < 0.
            || c.priority > 3
        {
            return Err("constraint requires wall, clearance or depth, priority 0..3 and nonnegative margin".into());
        }
        for id in &c.adjust {
            let i = field
                .parts
                .iter()
                .position(|p| &p.id == id)
                .ok_or_else(|| format!("unknown adjustable part {id}"))?;
            if field.parts[i].locked {
                continue;
            }
            if length(c.travel) == 0. {
                return Err(format!("missing adjustment travel for {id}"));
            }
            if free.insert(i, c.travel).is_some_and(|v| v != c.travel) {
                return Err(format!("conflicting travel for {id}"));
            }
        }
    }
    if free.len() > 16 {
        return Err("maximum 16 adjustable parts".into());
    }
    let original = field.clone();
    let mut best = score(&field, &cs);
    for step in [1. / 12., 1. / 96., 1. / 768.] {
        for (&i, &travel) in &free {
            let start = original.parts[i].offset;
            let mut chosen = field.parts[i].offset;
            let center = if step >= 0.08 {
                0.
            } else {
                length(sub(chosen, start)) / length(travel)
            };
            for j in -8..=12 {
                let t = (center + step * j as f64).clamp(0., 1.);
                let point = add(start, mul(travel, t));
                field.parts[i].offset = point;
                let cost = score(&field, &cs);
                if cost < best
                    || (cost == best && length(sub(point, start)) < length(sub(chosen, start)))
                {
                    best = cost;
                    chosen = point;
                }
            }
            field.parts[i].offset = chosen;
        }
    }
    let mut constraints = Vec::new();
    let mut ok = true;
    for c in &cs {
        let (deficit, at) = c.measure(&field);
        let intervals = section(&field, c.start, c.end, 1024);
        let desired = c.kind == "wall";
        let available: f64 = intervals
            .iter()
            .take_while(|v| {
                v["solid"] == desired || v["length"].as_f64().unwrap_or(0.) < field.span() * 1e-7
            })
            .filter_map(|v| v["length"].as_f64())
            .sum();
        let pass = deficit <= field.span() * 1e-7
            && available + field.span() * 1e-7 >= length(sub(c.end, c.start));
        ok &= pass;
        let locked: Vec<_> = field
            .parts
            .iter()
            .filter(|p| p.locked && c.adjust.contains(&p.id))
            .map(|p| &p.id)
            .collect();
        let near = field
            .parts
            .iter()
            .min_by(|a, b| a.distance(at).abs().total_cmp(&b.distance(at).abs()))
            .map(|p| &p.id);
        constraints.push(json!({"kind":c.kind,"priority":c.priority,"passed":pass,"at":at,"available_length":available,"nearest_part":near,"locked":locked,"shortfall":deficit.max(0.),"minimum_margin":c.margin-deficit,"requested_length":length(sub(c.end,c.start)),"intervals":intervals,"adjust":c.adjust}));
    }
    let moves: Vec<_> = field
        .parts
        .iter()
        .zip(original.parts)
        .filter(|(a, b)| a.offset != b.offset)
        .map(|(a, b)| json!({"id":a.id,"delta":sub(a.offset,b.offset)}))
        .collect();
    Ok((
        field,
        json!({"feasible":ok,"constraints":constraints,"moves":moves}),
    ))
}

pub(super) fn section(field: &Field, a: P, b: P, count: usize) -> Vec<Value> {
    let mut inside = field.value(a) <= 0.;
    let mut start = a;
    let mut segments = Vec::new();
    for i in 1..=count {
        let p = lerp(a, b, i as f64 / count as f64);
        if (field.value(p) <= 0.) != inside {
            let mut lo = lerp(a, b, (i - 1) as f64 / count as f64);
            let mut hi = p;
            for _ in 0..18 {
                let mid = lerp(lo, hi, 0.5);
                if (field.value(mid) <= 0.) == inside {
                    lo = mid
                } else {
                    hi = mid
                }
            }
            segments.push(
                json!({"solid":inside,"start":start,"end":hi,"length":length(sub(hi,start))}),
            );
            start = hi;
            inside = !inside;
        }
    }
    segments.push(json!({"solid":inside,"start":start,"end":b,"length":length(sub(b,start))}));
    for s in &mut segments {
        let point: P = serde_json::from_value(s["end"].clone()).unwrap();
        let near = field
            .parts
            .iter()
            .min_by(|a, b| a.distance(point).abs().total_cmp(&b.distance(point).abs()));
        if length(sub(point, b)) > field.span() * 1e-7 {
            s["boundary_part"] = json!(near.map(|p| &p.id));
            s["normal"] = json!(field.normal(point));
        }
    }
    segments
}
