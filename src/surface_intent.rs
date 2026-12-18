use crate::{
    Mesh,
    command_catalog::tool,
    diagnostics::{self, Triangle},
    geometry::*,
    normals::unit,
    patches, regions,
};
use rstar::RTree;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

type Point = [f64; 3];
type Faces = BTreeSet<u64>;

#[derive(Default, Clone, Serialize, Deserialize)]
pub(super) struct Library {
    references: BTreeMap<String, Vec<[Point; 3]>>,
    features: BTreeMap<String, Feature>,
}

#[derive(Clone, Serialize, Deserialize)]
struct Feature {
    object: u64,
    boundary: Vec<u64>,
    host: Vec<Point>,
    polygons: Vec<Vec<usize>>,
    recipe: Value,
    faces: BTreeMap<u64, Vec<u64>>,
    vertices: Vec<u64>,
}

impl Library {
    pub(crate) fn reference_names(&self) -> Vec<&str> {
        self.references.keys().map(String::as_str).collect()
    }

    pub(crate) fn conflict(
        &self,
        faces: &Faces,
        movable: &Faces,
        current: Option<&str>,
    ) -> Option<&str> {
        self.features
            .iter()
            .find(|(name, f)| {
                current != Some(name.as_str())
                    && (f.faces.keys().any(|v| faces.contains(v))
                        || f.vertices.iter().any(|v| movable.contains(v)))
            })
            .map(|(name, _)| name.as_str())
    }

    pub fn empty(&self) -> bool {
        self.references.is_empty() && self.features.is_empty()
    }
    pub fn validate(&self) -> Result<(), String> {
        if self.features.len() + self.references.len() > 64
            || self.references.values().map(Vec::len).sum::<usize>() > 131072
        {
            return Err("surface library exceeds 64 entries or 131072 reference triangles".into());
        }
        for rows in self.references.values() {
            if rows.is_empty()
                || rows
                    .iter()
                    .any(|[a, b, c]| length(cross(sub(*b, *a), sub(*c, *a))) == 0.)
            {
                return Err("invalid reference triangles".into());
            }
        }
        for f in self.features.values() {
            if f.boundary.len() < 3
                || f.faces.is_empty()
                || f.host.len() > 4096
                || f.polygons.is_empty()
                || f.polygons.len() > 4096
                || !f.recipe.is_object()
            {
                return Err("invalid surface feature".into());
            }
        }
        Ok(())
    }
}

