//! Measurements on the actual triangulated cage and an optional disposable subdivision.
use crate::{
    Mesh,
    diagnostics::{Triangle, triangles},
    geometry::*,
    normals, subdivision, vector,
};
use serde_json::{Value, json};

type Point = [f64; 3];

fn hits(surface: &[Triangle], a: Point, b: Point) -> Vec<(f64, Point, Point)> {
    let mut found = Vec::new();
    for triangle in surface {
        let [p, q, r] = triangle.points;
        if let Some(hit) = segment_triangle(a, b, triangle.points, 1e-10) {
            let normal = normals::unit(cross(sub(q, p), sub(r, p)));
            found.push((length(sub(hit, a)), hit, normal));
        }
    }
    found.sort_by(|x, y| x.0.total_cmp(&y.0));
    let epsilon = length(sub(b, a)) * 1e-8;
    found.dedup_by(|x, y| (x.0 - y.0).abs() <= epsilon);
    found
}

fn measure_ray(surface: &[Triangle], r: &Value) -> Result<Value, String> {
    let start = vector(&r["start"])?;
    let end = vector(&r["end"])?;
    let span = length(sub(end, start));
    if span <= 1e-12 {
        return Err("constraint segment needs distinct endpoints".into());
    }
    let found = hits(surface, start, end);
    let positions: Vec<_> = found.iter().map(|v| v.1).collect();
    let mut result = json!({"start":start,"end":end,"hits":positions,"passed":false});
    let flush = r["kind"] == "flush";
    let expected = if flush {
        1
    } else if r["kind"] == "return" {
        3
    } else {
        return Err("ray kind must be flush or return".into());
    };
    if found.len() != expected {
        result["reason"] = json!(if found.len() < expected {
            "missing layer"
        } else {
            "ambiguous layers"
        });
        return Ok(result);
    }
    if flush {
        let target = vector(&r["target"])?;
        let limit = r["tolerance"]
            .as_f64()
            .filter(|v| *v >= 0.)
            .ok_or("need nonnegative flush tolerance")?;
        let error = length(sub(found[0].1, target));
        result["deviation"] = json!(error);
        result["violation"] = json!((error - limit).max(0.));
        result["passed"] = json!(error <= limit);
        return Ok(result);
    }

    let gap = r["min_gap"]
        .as_f64()
        .filter(|v| *v >= 0.)
        .ok_or("need nonnegative min_gap")?;
    let [lo, hi]: [f64; 2] =
        serde_json::from_value(r["thickness"].clone()).map_err(|_| "thickness needs [min,max]")?;
    if lo < 0. || hi < lo {
        return Err("invalid thickness range".into());
    }
    let (_, point, mut normal) = found[1];
    if dot(normal, sub(end, start)) < 0. {
        normal = mul(normal, -1.);
    }
    let distance = |dir: f64| {
        hits(surface, point, add(point, mul(normal, dir * span)))
            .into_iter()
            .find(|v| v.0 > span * 1e-8)
            .map(|v| v.0)
    };
    result["projected_gap"] = json!(found[1].0 - found[0].0);
    result["projected_thickness"] = json!(found[2].0 - found[1].0);
    result["normal"] = json!(normal);
    let (Some(clearance), Some(thickness)) = (distance(-1.), distance(1.)) else {
        result["reason"] = json!("normal missed opposing surface");
        return Ok(result);
    };
    let violation = (gap - clearance)
        .max(lo - thickness)
        .max(thickness - hi)
        .max(0.);
    result["normal_gap"] = json!(clearance);
    result["normal_thickness"] = json!(thickness);
    result["violation"] = json!(violation);
    result["passed"] = json!(violation <= 1e-10 * span);
    Ok(result)
}

pub(crate) fn sphere(value: &Value) -> Result<(Point, f64), String> {
    let radius = value["radius"]
        .as_f64()
        .filter(|v| *v > 0.)
        .ok_or("positive sphere radius required")?;
    Ok((vector(&value["center"])?, radius))
}

fn measure(mesh: &Mesh, id: u64, q: &Value) -> Result<Value, String> {
    let object = mesh.objects.get(&id).ok_or("unknown constraint object")?;
    let faces = mesh
        .faces
        .iter()
        .filter_map(|(&id, f)| object.vertices.contains(&f[0]).then_some(id))
        .collect();
    let surface = triangles(mesh, &faces)?;
    if surface.is_empty() {
        return Err("constraints need a surfaced object".into());
    }
    let mut result = json!({"passed":true});
    if let Some(value) = q.get("sphere") {
        let (center, radius) = sphere(value)?;
        let (clearance, face, point) = surface
            .iter()
            .map(|triangle| {
                let point = closest_triangle(center, triangle.points);
                (length(sub(point, center)) - radius, triangle.face, point)
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .unwrap();
        result["sphere"] = json!({"clearance":clearance,"face":face,"point":point});
        result["passed"] = json!(clearance >= 0.);
    }
    if let Some(rays) = q.get("rays") {
        let rays = rays
            .as_array()
            .filter(|v| !v.is_empty() && v.len() <= 4096)
            .ok_or("provide 1..4096 rays")?;
        if surface.len() * rays.len() > 20_000_000 {
            return Err("reduce constraint sample count".into());
        }
        let samples = rays
            .iter()
            .map(|r| measure_ray(&surface, r))
            .collect::<Result<Vec<_>, _>>()?;
        let failed: Vec<_> = samples
            .iter()
            .enumerate()
            .filter_map(|(i, v)| (v["passed"] != true).then_some(i))
            .collect();
        let worst = failed.iter().max_by(|&&a, &&b| {
            samples[a]["violation"]
                .as_f64()
                .unwrap_or(f64::MAX)
                .total_cmp(&samples[b]["violation"].as_f64().unwrap_or(f64::MAX))
        });
        result["rays"] = json!({"samples":samples,"failed":failed,"worst_index":worst,"passed_count":samples.len()-failed.len(),"count":samples.len()});
        if !failed.is_empty() {
            result["passed"] = json!(false);
        }
    }
    Ok(result)
}

pub(crate) fn inspect(mesh: &Mesh, object: &Value, q: &Value) -> Result<Value, String> {
    let id = object.as_u64().ok_or("constraints require object")?;
    if q.get("subdivide").is_some_and(|v| !v.is_boolean()) {
        return Err("subdivide must be boolean".into());
    }
    if q.get("sphere").is_none() && q.get("rays").is_none() {
        return Err("constraints require sphere or rays".into());
    }
    let cage = measure(mesh, id, q)?;
    let mut report = json!({"scope":"whole object","passed":cage["passed"],"cage":cage});
    if q["subdivide"] == true {
        let mut copy = mesh.clone();
        let next = subdivision::generate(
            &mut copy,
            &json!({"source":id,"levels":1,"name":"Constraint review"}),
        )?;
        let refined = measure(&copy, next["object"].as_u64().unwrap(), q)?;
        if refined["passed"] != true {
            report["passed"] = json!(false);
        }
        report["subdivision"] = refined;
    }
    Ok(report)
}
