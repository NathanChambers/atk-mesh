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
    let items = input.as_array().ok_or("opening_guides requires names or curves")?;
    let count = boundary.len();
    if items.is_empty() {
        return Err("expected at least one opening guide".into());
    }
    if items.len() * count > 4096 {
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
    let mut rings = if items[0].is_object() {
        crate::structure::opening_curves(input, &outer)?
    } else {
        Vec::new()
    };
    let mut budget = 0;
    if rings.is_empty() {
        for item in items {
            let name = item.as_str().ok_or("expected guide name")?;
            let guide = mesh.form_guides.get(name).ok_or_else(|| format!("unknown guide {name}"))?;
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
            rings.push((name.to_owned(), path));
        }
    } else if landmarks && rings.iter().any(|(_, path)| path.len()!=count) {
        return Err("opening curves need one landmark per boundary vertex".into());
    } else if rings.iter().map(|(_,path)|path.len()).sum::<usize>() * count > 32_000_000 {
        return Err("reduce opening guide resolution".into());
    }
    let inner = &rings.last().unwrap().1;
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
    for (name, mut path) in rings {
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
            let wall = start > 0 && (radius - radii[i]).abs() <= 1e-10;
            if !(radius > 0. && (radius < radii[i] || wall)) {
                return Err(format!("guide {name} conflicts at boundary vertex {}. Opening guides must fit inside one another, outermost first", boundary[i]));
            }
            radii[i] = radius;
            points.push(if !landmarks {
                point
            } else if items[0].is_object() {
                path[i]
            } else {
                mesh.form_guides[&name].points[i]
            });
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
                    let turn = dot(cross(a, b), n);
                    let vertical = start > 0 && turn.abs() <= 1e-10 * length(a) * length(b)
                        && (dot(a,n).abs() > 0.99 * length(a) || dot(b,n).abs() > 0.99 * length(b));
                    if turn <= 0. && !vertical {
                        return Err(format!("guide {name} turns back at boundary vertex {}. Align landmark starts or use radial sampling", boundary[i]));
                    }
                }
            }
        }
        let (error, location) = deviation(&path, ring);
        let scale = path.iter().map(|p| length(sub(*p, center))).fold(0., f64::max);
        let mut row = serde_json::json!({"guide":name,"reversed":reversed,"max_sample_deviation":error,"worst_sample":location});
        let mut shortest = f64::INFINITY;
        let mut longest = 0.0_f64;
        let mut gap = 0;
        for i in 0..count {
            let span = length(sub(ring[(i + 1) % count], ring[i]));
            shortest = shortest.min(span);
            if span > longest {
                longest = span;
                gap = i;
            }
        }
        row["spacing"] = serde_json::json!({"min":shortest,"max":longest,"longest_edge_start":gap});
        if longest > 4. * shortest {
            row["spacing"]["advice"] = Value::from("Uneven rim sampling. Inspect the longest edge and adjacent surface in wire view. For unintended gaps, redistribute landmarks around the contour and preview the transition again.");
        }
        if error > 0.05 * scale {
            row["warning"] = Value::from("Guide detail missed. Refine the perimeter or align one control per boundary vertex and use guide_sampling: landmarks.");
        }
        correspondence.push(row);
    }
    let report = serde_json::json!({"sampling":sampling,"center":center,"segments":count,"rows":correspondence});
    Ok(((points, faces), report))
}