pub(super) fn tools() -> Vec<Value> {
    let mut out = Vec::new();
    for (name, desc, required) in [
        (
            "freeze_surface",
            "Save a named immutable world-space triangle reference from object or selected faces before retopology.",
            vec!["object", "name"],
        ),
        (
            "query_surfaces",
            "List frozen references and saved features, live face IDs, recipes and stale status. Filter by name.",
            vec![],
        ),
        (
            "forget_surface",
            "Remove a named feature recipe or reference without touching geometry.",
            vec!["name"],
        ),
        (
            "inspect_topology",
            "Inspect local poles, quad aspect, density transitions, creases, subdivision movement, guide alignment and symmetric sampled reference drift. Targets are upper bounds.",
            vec!["object"],
        ),
        (
            "conform_surface",
            "Project replacement vertices onto a frozen reference within max_move, preserving perimeter, pinned vertices and exempt regions.",
            vec!["object", "reference", "max_move"],
        ),
        (
            "optimize_surface",
            "Search bounded relaxation steps against a reference, accepting only lower distortion under the specified targets.",
            vec!["object", "max_move"],
        ),
        (
            "regenerate_feature",
            "Re-evaluate saved ridge feature by name using live guides and optional replacement ridge_patch. Use center and radius to restrict an edit, or retopology true to change connectivity.",
            vec!["name"],
        ),
    ] {
        let mut schema = json!({"type":"object","required":required,"properties":{
            "object":{"type":"integer"},"face":{"type":"integer"},"name":{"type":"string"},"faces":{"type":"array","items":{"type":"integer"}},"reference":{"type":"string"},"guide":{"type":"string"},
            "charts":{"type":"array","items":{"type":"string"},"description":"Regenerate selected sheet charts with fixed outside seams."},"targets":{"type":"object","description":"Maximum values for poles, aspect_p95, aspect_max, density_p95, angle_error_p95, normal_jump_p95, smoothing_p95, alignment_p95, deviation_max and deviation_p95."},
            "max_move":{"type":"number","exclusiveMinimum":0},"iterations":{"type":"integer","minimum":1,"maximum":12},
            "pinned":{"type":"array","items":{"type":"integer"}},"center":{"type":"array","items":{"type":"number"}},"radius":{"type":"number"},"retopology":{"type":"boolean"},"ridge_patch":{"type":"object"},"revision":{"type":"integer"}
        }});
        schema["properties"]
            .as_object_mut()
            .unwrap()
            .retain(|key, _| match key.as_str() {
                "revision" => true,
                "name" => matches!(
                    name,
                    "freeze_surface" | "query_surfaces" | "forget_surface" | "regenerate_feature"
                ),
                "object" | "face" | "faces" => matches!(
                    name,
                    "freeze_surface" | "inspect_topology" | "optimize_surface" | "conform_surface"
                ),
                "reference" | "guide" | "targets" => matches!(
                    name,
                    "inspect_topology"
                        | "optimize_surface"
                        | "conform_surface"
                        | "regenerate_feature"
                ),
                "max_move" => matches!(name, "optimize_surface" | "conform_surface"),
                "iterations" => name == "optimize_surface",
                "pinned" | "center" | "radius" => matches!(
                    name,
                    "regenerate_feature" | "optimize_surface" | "conform_surface"
                ),
                "charts" | "ridge_patch" | "retopology" => name == "regenerate_feature",
                _ => false,
            });
        if name=="inspect_topology" {
            schema["properties"]["constraints"]=json!({"type":"object","description":"Whole object. Optional sphere:{center,radius}, rays:[{start,end,kind:return,min_gap,thickness:[min,max]} or {start,end,kind:flush,target,tolerance}], subdivide:true. Cast from behind host outward."});
        }
        out.push(tool(name, desc, schema));
    }
    out
}

fn name(r: &Value) -> Result<&str, String> {
    r["name"]
        .as_str()
        .filter(|x| !x.trim().is_empty() && x.len() <= 96)
        .ok_or("expected a surface name of 1..96 bytes".into())
}

pub(crate) fn reference(mesh: &Mesh, r: &Value) -> Result<Option<RTree<Triangle>>, String> {
    let Some(value) = r.get("reference") else {
        return Ok(None);
    };
    let rows = mesh
        .surfaces
        .references
        .get(value.as_str().ok_or("expected reference name")?)
        .ok_or("unknown frozen surface")?;
    let triangles = rows
        .iter()
        .map(|&points| {
            let min =
                std::array::from_fn(|k| points.iter().map(|p| p[k]).fold(f64::INFINITY, f64::min));
            let max = std::array::from_fn(|k| {
                points
                    .iter()
                    .map(|p| p[k])
                    .fold(f64::NEG_INFINITY, f64::max)
            });
            Triangle {
                face: 0,
                object: 0,
                points,
                min,
                max,
            }
        })
        .collect();
    Ok(Some(RTree::bulk_load(triangles)))
}

fn nearest(tree: &RTree<Triangle>, p: Point) -> Point {
    crate::surface_query::Surface::nearest(tree, p)
        .expect("non-empty surface")
        .point
}

fn deviations(a: &RTree<Triangle>, b: &RTree<Triangle>, errors: &mut Vec<f64>) -> Value {
    let mut worst = 0.;
    let mut location = None;
    for triangle in a.iter() {
        let [x, y, z] = triangle.points;
        for p in [
            x,
            y,
            z,
            lerp(x, y, 0.5),
            lerp(y, z, 0.5),
            lerp(z, x, 0.5),
            mul(add(add(x, y), z), 1. / 3.),
        ] {
            let q = nearest(b, p);
            let d = length(sub(p, q));
            if d > worst {
                worst = d;
                location = Some([p, q]);
            }
            errors.push(d);
        }
    }
    json!({"max":worst,"worst_pair":location})
}

fn percentile(mut v: Vec<f64>) -> f64 {
    if v.is_empty() {
        return 0.;
    }
    v.sort_by(f64::total_cmp);
    v[(95 * v.len()).div_ceil(100) - 1]
}

struct Region {
    adj: BTreeMap<u64, Faces>,
    edges: BTreeMap<(u64, u64), Vec<u64>>,
    boundary: Faces,
}

