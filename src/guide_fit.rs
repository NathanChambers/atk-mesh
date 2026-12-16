use crate::{Mesh, command_catalog::tool, diagnostics::Triangle, geometry::*};
use rstar::RTree;
use serde_json::{Value, json};
use std::collections::BTreeSet;

pub(super) fn tools() -> [Value; 2] {
    let mut schema = json!({"type":"object","required":["object","guides"],"properties":{
 "object":{"type":"integer"},"guides":{"type":"array","minItems":2,"uniqueItems":true,"items":{"type":"string"}},
 "vertices":{"type":"array","minItems":1,"items":{"type":"integer"}},
 "limit":{"type":"integer","minimum":0,"default":12}}});
    let query = tool(
        "query_surface_deviation",
        "Measure cage vertex distances and correction vectors to a surface between ordered corresponding form guides. Returns worst first.",
        schema.clone(),
    );
    schema["required"] = json!(["object", "guides", "max_move"]);
    schema["properties"]["max_move"] = json!({"type":"number","exclusiveMinimum":0});
    schema["properties"]["seam_x"] = json!({"type":"boolean","default":false,"description":"Keep vertices on the X=0 mirror plane while fitting."});
    schema["properties"]["strength"] =
        json!({"type":"number","exclusiveMinimum":0,"maximum":1,"default":1});
    [
        query,
        tool(
            "fit_form_guides",
            "Pull selected cage vertices toward a surface between ordered matching form guides. Measure with query_surface_deviation first.",
            schema,
        ),
    ]
}

struct Surface {
    tree: RTree<Triangle>,
    vertices: BTreeSet<u64>,
    limit: usize,
}

impl Surface {
    fn parse(mesh: &Mesh, r: &Value) -> Result<Self, String> {
        let object = r["object"].as_u64().ok_or("object required")?;
        let source = &mesh.objects.get(&object).ok_or("unknown object")?.vertices;
        let vertices: BTreeSet<u64> = match r.get("vertices") {
            Some(ids) => serde_json::from_value(ids.clone()).map_err(|_| "invalid vertices")?,
            None => source.iter().copied().collect(),
        };
        if vertices.is_empty() || vertices.iter().any(|v| !source.contains(v)) {
            return Err("select vertices belonging to object".into());
        }
        let limit = match r.get("limit") {
            Some(v) => v.as_u64().ok_or("invalid limit")? as usize,
            None => 12,
        };
        let names: Vec<String> = serde_json::from_value(r["guides"].clone())
            .map_err(|_| "ordered guide names required")?;
        if names.len() < 2 || names.iter().collect::<BTreeSet<_>>().len() != names.len() {
            return Err("provide at least two distinct guides".into());
        }
        let mut sections = names.iter().map(|name| {
            mesh.form_guides
                .get(name)
                .ok_or_else(|| format!("unknown guide {name}"))
        });
        let first = sections.next().unwrap()?;
        let mut a = first.samples();
        let mut triangles = vec![];
        for (strip, guide) in sections.enumerate() {
            let guide = guide?;
            let b = guide.samples();
            if guide.closed != first.closed || a.len() != b.len() {
                return Err("guide closure and sample counts must match".into());
            }
            for i in 0..a.len() - usize::from(!first.closed) {
                let j = (i + 1) % a.len();
                for points in [[a[i], a[j], b[j]], [a[i], b[j], b[i]]] {
                    if length(cross(sub(points[1], points[0]), sub(points[2], points[0]))) <= 1e-16
                    {
                        continue;
                    }
                    let min =
                        std::array::from_fn(|k| points[0][k].min(points[1][k]).min(points[2][k]));
                    let max =
                        std::array::from_fn(|k| points[0][k].max(points[1][k]).max(points[2][k]));
                    triangles.push(Triangle {
                        points,
                        min,
                        max,
                        face: strip as u64,
                        object,
                    });
                }
            }
            a = b;
        }
        if triangles.is_empty() {
            return Err("guide surface has no area".into());
        }
        Ok(Self {
            tree: RTree::bulk_load(triangles),
            vertices,
            limit,
        })
    }
    fn scan(&self, mesh: &Mesh) -> Vec<(u64, f64, [f64; 3])> {
        let mut rows: Vec<_> = self
            .vertices
            .iter()
            .map(|&id| {
                let p = mesh.vertices[&id];
                let hit = crate::surface_query::Surface::nearest(&self.tree,p).unwrap();
                let delta = sub(hit.point,p);
                (id, length(delta), delta)
            })
            .collect();
        rows.sort_by(|a, b| b.1.total_cmp(&a.1));
        rows
    }
    fn report(&self, rows: &[(u64, f64, [f64; 3])]) -> Value {
        let worst:Vec<_>=rows.iter().take(self.limit).map(|(vertex,distance,delta)|json!({ "vertex":vertex,"distance":distance,"delta":delta})).collect();
        json!({"count":rows.len(),"max":rows[0].1,"mean":rows.iter().map(|r|r.1).sum::<f64>()/rows.len() as f64,"worst":worst})
    }
}
pub(super) fn query(mesh: &Mesh, r: &Value, revision: u64) -> Result<Value, String> {
    let surface = Surface::parse(mesh, r)?;
    let mut result = surface.report(&surface.scan(mesh));
    result["revision"] = json!(revision);
    Ok(result)
}
pub(super) fn fit(mesh: &mut Mesh, r: &Value) -> Result<Value, String> {
    let surface = Surface::parse(mesh, r)?;
    let cap = r["max_move"]
        .as_f64()
        .filter(|x| *x > 0.)
        .ok_or("positive max_move required")?;
    let strength = match r.get("strength") {
        Some(v) => v
            .as_f64()
            .filter(|x| *x > 0. && *x <= 1.)
            .ok_or("strength must be in (0,1]")?,
        None => 1.,
    };
    let seam_x = match r.get("seam_x") {
        Some(v) => v.as_bool().ok_or("seam_x must be boolean")?,
        None => false,
    };
    let before = surface.scan(mesh);
    let mut moved = 0;
    for &(id, distance, delta) in &before {
        if distance > 1e-12 {
            let p = mesh.vertices.get_mut(&id).unwrap();
            let mut step = mul(delta, strength.min(cap / distance));
            if seam_x && p[0] == 0. {
                step[0] = 0.;
            }
            if length(step) <= 1e-12 {
                continue;
            }
            *p = add(*p, step);
            moved += 1;
        }
    }
    Ok(
        json!({"moved":moved,"before":surface.report(&before),"after":surface.report(&surface.scan(mesh))}),
    )
}
