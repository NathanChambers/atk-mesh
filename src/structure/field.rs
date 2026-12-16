use super::*;
use crate::geometry::{closest_triangle, cross, dot};

#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Part {
    pub id: String,
    pub kind: String,
    #[serde(default)]
    pub center: P,
    #[serde(default)]
    pub radii: P,
    #[serde(default)]
    pub radius: f64,
    #[serde(default)]
    pub blend: f64,
    #[serde(default)]
    pub thickness: f64,
    #[serde(default)]
    pub path: Vec<P>,
    #[serde(default)]
    pub widths: Vec<f64>,
    #[serde(default)]
    pub rows: Vec<Vec<P>>,
    #[serde(default)]
    pub guide: Option<String>,
    #[serde(default)]
    pub closed: bool,
    #[serde(default)]
    pub subtract: bool,
    #[serde(default)]
    pub locked: bool,
    #[serde(default)]
    pub offset: P,
}

fn smooth(a: f64, b: f64, k: f64) -> f64 {
    if k <= 0. {
        return a.min(b);
    }
    let overlap = (k - (a - b).abs()).max(0.);
    a.min(b) - 0.25 * overlap * overlap / k
}

impl Part {
    pub fn validate(&self) -> Result<(), String> {
        if self.id.trim().is_empty() || self.id.len() > 96 || self.blend < 0. || self.radius < 0. {
            return Err("expected named part and nonnegative blend and radius".into());
        }
        let ok = match self.kind.as_str() {
            "volume" | "depression" | "box" => {
                self.radii.iter().all(|r| *r > 1e-10)
                    && (self.kind != "box" || self.radii.iter().all(|r| self.radius <= *r))
            }
            "ridge" | "roll" | "attachment" => {
                (2..=2048).contains(&self.path.len())
                    && (if self.widths.is_empty() {
                        self.radius > 0.
                    } else {
                        self.widths.len() == self.path.len() && self.widths.iter().all(|x| *x > 0.)
                    })
            }
            "sheet" | "fold" => {
                let n = self.rows.first().map_or(0, Vec::len);
                self.thickness > 0.
                    && n >= 2
                    && self.rows.len() >= 2
                    && n * self.rows.len() <= 2048
                    && self.rows.iter().all(|row| row.len() == n)
            }
            _ => return Err(format!("unknown structural primitive {}", self.kind)),
        };
        if !ok {
            return Err(format!("invalid dimensions or controls on {}", self.id));
        }
        Ok(())
    }

    pub fn cuts(&self) -> bool {
        self.subtract || self.kind == "depression"
    }

    pub fn distance(&self, p: P) -> f64 {
        let p = sub(p, self.offset);
        let delta = sub(p, self.center);
        match self.kind.as_str() {
            "box" => {
                let q: P = std::array::from_fn(|i| delta[i].abs() - self.radii[i] + self.radius);
                length(q.map(|v| v.max(0.))) + q[0].max(q[1]).max(q[2]).min(0.) - self.radius
            }
            "volume" | "depression" => {
                let q: P = std::array::from_fn(|i| delta[i] / self.radii[i]);
                let k = length(q);
                let gradient = length(std::array::from_fn(|i| q[i] / self.radii[i]));
                if gradient < 1e-12 {
                    return -self.radii.into_iter().fold(f64::INFINITY, f64::min);
                }
                k * (k - 1.) / gradient
            }
            "sheet" | "fold" => {
                let mut d = f64::INFINITY;
                for pair in self.rows.windows(2) {
                    let n = pair[0].len();
                    for i in 0..if self.closed { n } else { n - 1 } {
                        let j = (i + 1) % n;
                        let (a, b, c, e) = (pair[0][i], pair[0][j], pair[1][j], pair[1][i]);
                        for tri in [[a, b, c], [a, c, e]] {
                            d = d.min(length(sub(p, closest_triangle(p, tri))));
                        }
                    }
                }
                d - self.thickness * 0.5
            }
            _ => {
                let n = self.path.len();
                let radius = |i: usize| self.widths.get(i).map_or(self.radius, |w| *w * 0.5);
                let mut d = f64::INFINITY;
                for i in 0..if self.closed { n } else { n - 1 } {
                    let j = (i + 1) % n;
                    let v = sub(self.path[j], self.path[i]);
                    let t = (dot(sub(p, self.path[i]), v) / dot(v, v).max(1e-25)).clamp(0., 1.);
                    let r = radius(i) * (1. - t) + radius(j) * t;
                    d = d.min(length(sub(p, lerp(self.path[i], self.path[j], t))) - r);
                }
                d
            }
        }
    }
}

#[derive(Clone, Deserialize, Serialize)]
pub(crate) struct Field {
    pub(super) parts: Vec<Part>,
    pub bounds: [P; 2],
}

impl Field {
    pub fn validate(&self) -> Result<(), String> {
        if !(1..=128).contains(&self.parts.len()) || self.parts[0].cuts() {
            return Err("start with a positive part, maximum 128 parts".into());
        }
        if (0..3).any(|i| self.bounds[1][i] - self.bounds[0][i] <= 1e-8) {
            return Err("bounds must be increasing".into());
        }
        let mut ids = BTreeSet::new();
        for p in &self.parts {
            p.validate()?;
            if !ids.insert(&p.id) {
                return Err(format!("duplicate part {}", p.id));
            }
        }
        Ok(())
    }
    pub fn value(&self, p: P) -> f64 {
        let mut d = f64::INFINITY;
        for part in &self.parts {
            let b = part.distance(p);
            d = if part.cuts() {
                -smooth(-d, b, part.blend)
            } else {
                smooth(d, b, part.blend)
            };
        }
        d
    }
    pub fn span(&self) -> f64 {
        length(sub(self.bounds[1], self.bounds[0]))
    }
    pub fn normal(&self, p: P) -> P {
        let e = self.span() * 1e-6;
        unit(std::array::from_fn(|i| {
            let mut h = [0.; 3];
            h[i] = e;
            self.value(add(p, h)) - self.value(sub(p, h))
        }))
    }
    pub fn project(&self, mut p: P, limit: f64) -> P {
        let start = p;
        for _ in 0..6 {
            let d = self.value(p);
            if d.abs() < self.span() * 1e-7 {
                break;
            }
            p = sub(p, mul(self.normal(p), d));
            let delta = sub(p, start);
            if length(delta) > limit {
                return add(start, mul(unit(delta), limit));
            }
        }
        p
    }
    pub fn curvature(&self, p: P, h: f64) -> (P, [f64; 2]) {
        let n = self.normal(p);
        let axis = if n[0].abs() < 0.8 {
            [1., 0., 0.]
        } else {
            [0., 1., 0.]
        };
        let u = unit(cross(n, axis));
        let v = cross(n, u);
        let diff = |t| {
            mul(
                sub(
                    self.normal(add(p, mul(t, h))),
                    self.normal(sub(p, mul(t, h))),
                ),
                0.5 / h,
            )
        };
        let (a, b) = (diff(u), diff(v));
        let angle = 0.5 * (dot(a, v) + dot(b, u)).atan2(dot(a, u) - dot(b, v));
        let r = add(mul(u, angle.cos()), mul(v, angle.sin()));
        let s = cross(n, r);
        (r, [dot(diff(r), r), dot(diff(s), s)])
    }
}