fn region(mesh: &Mesh, faces: &Faces) -> Result<Region, String> {
    if faces.is_empty() {
        return Err("empty surface".into());
    }
    let mut adj = BTreeMap::<u64, Faces>::new();
    let mut edges = BTreeMap::<_, Vec<u64>>::new();
    for id in faces {
        let f = &mesh.faces[id];
        for (&a, &b) in f.iter().zip(f.iter().cycle().skip(1)) {
            adj.entry(a).or_default().insert(b);
            adj.entry(b).or_default().insert(a);
            edges.entry((a.min(b), a.max(b))).or_default().push(*id);
        }
    }
    let mut boundary: Faces = edges
        .iter()
        .filter(|(_, v)| v.len() != 2)
        .flat_map(|(&(a, b), _)| [a, b])
        .collect();
    for (id, f) in &mesh.faces {
        if !faces.contains(id) {
            boundary.extend(f.iter().filter(|i| adj.contains_key(i)).copied());
        }
    }
    Ok(Region {
        adj,
        edges,
        boundary,
    })
}

pub(super) fn preview_quality(mesh: &Mesh, faces: &Faces) -> Result<Value, String> {
    quality(mesh, faces, &region(mesh, faces)?, None, &Value::Null)
}

fn quality(
    mesh: &Mesh,
    faces: &Faces,
    reg: &Region,
    tree: Option<&RTree<Triangle>>,
    r: &Value,
) -> Result<Value, String> {
    let mut ratios = Vec::new();
    let mut angles = Vec::new();
    let mut densities = Vec::new();
    let mut jumps = Vec::new();
    let mut offsets = Vec::new();
    let mut scales = BTreeMap::new();
    let mut worst = (0., 0u64);

    let mut incident = BTreeMap::<u64, Vec<Point>>::new();
    let mut quads = 0;
    for id in faces {
        let f = &mesh.faces[id];
        let mut lo = f64::INFINITY;
        let mut hi = 0.0_f64;
        let mut sum = 0.;
        let center = mul(
            f.iter().fold([0.; 3], |p, i| add(p, mesh.vertices[i])),
            1. / f.len() as f64,
        );

        for (j, &i) in f.iter().enumerate() {
            let p = mesh.vertices[&i];
            incident.entry(i).or_default().push(center);
            let a = sub(mesh.vertices[&f[(j + 1) % f.len()]], p);
            let b = sub(mesh.vertices[&f[(j + f.len() - 1) % f.len()]], p);
            let l = length(a);
            if l <= 0. {
                return Err("zero-length edge".into());
            }
            lo = lo.min(l);
            hi = hi.max(l);
            sum += l;
            if f.len() == 4 {
                angles.push(dot(unit(a), unit(b)).abs().min(1.).asin().to_degrees());
            }
        }
        if f.len() == 4 {
            quads += 1;
        }
        scales.insert(*id, sum / f.len() as f64);
        ratios.push(hi / lo);
        if hi / lo > worst.0 {
            worst = (hi / lo, *id);
        }
    }
    for ids in reg.edges.values() {
        if let &[a, b] = ids.as_slice() {
            let d = scales[&a] / scales[&b];
            densities.push(d.max(1. / d));
            let n = |id| crate::normals::face(mesh, &mesh.faces[&id]);
            jumps.push(
                dot(unit(n(a)), unit(n(b)))
                    .clamp(-1., 1.)
                    .acos()
                    .to_degrees(),
            );
        }
    }
    let mut poles = Vec::new();
    for (&id, neighbors) in &reg.adj {
        if reg.boundary.contains(&id) {
            continue;
        }
        let p = mesh.vertices[&id];
        let n = neighbors.len() as f64;
        if neighbors.len() != 4 {
            poles.push(json!({"vertex":id,"position":p,"valence":neighbors.len()}));
        }
        let center = mul(
            incident[&id].iter().copied().fold([0.; 3], add),
            1. / incident[&id].len() as f64,
        );
        let mean = mul(
            neighbors
                .iter()
                .fold([0.; 3], |p, j| add(p, mesh.vertices[j])),
            1. / n,
        );
        offsets.push(length(mul(add(sub(center, p), sub(mean, p)), 1. / n)));
    }
    let mut result = json!({"faces":faces.len(),"quads":quads,"poles":poles.len(),"pole_vertices":poles,"boundary_vertices":reg.boundary.len(),"aspect_p95":percentile(ratios),"aspect_max":worst.0,"worst_face":worst.1,"angle_error_p95":percentile(angles),"density_p95":percentile(densities),"normal_jump_p95":percentile(jumps),"smoothing_p95":percentile(offsets)});
    if let Some(tree) = tree {
        let live = RTree::bulk_load(diagnostics::triangles(mesh, faces)?);
        if live.size() == 0 {
            return Err("no surface triangles".into());
        }
        let mut errors = Vec::new();
        result["to_reference"] = deviations(&live, tree, &mut errors);
        result["from_reference"] = deviations(tree, &live, &mut errors);
        result["deviation_max"] = json!(errors.iter().copied().fold(0., f64::max));
        result["deviation_p95"] = json!(percentile(errors));
    }
    if let Some(key) = r.get("guide") {
        let guide = mesh
            .form_guides
            .get(key.as_str().ok_or("expected guide name")?)
            .ok_or("unknown guide")?;
        let mut pts = guide.samples();
        if guide.closed {
            pts.push(pts[0]);
        }
        if pts.len() * reg.edges.len() > 32_000_000 {
            return Err("reduce guide or face selection".into());
        }
        let mut alignment = Vec::new();
        let mut gaps = Vec::new();
        for pair in pts.windows(2) {
            let p = lerp(pair[0], pair[1], 0.5);
            let dir = unit(sub(pair[1], pair[0]));
            let mut best = (f64::INFINITY, 0.);
            for &(a, b) in reg.edges.keys() {
                let start = mesh.vertices[&a];
                let v = sub(mesh.vertices[&b], start);
                let q = add(
                    start,
                    mul(v, (dot(sub(p, start), v) / dot(v, v)).clamp(0., 1.)),
                );
                let gap = length(sub(q, p));
                let angle = dot(dir, unit(v)).abs().min(1.).acos().to_degrees();
                if gap < best.0 || (gap == best.0 && angle < best.1) {
                    best = (gap, angle);
                }
            }
            alignment.push(best.1);
            gaps.push(best.0);
        }
        result["alignment_p95"] = json!(percentile(alignment));
        result["guide_gap_p95"] = json!(percentile(gaps));
    }
    let mut failed = Vec::new();
    if let Some(targets) = r.get("targets") {
        for (k, v) in targets.as_object().ok_or("targets must be an object")? {
            let limit = v
                .as_f64()
                .filter(|n| *n >= 0.)
                .ok_or("target must be nonnegative")?;
            if !matches!(
                k.as_str(),
                "poles"
                    | "faces"
                    | "aspect_p95"
                    | "aspect_max"
                    | "angle_error_p95"
                    | "density_p95"
                    | "normal_jump_p95"
                    | "smoothing_p95"
                    | "alignment_p95"
                    | "guide_gap_p95"
                    | "deviation_max"
                    | "deviation_p95"
            ) {
                return Err(format!("unknown topology target {k}"));
            }
            if result[k]
                .as_f64()
                .ok_or_else(|| format!("{k} needs a reference or guide"))?
                > limit
            {
                failed.push(k);
            }
        }
    }
    result["failed"] = json!(failed);
    Ok(result)
}

