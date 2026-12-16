use super::*;

pub(super) fn error(field: &Field, points: &[P]) -> (f64, Value) {
    let mut worst = 0.;
    let mut at = None;
    let mut sum = 0.;
    for &p in points {
        let d = field.value(p).abs();
        sum += d * d;
        if d > worst {
            worst = d;
            at = Some(p);
        }
    }
    let rms = (sum / points.len() as f64).sqrt();
    (
        rms + 0.05 * worst,
        json!({"rms":rms,"maximum":worst,"at":at}),
    )
}

pub(super) fn fit(
    field: &Field,
    cage: &mut Cage,
    weights: &[f64],
    steps: u64,
    h: f64,
) -> Result<Value, String> {
    let mut refined = subdivision::refined_positions(&cage.points, &cage.quads)?;
    let (mut score, before) = error(field, &refined);
    let mut after = before.clone();
    let original = cage.points.clone();
    let mut accepted = 0;
    for _ in 0..steps {
        let mut candidate = cage.points.clone();
        for (i, p) in candidate.iter_mut().enumerate() {
            if weights[i] == 0. {
                continue;
            }
            let target = field.project(refined[i], h * 0.32);
            let delta = mul(sub(target, refined[i]), 0.65 * weights[i]);
            *p = add(*p, delta);
            let d = sub(*p, original[i]);
            if length(d) > h * 0.35 {
                *p = add(original[i], mul(unit(d), h * 0.35));
            }
        }
        let next = subdivision::refined_positions(&candidate, &cage.quads)?;
        let (cost, report) = error(field, &next);
        if cost >= score {
            break;
        }
        score = cost;
        after = report;
        refined = next;
        cage.points = candidate;
        accepted += 1;
    }
    let graph = cage.neighbors();
    let mut angles = Vec::new();
    for (i, &p) in cage
        .points
        .iter()
        .enumerate()
        .step_by((cage.points.len() / 512).max(1))
    {
        let (axis, k) = field.curvature(p, h * 0.25);
        if (k[0] - k[1]).abs() * h < 0.001 {
            continue;
        }
        let alignment = graph[i]
            .iter()
            .map(|&j| dot(axis, unit(sub(cage.points[j], p))).abs())
            .fold(0., f64::max);
        angles.push((alignment.min(1.).acos().to_degrees(), p));
    }
    angles.sort_by(|a, b| a.0.total_cmp(&b.0));
    Ok(
        json!({"subdivision_before":before,"subdivision_after":after,"accepted":accepted,"curvature_alignment_p95":angles.get(angles.len()*95/100),"worst_alignment":angles.last()}),
    )
}

#[derive(Deserialize)]
struct Slice {
    center: P,
    normal: P,
    up: P,
    width: f64,
}

fn svg(field: &Field, s: Slice, points: &[P]) -> Result<String, String> {
    use std::fmt::Write;
    let n = unit(s.normal);
    let right = unit(cross(s.up, n));
    if length(right) < 0.9 || s.width <= 0. {
        return Err("slice requires independent up and normal, positive width".into());
    }
    let up = cross(n, right);
    let step = s.width / 200.;
    let mut data = String::from(
        "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 600 600'><rect width='600' height='600' fill='#132431'/><path fill='#99ddcf' d='",
    );
    for j in 0..200 {
        let mut start = None;
        for i in 0..=200 {
            let p = add(
                s.center,
                add(
                    mul(right, (i as f64 - 99.5) * step),
                    mul(up, (99.5 - j as f64) * step),
                ),
            );
            if i < 200 && field.value(p) <= 0. {
                start.get_or_insert(i);
            } else if let Some(a) = start.take() {
                write!(data, "M{} {}h{}v3H{}z", 3 * a, 3 * j, 3 * (i - a), 3 * a).unwrap();
            }
        }
    }
    data.push_str("'/><g fill='#ffbc60' font-family='sans-serif' font-size='14'>");
    for (i, &p) in points.iter().enumerate() {
        let d = sub(p, s.center);
        if dot(d, n).abs() > step * 2. {
            continue;
        }
        let x = 300. + 3. * dot(d, right) / step;
        let y = 300. - 3. * dot(d, up) / step;
        write!(
            data,
            "<circle cx='{x}' cy='{y}' r='4'/><text x='{}' y='{y}'>P{i}</text>",
            x + 7.
        )
        .unwrap();
    }
    write!(data,"<path stroke='#ffbc60' stroke-width='3' d='M20 570h120'/><text x='20' y='555'>{:.5} units</text></g></svg>",s.width*0.2).unwrap();
    Ok(data)
}

