use crate::{
    Mesh,
    command_catalog::tool,
    diagnostics::{self, Triangle},
    geometry::*,
    normals,
};
use rstar::{PointDistance, RTree, RTreeObject};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

impl PointDistance for Triangle {
    fn distance_2(&self, p: &[f64; 3]) -> f64 {
        let v = sub(*p, closest_triangle(*p, self.points));
        dot(v, v)
    }
}

pub(super) fn tools() -> [Value; 2] {
    let mut schema = json!({"type":"object","properties":{"object":{"type":"integer"},"against":{"type":"array","items":{"type":"integer"}},"clearance":{"type":"number"},"revision":{"type":"integer"}},"required":["object","against"]});
    let mut inspect = schema.clone();
    inspect["properties"]["poses"] = json!({"type":"array","maxItems":32,"items":{"oneOf":[
        {"type":"object","properties":{"clip":{"type":"string"},"time":{"type":"number"}},"required":["clip","time"]},
        {"type":"object","properties":{"proxy":{"type":"string"},"offsets":{"type":"array","items":{"type":"object","required":["vertex","delta"],"properties":{"vertex":{"type":"integer"},"delta":{"type":"array","minItems":3,"maxItems":3,"items":{"type":"number"}}}}}},"required":["proxy","offsets"]}
    ]}});
    schema["properties"]["axis"] = json!({"type":"array","items":{"type":"number"},"description":"Rigidly separate the projected bounds along this direction instead of deforming vertices."});
    schema["properties"]["max_move"] = json!({"type":"number"});
    schema["properties"]["pinned"] = json!({"type":"array","items":{"type":"integer"}});
    schema["required"]
        .as_array_mut()
        .unwrap()
        .push(json!("max_move"));
    [
        tool(
            "inspect_fit",
            "Measure intersections and signed gaps at rest and ordered clip samples or temporary proxy offsets. Target normals must point outward. A proxy tests geometry only.",
            inspect,
        ),
        tool(
            "fit_surface",
            "Move outer vertices toward clearance from oriented targets, up to max_move per vertex. Pins open boundaries and explicit pinned IDs. Check residuals.",
            schema,
        ),
    ]
}

struct Scope {
    source: BTreeSet<u64>,
    targets: BTreeSet<u64>,
    clearance: f64,
}
impl Scope {
    fn parse(mesh: &Mesh, r: &Value) -> Result<Self, String> {
        let id = r["object"].as_u64().ok_or("object required")?;
        let ids: Vec<u64> = serde_json::from_value(r["against"].clone())
            .map_err(|_| "against must list target object IDs")?;
        if ids.is_empty() || ids.contains(&id) {
            return Err("use separate nonempty targets".into());
        }
        let clearance = r
            .get("clearance")
            .map_or(Ok(0.), |v| v.as_f64().ok_or("invalid clearance"))?;
        if clearance < 0. {
            return Err("negative clearance".into());
        }
        let source = diagnostics::faces(mesh, &json!({"object":id}))?;
        let targets = diagnostics::faces(mesh, &json!({"objects":ids}))?;
        if source.is_empty() || targets.is_empty() {
            return Err("empty surface".into());
        }
        Ok(Self {
            source,
            targets,
            clearance,
        })
    }

    fn scan(&self, mesh: &Mesh) -> Result<(Value, BTreeMap<u64, [f64; 3]>), String> {
        let tree = RTree::bulk_load(diagnostics::triangles(mesh, &self.targets)?);
        let source = diagnostics::triangles(mesh, &self.source)?;
        let mut pairs = BTreeSet::new();
        let mut checks = 0;
        for a in &source {
            for b in tree.locate_in_envelope_intersecting(a.envelope()) {
                checks += 1;
                if checks > 4_000_000 {
                    return Err("too many overlapping bounds, narrow targets".into());
                }
                if diagnostics::contact(a, b, 1e-9).is_some() {
                    pairs.insert((a.face, b.face));
                }
            }
        }
        let mut offsets = BTreeMap::new();
        let mut worst = f64::INFINITY;
        let vertices: BTreeSet<_> = self
            .source
            .iter()
            .flat_map(|f| mesh.faces[f].iter().copied())
            .collect();
        for id in vertices {
            let p = mesh.vertices[&id];
            let hit = crate::surface_query::Surface::nearest(&tree,p).ok_or("empty target")?;
            let n = hit.normal;
            let delta = sub(p,hit.point);
            let signed = length(delta) * if dot(delta, n) < 0. { -1. } else { 1. };
            worst = worst.min(signed);
            if signed < self.clearance - 1e-9 {
                offsets.insert(id, mul(n, self.clearance - signed));
            }
        }
        Ok((
            json!({"intersecting_pairs":pairs.len(),"example_faces":pairs.iter().take(8).collect::<Vec<_>>(),
                "short_vertices":offsets.len(),"short_vertex_ids":offsets.keys().take(64).collect::<Vec<_>>(),
                "minimum_signed_vertex_gap":worst,"candidate_pairs":checks,"passes":pairs.is_empty() && offsets.is_empty()}),
            offsets,
        ))
    }
}