fn ids(f: &Feature) -> Faces {
    f.faces.keys().copied().collect()
}
fn stale(mesh: &Mesh, f: &Feature) -> bool {
    if f.faces.iter().any(|(i, p)| mesh.faces.get(i) != Some(p)) {
        return true;
    }
    let interior: Faces = f
        .faces
        .values()
        .flatten()
        .filter(|v| !f.boundary.contains(v))
        .copied()
        .collect();
    interior.len() != f.vertices.len()
        || interior != f.vertices.iter().copied().collect()
        || patches::source(mesh, &json!({"object":f.object,"faces":ids(f)}))
            .map_or(true, |(_, _, b)| b != f.boundary)
}
pub(super) fn query(mesh: &Mesh, r: &Value, revision: u64) -> Result<Value, String> {
    if r["command"] == "query_surfaces" {
        let filter = r.get("name").map(|_| name(r)).transpose()?;
        let references: Vec<_> = mesh
            .surfaces
            .references
            .iter()
            .filter(|(n, _)| filter.is_none_or(|s| s == *n))
            .map(|(n, v)| json!({"name":n,"triangles":v.len()}))
            .collect();
        let features:Vec<_>=mesh.surfaces.features.iter().filter(|(n,_)|filter.is_none_or(|s|s==*n)).map(|(n,f)|json!({"name":n,"object":f.object,"faces":ids(f),"ridge_patch":f.recipe,"stale":stale(mesh,f)})).collect();
        return Ok(json!({"revision":revision,"references":references,"features":features}));
    }
    let faces = regions::selection(mesh, r)?;
    let mut report = quality(
        mesh,
        &faces,
        &region(mesh, &faces)?,
        reference(mesh, r)?.as_ref(),
        r,
    )?;
    if let Some(options)=r.get("constraints"){
        report["constraints"]=crate::constraints::inspect(mesh,&r["object"],options)?;
    }
    report["revision"] = json!(revision);
    Ok(report)
}