fn render_reference(f: &Field, s: Slice, size: usize, points: &[P]) -> Result<Value, String> {
    let n = unit(s.normal);
    let u = unit(cross(s.up, n));
    let v = cross(n, u);
    if length(u) < 0.9 || s.width <= 0. {
        return Err("view needs independent up and normal, positive width".into());
    }
    let light = unit(add(n, sub(v, mul(u, 0.55))));
    let span = f.span();
    let middle = lerp(f.bounds[0], f.bounds[1], 0.5);
    let start = dot(sub(middle, s.center), n) + span * 0.51;
    let pixel = s.width / size as f64;
    let eps = pixel * 0.045;
    let mut image = vec![0u8; size * size * 3];
    let mut hits = 0;
    for (i, rgb) in image.chunks_exact_mut(3).enumerate() {
        let x = ((i % size) as f64 + 0.5) * pixel - s.width * 0.5;
        let y = s.width * 0.5 - ((i / size) as f64 + 0.5) * pixel;
        let a = add(s.center, add(mul(u, x), mul(v, y)));
        rgb.copy_from_slice(&[30, 40, 51]);
        let mut t = start;
        for _ in 0..144 {
            if t < start - span * 1.02 {
                break;
            }
            let p = add(a, mul(n, t));
            let distance = f.value(p);
            if distance > eps {
                t -= distance * 0.76;
                continue;
            }
            hits += 1;
            let normal = f.normal(p);
            let ambient = [0.01, 0.03, 0.07]
                .into_iter()
                .map(|step| {
                    let h = span * step;
                    (f.value(add(p, mul(normal, h))) / h).clamp(0., 1.)
                })
                .sum::<f64>()
                / 3.;
            let shade = (0.35 + 0.52 * dot(normal, light).max(0.) + 0.13 * dot(n, normal).max(0.))
                * (0.42 + 0.58 * ambient);
            rgb.copy_from_slice(&[210., 228., 235.].map(|c| (shade * c) as u8));
            break;
        }
    }
    let mut marks = Vec::new();
    for (id, &p) in points.iter().enumerate() {
        let d = sub(p, s.center);
        let x = ((s.width * 0.5 + dot(u, d)) / pixel).floor() as i64;
        let y = ((s.width * 0.5 - dot(v, d)) / pixel).floor() as i64;
        if x < 0 || y < 0 || x >= size as i64 || y >= size as i64 {
            continue;
        }
        marks.push(json!({"probe":id,"pixel":[x,y]}));
        for j in -4..=4 {
            for (a, b) in [(x + j, y), (x, y + j)] {
                if a >= 0 && b >= 0 && a < size as i64 && b < size as i64 {
                    let offset = 3 * (b as usize * size + a as usize);
                    image[offset..offset + 3].copy_from_slice(&[255, 137, 58]);
                }
            }
        }
    }
    let png = crate::render::encode_png(size, size, png::ColorType::Rgb, &image)?;
    Ok(json!({"png_base64":crate::base64::encode(&png),"hits":hits,"marks":marks,"size":size}))
}

pub(super) fn inspect(f: &Field, r: &Value) -> Result<Value, String> {
    let points: Vec<P> = serde_json::from_value(r.get("probes").cloned().unwrap_or(json!([])))
        .map_err(|_| "expected probes")?;
    let lines: Vec<[P; 2]> =
        serde_json::from_value(r.get("sections").cloned().unwrap_or(json!([])))
            .map_err(|_| "expected section endpoint pairs")?;
    if points.len() > 256 || lines.len() > 64 {
        return Err("limit to 256 probes and 64 sections".into());
    }
    let mut probes = Vec::new();
    for &p in &points {
        let q = f.project(p, f.span());
        let contacts: Vec<_> = f
            .parts
            .iter()
            .filter(|a| !a.cuts() && a.distance(p) <= 0.)
            .map(|a| &a.id)
            .collect();
        let (axis, k) = f.curvature(q, f.span() * 0.001);
        let mut layers: Vec<_> = f.parts.iter().map(|a| (a.distance(p), &a.id)).collect();
        layers.sort_by(|a, b| a.0.abs().total_cmp(&b.0.abs()));
        probes.push(json!({"point":p,"overlapping_solids":contacts,"value":f.value(p),"surface":q,"normal":f.normal(q),"principal_axis":axis,"curvature":k,"layers":layers}));
    }
    let sections: Vec<_> = lines
        .iter()
        .map(|&[a, b]| solve::section(f, a, b, 1024))
        .collect();
    let mut result = json!({"probes":probes,"sections":sections,"bounds":f.bounds});
    if let Some(view) = r.get("view") {
        let size = view.get("size").map_or(Ok(256), |v| {
            v.as_u64()
                .filter(|s| (32..=512).contains(s))
                .ok_or("size must be 32..512")
        })?;
        let options = serde_json::from_value(view.clone()).map_err(|e| format!("view: {e}"))?;
        result["view"] = render_reference(f, options, size as usize, &points)?;
    }
    if let Some(slice) = r.get("slice") {
        let options = serde_json::from_value(slice.clone()).map_err(|e| format!("slice: {e}"))?;
        result["svg"] = json!(svg(f, options, &points)?);
    }
    Ok(result)
}
