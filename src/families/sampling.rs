use crate::{Document, geometry::*};
use serde_json::{Value, json};

type Point = [f64; 3];
type Grid = Vec<Vec<Point>>;

// Use one parameter sequence per direction so all sections keep correspondence.
fn distribute(lines: &Grid, count: usize, adaptive: bool, closed: bool) -> Vec<f64> {
    let spans = lines[0].len() - 1;
    let mut cumulative = vec![0.];
    for i in 0..spans {
        let mut weight = 0.;
        for line in lines {
            let edge = sub(line[i + 1], line[i]);
            let size = length(edge);
            let mut turn = 0.;
            for k in [
                i.checked_sub(1).or(closed.then_some(spans - 1)),
                (i + 1 < spans).then_some(i + 1).or(closed.then_some(0)),
            ]
            .into_iter()
            .flatten()
            {
                let other = sub(line[k + 1], line[k]);
                turn += 1. - (dot(edge, other) / (size * length(other)).max(1e-20)).clamp(-1., 1.);
            }
            weight += size * (1. + turn.sqrt());
        }
        let step = if adaptive { weight.max(1e-12) } else { 1. };
        cumulative.push(cumulative[i] + step);
    }
    (0..=count)
        .map(|i| {
            let target = cumulative[spans] * i as f64 / count as f64;
            let k = cumulative.partition_point(|v| *v < target).clamp(1, spans);
            (k - 1) as f64
                + ((target - cumulative[k - 1]) / (cumulative[k] - cumulative[k - 1])).clamp(0., 1.)
        })
        .collect()
}

fn resample(grid: &Grid, rows: usize, cols: usize, adaptive: bool, closed: bool) -> Grid {
    let columns: Grid = (0..grid[0].len())
        .map(|i| grid.iter().map(|row| row[i]).collect())
        .collect();
    let u = distribute(grid, cols, adaptive, closed);
    let v = distribute(&columns, rows, adaptive, false);
    v.into_iter()
        .map(|y| {
            let i = (y as usize).min(grid.len() - 2);
            u.iter()
                .map(|&x| {
                    let j = (x as usize).min(grid[0].len() - 2);
                    let at = |r: usize| lerp(grid[r][j], grid[r][j + 1], x - j as f64);
                    lerp(at(i), at(i + 1), y - i as f64)
                })
                .collect()
        })
        .collect()
}

fn deviation(source: &Grid, other: &Grid) -> f64 {
    let mut triangles = Vec::new();
    for rows in other.windows(2) {
        for (a, b) in rows[0].windows(2).zip(rows[1].windows(2)) {
            triangles.extend([[a[0], a[1], b[1]], [a[0], b[1], b[0]]]);
        }
    }
    let points: Vec<_> = source.iter().flatten().collect();
    points
        .iter()
        .step_by(points.len().div_ceil(256))
        .map(|&&p| {
            triangles
                .iter()
                .map(|&tri| length(sub(p, closest_triangle(p, tri))))
                .fold(f64::INFINITY, f64::min)
        })
        .fold(0., f64::max)
}

pub(super) fn compare(doc: &Document, request: &Value, sampling: &Value) -> Result<Value, String> {
    let mut grid: Grid = serde_json::from_value(request["sections"].clone())
        .map_err(|_| "only free XYZ sections may be resampled")?;
    let closed = request["closed"] == true;
    if closed {
        for row in &mut grid {
            row.push(row[0]);
        }
    }
    let rows = sampling["suggested"]["rows"]
        .as_u64()
        .ok_or("missing strip sampling")? as usize;
    let cols = sampling["suggested"]["columns"].as_u64().unwrap() as usize;
    let mut results = Vec::new();
    for adaptive in [false, true] {
        let mut other = resample(&grid, rows, cols, adaptive, closed);
        let error = deviation(&grid, &other).max(deviation(&other, &grid));
        if closed {
            for row in &mut other {
                row.pop();
            }
        }
        let mut q = request.clone();
        q["sections"] = json!(other);
        q["preview"] = json!(true);
        let mut scratch = Document {
            mesh: doc.mesh.clone(),
            revision: doc.revision,
            ..Document::empty()
        };
        let mut item = json!({"rows":rows,"columns":cols,"spacing":if adaptive{"curvature"}else{"uniform_parameter"},
            "max_sample_drift":error,"basis":"Bidirectional vertex to triangulated strip, up to 256 samples each way. Interpolated from input points."});
        match super::execute_action(&mut scratch, q) {
            Ok(candidate) => {
                item["quality"] = candidate["geometry"]["after"].clone();
                item["apply"] = candidate["apply"].clone();
            }
            Err(reason) => item["rejected"] = json!(reason),
        }
        results.push(item);
    }
    Ok(json!(results))
}
