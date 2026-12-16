use super::*;

// Rotate the shared diagonal of two quads only when both new faces
// remain oriented and the valence error decreases.
fn rotate(cage: &mut Cage) -> usize {
    let mut changed = 0;
    let mut directed = BTreeMap::new();
    let graph = cage.neighbors();
    let mut used = BTreeSet::new();
    for (id, q) in cage.quads.iter().enumerate() {
        for j in 0..4 {
            directed.insert((q[j], q[(j + 1) % 4]), (id, j));
        }
    }
    for (&(a, b), &(id, j)) in &directed {
        if a >= b || graph[a].len() < 4 || graph[b].len() < 4 {
            continue;
        }
        let Some(&(other, k)) = directed.get(&(b, a)) else {
            continue;
        };
        let p = cage.quads[id];
        let q = cage.quads[other];
        let loop_ids = [
            a,
            q[(k + 2) % 4],
            q[(k + 3) % 4],
            b,
            p[(j + 2) % 4],
            p[(j + 3) % 4],
        ];
        if loop_ids.iter().any(|x| used.contains(x)) {
            continue;
        }
        if loop_ids.iter().collect::<BTreeSet<_>>().len() != 6 {
            continue;
        }
        let points = loop_ids.map(|i| cage.points[i]);
        let mut normal = [0.; 3];
        for i in 0..6 {
            normal = add(
                normal,
                cross(
                    sub(points[i], points[0]),
                    sub(points[(i + 1) % 6], points[0]),
                ),
            );
        }
        let n = unit(normal);
        for t in 1..=2 {
            let (s, e) = (loop_ids[t], loop_ids[t + 3]);
            if graph[s].contains(&e)
                || graph[s].len() + graph[e].len() + 2 >= graph[a].len() + graph[b].len()
            {
                continue;
            }
            if length(sub(points[t], points[t + 3])) > length(sub(points[0], points[3])) * 1.55 {
                continue;
            }
            let oriented = |offset: usize| {
                (0..4).all(|j| {
                    let v = |i: usize| points[(offset + i % 4) % 6];
                    let u = unit(sub(v(j + 1), v(j)));
                    let w = unit(sub(v(j + 2), v(j + 1)));
                    dot(cross(u, w), n) > 0.1
                })
            };
            if !oriented(t) || !oriented(t + 3) {
                continue;
            }
            cage.quads[id] = std::array::from_fn(|i| loop_ids[(t + i) % 6]);
            cage.quads[other] = std::array::from_fn(|i| loop_ids[(t + 3 + i) % 6]);
            used.extend(loop_ids);
            changed += 1;
            break;
        }
    }
    changed
}

fn fair(cage: &mut Cage, f: &Field, spacing: f64) {
    let graph = cage.neighbors();
    for _ in 0..4 {
        let old = cage.points.clone();
        for (i, p) in cage.points.iter_mut().enumerate() {
            let mean = mul(
                graph[i].iter().fold([0.; 3], |s, &j| add(s, old[j])),
                1. / graph[i].len() as f64,
            );
            let normal = f.normal(*p);
            let delta = sub(mean, *p);
            let tangent = sub(delta, mul(normal, dot(delta, normal)));
            let q = add(*p, mul(tangent, 0.5));
            *p = lerp(q, f.project(q, spacing * 0.15), 0.52);
        }
    }
}

fn grid(field: &Field, spacing: f64, density: &[Density]) -> Result<[Vec<f64>; 3], String> {
    let mut axes: [Vec<f64>; 3] = Default::default();
    for (i, axis) in axes.iter_mut().enumerate() {
        let (lo, hi) = (field.bounds[0][i], field.bounds[1][i]);
        let mut p = lo;
        while p < hi {
            if axis.len() >= 192 {
                return Err("more than 192 cells per axis, increase spacing".into());
            }
            axis.push(p);
            let mut step = spacing;
            for d in density {
                let t = (1. - (d.center[i] - p).abs() / d.radius).clamp(0., 1.);
                step = step.min(spacing / (1. + t * (d.factor - 1.)));
            }
            p += step;
        }
        if hi - axis[axis.len() - 1] < spacing * 0.25 && axis.len() > 1 {
            axis.pop();
        }
        axis.push(hi);
    }
    if axes.iter().map(Vec::len).product::<usize>() > 1_500_000 {
        return Err("structural grid exceeds 1.5M samples".into());
    }
    Ok(axes)
}

#[derive(Deserialize)]
struct Density {
    center: P,
    radius: f64,
    factor: f64,
}