fn unique<'a>(mesh: &Mesh, r: &'a Value) -> Result<&'a str, String> {
    let n = name(r)?;
    if mesh.surfaces.references.contains_key(n) || mesh.surfaces.features.contains_key(n) {
        return Err("surface name already in use".into());
    }
    Ok(n)
}
fn capture(mesh: &Mesh, f: &mut Feature, result: &Value) -> Result<(), String> {
    f.vertices = serde_json::from_value(result["created_vertices"].clone())
        .map_err(|_| "missing feature vertices")?;
    let faces: Faces = serde_json::from_value(result["created_faces"].clone())
        .map_err(|_| "missing feature faces")?;
    f.faces = faces
        .into_iter()
        .map(|i| (i, mesh.faces[&i].clone()))
        .collect();
    if stale(mesh, f) {
        return Err("feature must replace a single disk".into());
    }
    Ok(())
}
pub(super) fn bind(mesh: &mut Mesh, r: &Value) -> Result<Value, String> {
    let mut plan = r.clone();
    plan["name"] = plan.as_object_mut().unwrap().remove("feature").unwrap();
    let n = unique(mesh, &plan)?.to_owned();
    let (object, faces, boundary) = patches::source(mesh, r)?;
    let interior: Faces = faces
        .iter()
        .flat_map(|i| &mesh.faces[i])
        .filter(|i| !boundary.contains(i))
        .copied()
        .collect();
    crate::layout::claim(mesh, &faces, &interior, None)?;
    let lookup: BTreeMap<_, _> = boundary
        .iter()
        .chain(&interior)
        .copied()
        .enumerate()
        .map(|(j, i)| (i, j))
        .collect();
    let mut f = Feature {
        object,
        host: interior.iter().map(|i| mesh.vertices[i]).collect(),
        polygons: faces
            .iter()
            .map(|i| mesh.faces[i].iter().map(|v| lookup[v]).collect())
            .collect(),
        boundary,
        recipe: r["ridge_patch"].clone(),
        faces: BTreeMap::new(),
        vertices: vec![],
    };
    if !f.recipe.is_object() {
        return Err("feature requires ridge_patch".into());
    }
    let mut result = patches::replace_inner(mesh, &plan, false)?;
    capture(mesh, &mut f, &result)?;
    mesh.surfaces.features.insert(n.clone(), f);
    result["feature"] = json!(n);
    Ok(result)
}