pub(super) fn inspect(mesh: &Mesh, r: &Value, revision: u64) -> Result<Value, String> {
    let scope = Scope::parse(mesh, r).map_err(|why| format!("fit untested: {why}"))?;
    let rest = scope.scan(mesh)?.0;
    let mut samples = vec![];
    if let Some(value) = r.get("poses") {
        let poses = value.as_array().ok_or("expected pose array")?;
        if poses.len() > 32 {
            return Err("maximum 32 poses".into());
        }
        for pose in poses {
            if let Some(proxy) = pose.get("proxy") {
                if !proxy.as_str().is_some_and(|name| !name.trim().is_empty()) || pose.get("clip").is_some() || pose.get("time").is_some() {
                    return Err("use a named proxy with offsets separately from a clip sample".into());
                }
                let mut posed = mesh.clone();
                let edit = json!({"object":r["object"],"offsets":pose["offsets"],"validate_faces":true});
                crate::surface::move_vertices(&mut posed, &edit)?;
                samples.push(json!({"proxy":proxy,"fit":scope.scan(&posed)?.0}));
                continue;
            }
            if pose.get("offsets").is_some() {
                return Err("offsets require a named proxy".into());
            }
            let clip = pose["clip"].as_str().ok_or("pose requires clip")?;
            let time = pose["time"].as_f64().ok_or("pose requires time")?;
            let (posed, t) = crate::rig::sample_pose(mesh, clip, time).map_err(|why| format!("pose {clip} untested: {why}"))?;
            samples.push(json!({"clip":clip,"time":t,"fit":scope.scan(&posed)?.0}));
        }
    }
    let first_failure = samples.iter().position(|sample| sample["fit"]["passes"] == false);
    let status = if samples.is_empty() { "untested" } else if first_failure.is_some() { "failed" } else { "passed" };
    Ok(json!({"revision":revision,"rest":rest,"poses":samples,"pose_status":status,"first_failed_pose":first_failure}))
}

pub(super) fn fit(mesh: &mut Mesh, r: &Value) -> Result<Value, String> {
    let scope = Scope::parse(mesh, r)?;
    if r.get("poses").is_some() {
        return Err("fit the rest mesh, inspect poses separately".into());
    }
    let max = r["max_move"]
        .as_f64()
        .filter(|x| *x > 0.)
        .ok_or("positive max_move required")?;
    let mut pinned: BTreeSet<u64> =
        serde_json::from_value(r.get("pinned").cloned().unwrap_or(json!([])))
            .map_err(|_| "invalid pins")?;
    if let Some(axis) = r.get("axis") {
        if !pinned.is_empty() {
            return Err("rigid fit cannot move pinned vertices".into());
        }
        let dir: [f64; 3] =
            serde_json::from_value(axis.clone()).map_err(|_| "axis requires a vector")?;
        if length(dir) < 1e-10 {
            return Err("axis cannot be zero".into());
        }
        let dir = normals::unit(dir);
        let project = |f: &u64| {
            mesh.faces[f]
                .iter()
                .map(|id| dot(mesh.vertices[id], dir))
                .collect::<Vec<_>>()
        };
        let end = scope
            .targets
            .iter()
            .flat_map(project)
            .fold(f64::NEG_INFINITY, f64::max);
        let start = scope
            .source
            .iter()
            .flat_map(project)
            .fold(f64::INFINITY, f64::min);
        let required = (end + scope.clearance - start).max(0.);
        let delta = mul(dir, required.min(max));
        let before = scope.scan(mesh)?.0;
        let obj = mesh
            .objects
            .get_mut(&r["object"].as_u64().unwrap())
            .unwrap();
        for v in &obj.vertices {
            mesh.vertices.insert(*v, add(mesh.vertices[v], delta));
        }
        obj.origin = add(obj.origin, delta);
        return Ok(
            json!({"translation":delta,"limited":required>max,"before":before,"after":scope.scan(mesh)?.0}),
        );
    }
    let mut count = BTreeMap::new();
    for f in &scope.source {
        let face = &mesh.faces[f];
        for (&a, &b) in face.iter().zip(face.iter().cycle().skip(1)) {
            *count.entry((a.min(b), a.max(b))).or_insert(0) += 1;
        }
    }
    for ((a, b), n) in count {
        if n != 2 {
            pinned.extend([a, b]);
        }
    }
    let (before, offsets) = scope.scan(mesh)?;
    let original: BTreeMap<_, _> = scope
        .source
        .iter()
        .map(|id| (*id, normals::face(mesh, &mesh.faces[id])))
        .collect();
    let mut moved = 0;
    let mut limited = 0;
    for (id, d) in offsets {
        if pinned.contains(&id) {
            continue;
        }
        let len = length(d);
        if len > max {
            limited += 1;
        }
        mesh.vertices
            .insert(id, add(mesh.vertices[&id], mul(d, (max / len).min(1.))));
        moved += 1;
    }
    for id in &scope.source {
        let face = &mesh.faces[id];
        let n = normals::face(mesh, face);
        if dot(n, original[id]) <= 0.0 {
            return Err("fit collapsed a face, reduce max_move".into());
        }
    }
    let after = scope.scan(mesh)?.0;
    Ok(json!({"moved":moved,"limited":limited,"before":before,"after":after}))
}
