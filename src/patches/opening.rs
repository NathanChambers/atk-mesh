use super::PatchLayout;
use crate::{
    Mesh,
    geometry::{add, closest_segments, cross, dot, length, mul, sub},
};
use serde_json::Value;
type Point = [f64; 3];

fn check(points: &[Point], center: Point, n: Point) -> Result<(), String> {
    let mut angle = 0.;
    for (a, b) in points.iter().zip(points.iter().cycle().skip(1)) {
        let u = sub(*a, center);
        let v = sub(*b, center);
        let turn = dot(cross(u, v), n);
        if turn <= 0. {
            return Err("loops must be visible radially from the inner guide centre".into());
        }
        angle += turn.atan2(dot(u, v) - dot(u, n) * dot(v, n));
    }
    if (angle - std::f64::consts::TAU).abs() > 1e-6 {
        return Err("loop must wind once".into());
    }
    Ok(())
}

// Project for correspondence while retaining the actual guide depth.
fn sample(path: &[Point], center: Point, n: Point, ray: Point) -> Result<(f64, Point), String> {
    let plane = cross(n, ray);
    for (a, b) in path.iter().zip(path.iter().cycle().skip(1)) {
        let start = dot(sub(*a, center), plane);
        let end = dot(sub(*b, center), plane);
        if start <= 0. && end > 0. {
            let point = add(*a, mul(sub(*b, *a), -start / (end - start)));
            let radius = dot(cross(n, sub(point, center)), plane) / dot(plane, plane);
            return Ok((radius, point));
        }
    }
    Err("guide misses radial sample".into())
}

fn deviation(path: &[Point], ring: &[Point]) -> (f64, Point) {
    let mut worst = (0., path[0]);
    for point in path {
        let mut distance = f64::INFINITY;
        for (a, b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
            let (nearest, _) = closest_segments(*a, *b, *point, *point);
            distance = distance.min(length(sub(*point, nearest)));
        }
        if distance > worst.0 {
            worst = (distance, *point);
        }
    }
    worst
}

pub(super) fn layout(mesh: &Mesh, boundary: &[u64], input: &Value, sampling: &str) -> Result<(PatchLayout, Value), String> {
    let landmarks = sampling == "landmarks";
    if !landmarks && sampling != "radial" {
        return Err("opening guide_sampling must be radial or landmarks".into());
    }
    let names: Vec<String> =
        serde_json::from_value(input.clone()).map_err(|_| "opening_guides requires guide names")?;
    let count = boundary.len();
    if names.is_empty() {
        return Err("expected at least one opening guide".into());
    }
    if names.len() * count > 4096 {
        return Err("opening exceeds 4096 quads".into());
    }
    let outer: Vec<_> = boundary.iter().map(|v| mesh.vertices[v]).collect();
    let mut area = [0.; 3];
    for (a, b) in outer.iter().zip(outer.iter().cycle().skip(1)) {
        area = add(area, cross(sub(*a, outer[0]), sub(*b, outer[0])));
    }
    let magnitude = length(area);
    if magnitude <= 0. {
        return Err("degenerate opening boundary".into());
    }
    let n = mul(area, 1. / magnitude);
    let mut paths = Vec::new();
    let mut budget = 0;
    for name in &names {
        let guide = mesh
            .form_guides
            .get(name)
            .ok_or_else(|| format!("unknown guide {name}"))?;
        if !guide.closed {
            return Err(format!("guide {name} must be closed"));
        }
        if landmarks && guide.points.len() != count {
            return Err(format!("guide {name} needs one landmark per boundary vertex ({count})"));
        }
        let path = guide.samples();
        budget += path.len() * count;
        if budget > 32_000_000 {
            return Err("reduce opening guide resolution".into());
        }
        paths.push(path);
    }
    let inner = paths.last().unwrap();
    // Integrate along the rim so subdividing a straight span cannot bias the rays.
    let mut moment = [0.; 3];
    let mut perimeter = 0.;
    for (a, b) in inner.iter().zip(inner.iter().cycle().skip(1)) {
        let span = length(sub(*b, *a));
        moment = add(moment, mul(add(*a, *b), span * 0.5));
        perimeter += span;
    }
    if !perimeter.is_finite() || perimeter <= 0. {
        return Err("degenerate opening guide".into());
    }

    let center = mul(moment, 1. / perimeter);
    check(&outer, center, n)?;
    let mut radii = vec![1.; count];
    let mut points = Vec::new();
    let mut faces = Vec::new();
    let mut correspondence = Vec::new();
    for (name, mut path) in names.iter().zip(paths) {
        let reversed = dot(cross(sub(path[0], center), sub(path[1], center)), n) < 0.;
        if reversed && landmarks {
            return Err(format!("guide {name} landmarks must follow the boundary winding"));
        }
        if reversed {
            path.reverse();
        }
        check(&path, center, n).map_err(|why| format!("guide {name}: {why}"))?;
        let start = points.len();
        for (i, p) in outer.iter().enumerate() {
            let (radius, point) = sample(&path, center, n, sub(*p, center))?;
            if !(radius > 0. && radius < radii[i]) {
                return Err(format!("guide {name} conflicts at boundary vertex {}. Opening guides must fit inside one another, outermost first", boundary[i]));
            }
            radii[i] = radius;
            points.push(if landmarks { mesh.form_guides[name].points[i] } else { point });
            let a = start + i;
            let b = start + (i + 1) % count;
            faces.push(vec![a, b, b + count, a + count]);
        }
        let ring = &points[start..];
        if landmarks {
            let previous = if start == 0 { &outer[..] } else { &points[start-count..start] };
            for i in 0..count {
                let j = (i + 1) % count;
                let quad = [previous[i], previous[j], ring[j], ring[i]];
                for k in 0..4 {
                    let a = sub(quad[(k+1)%4], quad[k]);
                    let b = sub(quad[(k+2)%4], quad[(k+1)%4]);
                    if dot(cross(a, b), n) <= 0. {
                        return Err(format!("guide {name} turns back at boundary vertex {}. Align landmark starts or use radial sampling", boundary[i]));
                    }
                }
            }
        }
        let (error, location) = deviation(&path, ring);
        let scale = path.iter().map(|p| length(sub(*p, center))).fold(0., f64::max);
        let mut row = serde_json::json!({"guide":name,"reversed":reversed,"max_sample_deviation":error,"worst_sample":location});
        if error > 0.05 * scale {
            row["warning"] = Value::from("Guide detail missed. Refine the perimeter or align one control per boundary vertex and use guide_sampling: landmarks.");
        }
        correspondence.push(row);
    }
    let report = serde_json::json!({"sampling":sampling,"center":center,"segments":count,"rows":correspondence});
    Ok(((points, faces), report))
}