fn mask(mesh: &Mesh, reg: &Region, r: &Value) -> Result<BTreeMap<u64, f64>, String> {
    let pins: Faces = serde_json::from_value(r.get("pinned").cloned().unwrap_or(json!([])))
        .map_err(|_| "expected pinned vertex IDs")?;
    if pins.iter().any(|i| !reg.adj.contains_key(i)) {
        return Err("pin outside selected region".into());
    }
    let local = if r.get("center").is_some() || r.get("radius").is_some() {
        let c: Point =
            serde_json::from_value(r["center"].clone()).map_err(|_| "expected center")?;
        Some((
            c,
            r["radius"]
                .as_f64()
                .filter(|v| *v > 0.)
                .ok_or("expected positive radius")?,
        ))
    } else {
        None
    };
    let mut weights = BTreeMap::new();
    for &i in reg.adj.keys() {
        if pins.contains(&i) || reg.boundary.contains(&i) {
            continue;
        }
        let t = local.map_or(1., |(c, rad)| {
            (1. - length(sub(mesh.vertices[&i], c)) / rad).max(0.)
        });
        if t > 0. {
            weights.insert(i, t * t * (3. - 2. * t));
        }
    }
    Ok(weights)
}
fn check(mesh: &Mesh, obj: u64) -> Result<(), String> {
    crate::layout::check(mesh, obj, "surface intersection")
}
fn enforce(q: &Value) -> Result<(), String> {
    if q["failed"] != json!([]) {
        return Err(format!("surface targets failed: {}", q["failed"]));
    }
    Ok(())
}
fn regenerate(mesh: &mut Mesh, r: &Value) -> Result<Value, String> {
    let n = name(r)?;
    let mut f = mesh
        .surfaces
        .features
        .get(n)
        .ok_or("unknown feature")?
        .clone();
    crate::layout::claim(
        mesh,
        &ids(&f),
        &f.vertices.iter().copied().collect(),
        Some(n),
    )?;
    if stale(mesh, &f) {
        return Err("stale feature connectivity".into());
    }
    let retopo = r.get("retopology").map_or(Ok(false), |v| {
        v.as_bool().ok_or("expected retopology boolean")
    })?;
    if retopo
        && ["pinned", "center", "radius"]
            .iter()
            .any(|k| r.get(k).is_some())
    {
        return Err("local protection requires fixed topology".into());
    }
    if let Some(recipe) = r.get("ridge_patch") {
        f.recipe = recipe.clone();
    }
    let mut scratch = mesh.clone();
    let bare = patches::replace_inner(
        &mut scratch,
        &json!({"object":f.object,"faces":ids(&f),"boundary":f.boundary,"interior":f.host,"polygons":f.polygons}),
        true,
    )?;
    let result = patches::replace_inner(
        &mut scratch,
        &json!({"object":f.object,"faces":bare["created_faces"],"boundary":f.boundary,"ridge_patch":f.recipe}),
        false,
    )?;
    let mut protected = Faces::new();
    if let Some(value) = r.get("charts") {
        if retopo {
            return Err("cannot select charts while changing connectivity".into());
        }
        let selected: BTreeSet<String> =
            serde_json::from_value(value.clone()).map_err(|_| "expected chart names")?;
        let charts = result["charts"]
            .as_object()
            .ok_or("enable sheet.charts in the feature recipe")?;
        if selected.is_empty() || selected.iter().any(|k| !charts.contains_key(k)) {
            return Err("unknown or empty sheet chart selection".into());
        }
        let ids: Vec<u64> = serde_json::from_value(result["created_faces"].clone()).unwrap();
        for (key, c) in charts {
            if selected.contains(key) {
                continue;
            }
            let [start, end]: [usize; 2] = serde_json::from_value(c["range"].clone()).unwrap();
            for id in &ids[start..end] {
                protected.extend(&scratch.faces[id]);
            }
        }
    }
    let mut new = f.clone();
    capture(&scratch, &mut new, &result)?;
    let changed;
    if retopo {
        *mesh = scratch;
        f = new;
        changed = f.vertices.len();
    } else {
        let map: BTreeMap<_, _> = new
            .vertices
            .iter()
            .copied()
            .zip(f.vertices.iter().copied())
            .collect();
        if new.vertices.len() != f.vertices.len()
            || new.faces.len() != f.faces.len()
            || new
                .faces
                .values()
                .zip(f.faces.values())
                .any(|(a, b)| a.iter().map(|i| map.get(i).unwrap_or(i)).ne(b.iter()))
        {
            return Err("feature layout changed; use retopology:true for full replacement".into());
        }
        let weights = mask(mesh, &region(mesh, &ids(&f))?, r)?;
        let mut count = 0;
        for (src, dst) in map {
            if protected.contains(&src) {
                continue;
            }
            if let Some(&t) = weights.get(&dst) {
                let p = mesh.vertices[&dst];
                let q = lerp(p, scratch.vertices[&src], t);
                if p != q {
                    mesh.vertices.insert(dst, q);
                    count += 1;
                }
            }
        }
        changed = count;
    }
    check(mesh, f.object)?;
    if !retopo && f.recipe["sheet"]["charts"].is_object() {
        crate::layout::check_subdivision(mesh, f.object)?;
    }
    let faces = ids(&f);
    let q = quality(
        mesh,
        &faces,
        &region(mesh, &faces)?,
        reference(mesh, r)?.as_ref(),
        r,
    )?;
    enforce(&q)?;
    mesh.surfaces.features.insert(n.into(), f);
    Ok(json!({"name":n,"faces":faces,"changed":changed,"quality":q,"retopology":retopo}))
}