pub(super) fn build(f: &Field, options: &Value, spacing: f64) -> Result<Cage, String> {
    let density: Vec<Density> =
        serde_json::from_value(options.get("density").cloned().unwrap_or(json!([])))
            .map_err(|e| e.to_string())?;
    if density.len() > 32
        || density
            .iter()
            .any(|d| d.radius <= 0. || !(1.0..=5.).contains(&d.factor))
    {
        return Err("density needs positive radius and factor 1..5".into());
    }
    let axes = grid(f, spacing, &density)?;
    let [nx, ny, nz] = axes.each_ref().map(Vec::len);
    let strides = [1, nx, nx * ny];
    let xy = nx * ny;
    let point = |i: usize| [axes[0][i % nx], axes[1][i / nx % ny], axes[2][i / xy]];
    let mut values = Vec::with_capacity(xy * nz);
    for i in 0..xy * nz {
        let v = f.value(point(i));
        if !v.is_finite() {
            return Err("invalid structural sample".into());
        }
        let boundary = i % nx == 0
            || i % nx == nx - 1
            || i / nx % ny == 0
            || i / nx % ny == ny - 1
            || i / xy == 0
            || i / xy == nz - 1;
        if boundary && v <= 0. {
            return Err(format!("expand bounds near {:?}", point(i)));
        }
        values.push(v);
    }
    // A checkerboard face sends four quads through one dual edge. Split the
    // ambiguity on the sampled grid only, leaving the reference field intact.
    let mut resolved = Vec::new();
    for pass in 0..12 {
        let mut changed = false;
        for z in 0..nz - 1 {
            for y in 0..ny - 1 {
                for x in 0..nx - 1 {
                    let i = x + nx * y + xy * z;
                    for k in 0..3 {
                        let u = strides[(k + 1) % 3];
                        let v = strides[(k + 2) % 3];
                        let corners = [i, i + u, i + u + v, i + v];
                        let signs = corners.map(|j| values[j] < 0.);
                        if signs[0] == signs[1] || signs[0] != signs[2] || signs[1] != signs[3] {
                            continue;
                        }
                        let j = corners
                            .into_iter()
                            .filter(|&j| pass == 0 || values[j] < 0.)
                            .min_by(|&a, &b| values[a].abs().total_cmp(&values[b].abs()))
                            .unwrap();
                        let magnitude = values[j].abs().max(spacing * 0.1);
                        values[j] = if values[j] < 0. {
                            magnitude
                        } else {
                            -magnitude
                        };
                        resolved.push(point(j));
                        changed = true;
                    }
                    let corners = [
                        i,
                        i + 1,
                        i + nx,
                        i + nx + 1,
                        i + xy,
                        i + xy + 1,
                        i + xy + nx,
                        i + xy + nx + 1,
                    ];
                    let mask = corners
                        .iter()
                        .enumerate()
                        .fold(0u8, |mask, (k, &j)| mask | ((values[j] < 0.) as u8) << k);
                    if matches!(mask, 129 | 66 | 36 | 24 | 126 | 189 | 219 | 231) {
                        let inside = mask.count_ones() == 2;
                        let j = corners
                            .into_iter()
                            .filter(|&j| (values[j] < 0.) == inside)
                            .min_by(|&a, &b| values[a].abs().total_cmp(&values[b].abs()))
                            .unwrap();
                        if inside
                            || (j % nx > 0
                                && j % nx < nx - 1
                                && j / nx % ny > 0
                                && j / nx % ny < ny - 1
                                && j / xy > 0
                                && j / xy < nz - 1)
                        {
                            values[j] = if inside {
                                spacing * 0.1
                            } else {
                                -spacing * 0.1
                            };
                            resolved.push(point(j));
                            changed = true;
                        }
                    }
                }
            }
        }
        if !changed {
            break;
        }
    }
    let mut cage = Cage::default();
    let mut cells = vec![usize::MAX; values.len()];
    let mut boxes = Vec::new();
    for z in 0..nz - 1 {
        for y in 0..ny - 1 {
            for x in 0..nx - 1 {
                let i = x + nx * y + xy * z;
                let mut sum = [0.; 3];
                let mut count = 0;
                for k in 0..3 {
                    let u = strides[(k + 1) % 3];
                    let v = strides[(k + 2) % 3];
                    for a in [i, i + u, i + v, i + u + v] {
                        let b = a + strides[k];
                        if (values[a] < 0.) == (values[b] < 0.) {
                            continue;
                        }
                        let t = values[a] / (values[a] - values[b]);
                        sum = add(sum, lerp(point(a), point(b), t));
                        count += 1;
                    }
                }
                if count == 0 {
                    continue;
                }
                if cage.points.len() >= 16000 {
                    return Err("more than 16000 surface cells, increase spacing".into());
                }
                cells[i] = cage.points.len();
                let center = lerp(point(i), point(i + 1 + nx + xy), 0.5);
                let p = lerp(mul(sum, 1. / count as f64), center, 0.18);
                cage.points.push(p);
                boxes.push((point(i), point(i + 1 + nx + xy)));
                for k in 0..3 {
                    if (values[i] < 0.) == (values[i + strides[k]] < 0.) {
                        continue;
                    }
                    let u = strides[(k + 1) % 3];
                    let v = strides[(k + 2) % 3];
                    let mut quad = [cells[i], cells[i - u], cells[i - u - v], cells[i - v]];
                    if values[i] >= 0. {
                        quad.reverse()
                    }
                    cage.quads.push(quad);
                }
            }
        }
    }
    if cage.points.is_empty() {
        return Err("empty reference, reduce spacing or check bounds".into());
    }
    let neighbors = cage.neighbors();
    for pass in 0..4 {
        let old = cage.points.clone();
        for (i, p) in cage.points.iter_mut().enumerate() {
            let (a, b) = boxes[i];
            let mean = mul(
                neighbors[i].iter().fold([0.; 3], |s, &j| add(s, old[j])),
                1. / neighbors[i].len() as f64,
            );
            let q = lerp(*p, mean, 0.45);
            let q = if pass == 3 {
                lerp(q, f.project(q, spacing * 0.25), 0.55)
            } else {
                q
            };
            *p = std::array::from_fn(|k| {
                q[k].clamp(a[k] * 0.9 + b[k] * 0.1, b[k] * 0.9 + a[k] * 0.1)
            });
        }
    }
    let mut rotations = 0;
    if options.get("redistribute").map_or(Ok(false), |v| {
        v.as_bool().ok_or("expected redistribute boolean")
    })? {
        for _ in 0..4 {
            let changes = rotate(&mut cage);
            rotations += changes;
            fair(&mut cage, f, spacing);
            if changes == 0 {
                break;
            }
        }
    }
    cage.info = json!({"grid":[nx,ny,nz],"method":"cells","ambiguous_samples":resolved,"rotations":rotations});
    Ok(cage)
}
