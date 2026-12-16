use crate::{
    Mesh,
    diagnostics::{self, Triangle},
    geometry::*,
    normals::unit,
    regions,
    structure::Field,
};
use rstar::RTree;
use serde::Serialize;
use serde_json::{Value, json};
type P = [f64; 3];

#[derive(Serialize, Clone, Copy)]
pub(crate) struct Hit {
    pub point: P,
    pub normal: P,
    pub face: Option<u64>,
    pub distance: f64,
}

pub(crate) trait Surface {
    fn nearest(&self, p: P) -> Option<Hit>;
    fn crossings(&self, a: P, b: P, samples: usize) -> Vec<Hit>;
}

impl Surface for Field {
    fn nearest(&self, p: P) -> Option<Hit> {
        let q = self.project(p, self.span());
        (self.value(q).abs() < self.span() * 1e-5).then(|| Hit {
            point: q,
            normal: self.normal(q),
            face: None,
            distance: length(sub(p, q)),
        })
    }
    fn crossings(&self, a: P, b: P, samples: usize) -> Vec<Hit> {
        let mut result = Vec::new();
        let mut inside = self.value(a) <= 0.;
        let mut prev = a;
        for j in 1..=samples {
            let next = lerp(a, b, j as f64 / samples as f64);
            if (self.value(next) <= 0.) != inside {
                let (mut lo, mut hi) = (prev, next);
                for _ in 0..20 {
                    let m = lerp(lo, hi, 0.5);
                    if (self.value(m) <= 0.) == inside {
                        lo = m
                    } else {
                        hi = m
                    }
                }
                result.push(Hit {
                    point: hi,
                    normal: self.normal(hi),
                    face: None,
                    distance: length(sub(hi, a)),
                });
                inside = !inside;
            }
            prev = next;
        }
        result
    }
}

fn triangle_hit(t: &Triangle, p: P, origin: P) -> Hit {
    let [a, b, c] = t.points;
    Hit {
        point: p,
        normal: unit(cross(sub(b, a), sub(c, a))),
        face: (t.face != 0).then_some(t.face),
        distance: length(sub(p, origin)),
    }
}
impl Surface for RTree<Triangle> {
    fn nearest(&self, p: P) -> Option<Hit> {
        let t = self.nearest_neighbor(p)?;
        Some(triangle_hit(t, closest_triangle(p, t.points), p))
    }
    fn crossings(&self, a: P, b: P, _: usize) -> Vec<Hit> {
        let bounds = rstar::AABB::from_corners(a, b);
        let mut hits: Vec<_> = self
            .locate_in_envelope_intersecting(bounds)
            .filter_map(|t| segment_triangle(a, b, t.points, 1e-10).map(|p| triangle_hit(t, p, a)))
            .collect();
        hits.sort_by(|a, b| a.distance.total_cmp(&b.distance).then(a.face.cmp(&b.face)));
        hits.dedup_by(|x, y| {
            (x.distance - y.distance).abs() < length(sub(a, b)) * 1e-10
                && dot(x.normal, y.normal) > 0.999999
        });
        hits
    }
}

pub(crate) fn source<'a>(mesh: &'a Mesh, r: &Value) -> Result<Box<dyn Surface + 'a>, String> {
    if ["structure", "reference", "object"]
        .iter()
        .filter(|k| r.get(k).is_some())
        .count()
        != 1
    {
        return Err("choose one structure, reference or object".into());
    }
    if let Some(id) = r["structure"].as_str() {
        return Ok(Box::new(
            mesh.structures
                .get(id)
                .ok_or("unknown structure")?
                .reference
                .clone(),
        ));
    }
    if let Some(tree) = crate::surface_intent::reference(mesh, r)? {
        return Ok(Box::new(tree));
    }
    let faces = regions::selection(mesh, r)?;
    Ok(Box::new(RTree::bulk_load(diagnostics::triangles(
        mesh, &faces,
    )?)))
}
pub(crate) fn query(mesh: &Mesh, r: &Value, revision: u64) -> Result<Value, String> {
    let s = source(mesh, r)?;
    let point: P = serde_json::from_value(r["point"].clone()).map_err(|_| "expected point")?;
    let mut result = json!({"revision":revision,"nearest":s.nearest(point),"source":{"structure":r["structure"],"reference":r["reference"],"object":r["object"]}});
    if let Some(end) = r.get("end") {
        let b: P = serde_json::from_value(end.clone()).map_err(|_| "expected end point")?;
        if b == point {
            return Err("zero length ray".into());
        }
        let hits = s.crossings(point, b, 1024);
        result["status"] = json!(match hits.len() {
            0 => "miss",
            1 => "hit",
            _ => "ambiguous",
        });
        result["hits"] = json!(hits);
    }
    Ok(result)
}

// Preserve legacy sampling arithmetic for exact project replay.
pub(crate) fn first_field_hit(field: &Field, origin: P, n: P, span: f64) -> Result<P, String> {
    let mut a = add(origin, mul(n, span));
    for i in 1..=256 {
        let b = add(origin, mul(n, span * (1. - i as f64 / 128.)));
        if field.value(b) <= 0. {
            let mut lo = a;
            let mut hi = b;
            for _ in 0..20 {
                let m = lerp(lo, hi, 0.5);
                if field.value(m) > 0. { lo = m } else { hi = m }
            }
            return Ok(hi);
        }
        a = b;
    }
    Err(format!("guide misses surface near {origin:?}"))
}