pub(crate) fn score(q: &Value) -> f64 {
    q["aspect_p95"].as_f64().unwrap_or_default()
        + 0.05 * q["aspect_max"].as_f64().unwrap_or_default()
        + 0.01 * q["angle_error_p95"].as_f64().unwrap_or_default()
        + 0.25 * q["density_p95"].as_f64().unwrap_or_default()
}
pub(super) fn edit(mesh: &mut Mesh, command: &str, r: &Value) -> Result<Value, String> {
    if command == "regenerate_feature" {
        if ["face", "faces", "vertices", "region"]
            .iter()
            .any(|k| r.get(k).is_some())
        {
            return Err("regenerate_feature targets a saved feature. Use charts, pins or a center and radius".into());
        }
        return regenerate(mesh, r);
    }
    if command == "forget_surface" {
        let n = name(r)?;
        if mesh.surfaces.references.remove(n).is_none()
            && mesh.surfaces.features.remove(n).is_none()
        {
            return Err("unknown surface".into());
        }
        return Ok(json!({"forgot":n}));
    }
    let faces = regions::selection(mesh, r)?;
    if command == "freeze_surface" {
        let n = unique(mesh, r)?;
        let rows = diagnostics::triangles(mesh, &faces)?;
        let count = rows.len();
        mesh.surfaces
            .references
            .insert(n.into(), rows.into_iter().map(|t| t.points).collect());
        return Ok(json!({"name":n,"triangles":count}));
    }
    if ["vertices", "region", "retopology", "ridge_patch"]
        .iter()
        .any(|k| r.get(k).is_some())
    {
        return Err("use face or faces for fixed-connectivity surface edits".into());
    }
    let object = crate::surface_ops::object(mesh, r)?;
    let reg = region(mesh, &faces)?;
    let weights = mask(mesh, &reg, r)?;
    let optimize = command == "optimize_surface";
    let limit = r["max_move"]
        .as_f64()
        .filter(|v| *v > 0.)
        .ok_or("expected positive max_move")?;
    let steps = if optimize {
        r.get("iterations").map_or(Ok(4), |v| {
            v.as_u64()
                .filter(|n| (1..=12).contains(n))
                .ok_or("iterations must be 1..12")
        })?
    } else {
        1
    };
    let tree = match reference(mesh, r)? {
        Some(t) => t,
        None if optimize => RTree::bulk_load(diagnostics::triangles(mesh, &faces)?),
        None => return Err("expected frozen reference".into()),
    };
    if tree.size() == 0 {
        return Err("empty surface".into());
    }
    let mut q = quality(mesh, &faces, &reg, Some(&tree), r)?;
    let mut candidate = mesh.clone();
    let mut best = mesh.vertices.clone();
    for _ in 0..steps {
        let mut update = BTreeMap::new();
        for (&i, &t) in &weights {
            let start = mesh.vertices[&i];
            let p = candidate.vertices[&i];
            let aim = if optimize {
                let neighbors = &reg.adj[&i];
                let mean = mul(
                    neighbors
                        .iter()
                        .fold([0.; 3], |p, j| add(p, candidate.vertices[j])),
                    1. / neighbors.len() as f64,
                );
                lerp(p, mean, 0.2)
            } else {
                p
            };
            let d = sub(nearest(&tree, aim), start);
            update.insert(i, add(start, mul(d, t * (limit / length(d).max(limit)))));
        }
        candidate.vertices.extend(update);
        let next = quality(&candidate, &faces, &reg, Some(&tree), r)?;
        if optimize
            && (score(&next) >= score(&q)
                || enforce(&next).is_err()
                || check(&candidate, object).is_err())
        {
            continue;
        }
        if !optimize {
            check(&candidate, object)?;
        }
        q = next;
        best.clone_from(&candidate.vertices);
    }
    enforce(&q)?;
    let changed = weights
        .keys()
        .filter(|i| best[i] != mesh.vertices[i])
        .count();
    mesh.vertices = best;
    Ok(json!({"changed":changed,"quality":q}))
}
