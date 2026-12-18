use super::*;

/// Resolve inputs in declaration order. Derived rows share the same anchor table as explicit paths.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Curve {
    id: String,
    shape: Shape,
    #[serde(default)]
    shift: P,
    #[serde(default)]
    profile: Vec<(f64, P)>,
    sphere: Option<(P, f64)>,
}
#[derive(Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
enum Shape {
    Ellipse {
        center: P,
        u: P,
        v: P,
        count: usize,
        degrees: Option<[f64; 2]>,
    },
    Spline {
        points: Vec<P>,
        steps: usize,
        #[serde(default)]
        closed: bool,
    },
    Offset {
        source: String,
        center: Option<P>,
        scale: Option<P>,
        radius: Option<f64>,
    },
    Blend {
        a: String,
        b: String,
        t: f64,
    },
}

impl Curve {
    pub(super) fn generate(self, builder: &Builder) -> Result<(String, Vec<P>), String> {
        let points = &builder.cage.points;
        let (mut row, denom): (Vec<P>, usize) = match self.shape {
            Shape::Ellipse {
                center,
                u,
                v,
                count,
                degrees,
            } => {
                if !(3..=CAGE_POINT_LIMIT).contains(&count) || length(cross(u, v)) == 0. {
                    return Err(format!(
                        "{} needs independent axes and 3..{CAGE_POINT_LIMIT} samples",
                        self.id
                    ));
                }
                let n = if degrees.is_some() { count - 1 } else { count };
                let [a, b] = degrees.unwrap_or([0., 360.]);
                if a == b || (a - b).abs() > 360. || degrees.is_some() && (a - b).abs() == 360. {
                    return Err(
                        "use a nonzero arc under 360 degrees or omit degrees for a loop".into(),
                    );
                }
                let snap = |x: f64| if x.abs() < 1e-14 { 0. } else { x };
                (
                    (0..count)
                        .map(|i| {
                            let (s, c) = (a + (b - a) * i as f64 / n as f64).to_radians().sin_cos();
                            add(center, add(mul(u, snap(c)), mul(v, snap(s))))
                        })
                        .collect(),
                    n,
                )
            }
            Shape::Spline {
                points: p,
                steps,
                closed,
            } => {
                let n = p.len();
                if n < 2
                    || closed && n < 3
                    || steps == 0
                    || n.saturating_mul(steps) > CAGE_POINT_LIMIT
                {
                    return Err("invalid spline size or step count".into());
                }
                let spans = if closed { n } else { n - 1 };
                let mut samples = Vec::new();
                for i in 0..spans {
                    let prev = if closed {
                        (i + n - 1) % n
                    } else {
                        i.saturating_sub(1)
                    };
                    let next = if closed {
                        (i + 2) % n
                    } else {
                        (i + 2).min(n - 1)
                    };
                    for j in 0..steps {
                        samples.push(crate::sweep::cubic_point(
                            p[prev],
                            p[i],
                            p[(i + 1) % n],
                            p[next],
                            j as f64 / steps as f64,
                        ));
                    }
                }
                if !closed {
                    samples.push(p[n - 1])
                }
                (samples, spans * steps)
            }
            Shape::Offset {
                source,
                center,
                scale,
                radius,
            } => {
                let ids = builder.arc(&source)?;
                let pivot = center.unwrap_or_else(|| {
                    mul(
                        ids.iter().fold([0.; 3], |s, &i| add(s, points[i])),
                        1. / ids.len() as f64,
                    )
                });
                let scale = scale.unwrap_or([1.; 3]);
                let row = ids
                    .iter()
                    .map(|&i| {
                        let delta = sub(points[i], pivot);
                        let mut p =
                            std::array::from_fn(|k| points[i][k] + (scale[k] - 1.) * delta[k]);
                        if let Some(r) = radius {
                            if length(delta) == 0. {
                                return Err("undefined radial offset at pivot");
                            }
                            p = add(p, mul(unit(delta), r));
                        }
                        Ok(p)
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                (row, ids.len() - 1)
            }
            Shape::Blend { a, b, t } => {
                let left = builder.arc(&a)?;
                let right = builder.arc(&b)?;
                if left.len() != right.len() || !(0.0..=1.0).contains(&t) {
                    return Err("blend needs equal path lengths and t in 0..1".into());
                }
                (
                    left.iter()
                        .zip(right)
                        .map(|(&i, j)| lerp(points[i], points[j], t))
                        .collect(),
                    left.len() - 1,
                )
            }
        };
        if self.profile.iter().any(|(t, _)| !(0.0..=1.0).contains(t))
            || self.profile.windows(2).any(|w| w[0].0 >= w[1].0)
        {
            return Err("profile keys must increase within 0..1".into());
        }
        for (i, p) in row.iter_mut().enumerate() {
            *p = add(*p, self.shift);
            if !self.profile.is_empty() {
                let t = i as f64 / denom as f64;
                let j = self.profile.partition_point(|(key, _)| *key < t);
                let (a, x) = self.profile[j.saturating_sub(1)];
                let (b, y) = self.profile[j.min(self.profile.len() - 1)];
                *p = add(
                    *p,
                    if a == b {
                        x
                    } else {
                        lerp(x, y, (t - a) / (b - a))
                    },
                );
            }
            if let Some((center, radius)) = self.sphere {
                let delta = sub(*p, center);
                if radius <= 0. || length(delta) == 0. {
                    return Err("invalid sphere radius or projection from center".into());
                }
                *p = add(center, mul(unit(delta), radius));
            }
        }
        Ok((self.id, row))
    }
}

impl Builder {
    // Keep the host seam fixed. Minimize total squared travel over both windings and all phases.
    pub(super) fn align_rim(&self, host: &Row, rim: &mut Row) -> Result<(), String> {
        let n = rim.len();
        if host.len() != n || n > 1024 {
            return Err("align requires equal rims up to 1024 samples".into());
        }
        let mut best = (f64::INFINITY, false, 0);
        for reverse in [false, true] {
            for shift in 0..n {
                let cost = host
                    .iter()
                    .enumerate()
                    .map(|(i, &a)| {
                        let j = (i + shift) % n;
                        let b = rim[if reverse { n - 1 - j } else { j }];
                        let d = sub(self.cage.points[a], self.cage.points[b]);
                        dot(d, d)
                    })
                    .sum::<f64>();
                if cost < best.0 {
                    best = (cost, reverse, shift)
                }
            }
        }
        if best.1 {
            rim.reverse()
        }
        rim.rotate_left(best.2);
        Ok(())
    }
}
