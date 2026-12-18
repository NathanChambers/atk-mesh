use crate::{
    Mesh,
    command_catalog::tool,
    geometry::{add, cross, dot, length, lerp, mul, sub},
    normals::unit,
    objects, subdivision, topology,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

mod field;
mod net;
mod network;
pub(crate) use network::flow::surface as add_flow;
pub(crate) use network::flow::opening_curves;
mod review;
mod seed;
mod solve;
pub(crate) use field::Field;
type P = [f64; 3];

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Model {
    recipe: Value,
    pub(crate) reference: Field,
    reference_guides: Value,
    solution: Value,
    output: Option<Output>,
    dirty: bool,
}

#[derive(Clone, Serialize, Deserialize)]
struct Output {
    object: u64,
    options: Value,
    vertices: Vec<u64>,
    faces: Vec<u64>,
    cage: Cage,
    guides: Value,
}

#[derive(Clone, Default, Serialize, Deserialize)]
struct Cage {
    points: Vec<P>,
    quads: Vec<[usize; 4]>,
    info: Value,
}

impl Cage {
    fn neighbors(&self) -> Vec<BTreeSet<usize>> {
        let mut graph = vec![BTreeSet::new(); self.points.len()];
        for q in &self.quads {
            for i in 0..4 {
                graph[q[i]].insert(q[(i + 1) % 4]);
                graph[q[i]].insert(q[(i + 3) % 4]);
            }
        }
        graph
    }

    fn validate(&self) -> Result<(), String> {
        if self.points.len() > 16000 || self.quads.len() > 16384 || self.quads.is_empty() {
            return Err("expected a nonempty cage of at most 16000 points and 16384 quads".into());
        }
        let mut edges = BTreeSet::new();
        let mut used = BTreeSet::new();
        for q in &self.quads {
            if q.iter().copied().collect::<BTreeSet<_>>().len() != 4 {
                return Err("collapsed quad".into());
            }
            for i in 0..4 {
                if q[i] >= self.points.len() {
                    return Err("invalid cage vertex".into());
                }
                if !edges.insert((q[i], q[(i + 1) % 4])) {
                    return Err(format!(
                        "ambiguous cells near {:?}, reduce spacing",
                        self.points[q[i]]
                    ));
                }
                used.insert(q[i]);
            }
        }
        if used.len() != self.points.len() {
            return Err("unreferenced cage point".into());
        }
        Ok(())
    }
}
impl Model {
    pub(crate) fn conflicts(&self, faces: &BTreeSet<u64>, movable: &BTreeSet<u64>) -> bool {
        let Some(out) = &self.output else {
            return false;
        };
        if out.faces.iter().any(|v| faces.contains(v)) {
            return true;
        }
        let border = &out.cage.info["boundary"];
        out.vertices.iter().any(|v| {
            movable.contains(v)
                && !border
                    .as_array()
                    .is_some_and(|list| list.contains(&json!(v)))
        })
    }
}
impl Output {
    fn intact(&self, m: &Mesh) -> bool {
        let Some(obj) = m.objects.get(&self.object) else {
            return false;
        };
        if self.vertices.len() != self.cage.points.len()
            || self.faces.len() != self.cage.quads.len()
        {
            return false;
        }
        let seed = self.options.get("seed").is_some();
        if !seed && obj.vertices.len() != self.vertices.len() {
            return false;
        }
        for (&id, p) in self.vertices.iter().zip(&self.cage.points) {
            if !obj.vertices.contains(&id) || m.vertices.get(&id) != Some(p) {
                return false;
            }
        }
        for (id, q) in self.faces.iter().zip(&self.cage.quads) {
            if m.faces
                .get(id)
                .is_none_or(|f| f.iter().copied().ne(q.map(|i| self.vertices[i])))
            {
                return false;
            }
        }
        if seed {
            return true;
        }
        m.faces
            .iter()
            .filter(|(_, q)| obj.vertices.contains(&q[0]))
            .count()
            == self.faces.len()
    }
}

pub(super) fn validate(mesh: &Mesh) -> Result<(), String> {
    if mesh.structures.len() > 32 {
        return Err("maximum 32 structures".into());
    }
    let mut claimed = BTreeSet::new();
    for model in mesh.structures.values() {
        model.reference.validate()?;
        if let Some(out) = &model.output {
            out.cage.validate()?;
            for id in &out.faces {
                if !claimed.insert(*id) {
                    return Err("overlapping structural outputs, detach one first".into());
                }
            }
            if out.vertices.iter().collect::<BTreeSet<_>>().len() != out.vertices.len()
                || out.faces.iter().collect::<BTreeSet<_>>().len() != out.faces.len()
            {
                return Err("duplicate structure bindings".into());
            }
        }
    }
    Ok(())
}

fn name(r: &Value) -> Result<&str, String> {
    r["name"]
        .as_str()
        .filter(|n| !n.trim().is_empty() && n.len() <= 96)
        .ok_or("expected structure name".into())
}

fn dependencies(mesh: &Mesh, recipe: &Value, options: &Value) -> Value {
    let mut result = BTreeMap::new();
    let parts = recipe["parts"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|part| part["guide"].as_str());
    let network = options["network"]["guides"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str);
    let seams = options["network"]["charts"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|c| c["edges"].as_array().into_iter().flatten())
        .filter_map(Value::as_str)
        .map(|e| e.strip_prefix('-').unwrap_or(e));
    let flow = options["network"]["flow"]["guides"].as_object()
        .into_iter().flat_map(|names| names.values()).filter_map(Value::as_str);
    for id in parts.chain(network).chain(seams).chain(flow) {
        result.insert(id, mesh.form_guides.get(id));
    }
    json!(result)
}

pub(super) fn tools() -> Vec<Value> {
    [
        ("define_structure","Save an editable continuous reference from bounds and ordered parts in recipe. Optional constraints move permitted supports."),
        ("inspect_structure","List structures or inspect a name, constraints, probes, sections and an annotated SVG slice before meshing."),
        ("preview_structure","Try a recipe or preview the fitted quad cage with options. Returns an executable revision-guarded apply."),
        ("build_structure","Generate a separate production cage using options.spacing, density or a guide network and fit iterations."),
        ("regenerate_structure","Resolve edited guides and rebuild a bound cage. Use center and radius for falloff, pinned IDs to protect vertices. retopology replaces connectivity."),
        ("forget_structure","Detach a saved recipe without changing the object.")
    ].into_iter().map(|(id,description)|{
        let required=if id=="inspect_structure"{vec![]}else if id=="define_structure"{vec!["name","recipe"]}else{vec!["name"]};
        let mut schema=json!({"type":"object","required":required,"properties":{
            "name":{"type":"string"},"revision":{"type":"integer"},"recipe":{"type":"object","description":"bounds [min,max], parts with id and kind volume, depression, box, sheet, fold, ridge, roll or attachment, optional constraints."},
            "options":{"type":"object","description":"spacing, optional density, redistribute, fit (0..8), network {flow} for named arcs and bands (help edge-networks), network {normal,guides,counts,poles,relax_depth} or network {charts:[{id,edges,normal,hit,max_jump,locked}],counts,sampling} or seed {object,faces,origin,normal,up,scale,max_move,falloff}."},
            "charts":{"type":"array","items":{"type":"string"}},"chart":{"type":"string"},"pinned":{"type":"array","items":{"type":"integer"}},"center":{"type":"array"},"radius":{"type":"number"},"retopology":{"type":"boolean"},
            "sections":{"type":"array"},"probes":{"type":"array"},"slice":{"type":"object"},"view":{"type":"object","description":"Shaded field preview with center, normal, up, width and optional size from 32 to 512 pixels."},"include_geometry":{"type":"boolean"}
        }});
        schema["properties"].as_object_mut().unwrap().retain(|key,_| match key.as_str(){
            "name"|"revision"=>true,
            "recipe"=> !matches!(id,"inspect_structure"|"forget_structure"),
            "chart"=>id=="inspect_structure",
            "charts"|"retopology"=>matches!(id,"preview_structure"|"regenerate_structure"),
            "options"|"pinned"|"center"|"radius"|"include_geometry"=>matches!(id,"preview_structure"|"build_structure"|"regenerate_structure"),
            "sections"|"probes"|"slice"|"view"=>matches!(id,"inspect_structure"|"define_structure"|"preview_structure"),
            _=>false,
        });
        tool(id,description,schema)
    }).collect()
}

pub(super) fn query(mesh: &Mesh, r: &Value, revision: u64) -> Result<Value, String> {
    if r["command"] == "inspect_structure" {
        if r.get("chart").is_some() && r.get("name").is_none() {
            return Err("chart inspection requires a structure name".into());
        }
        if r.get("name").is_none() {
            return Ok(
                json!({"revision":revision,"names":mesh.structures.keys().collect::<Vec<_>>()}),
            );
        }
        let m = mesh.structures.get(name(r)?).ok_or("unknown structure")?;
        if r.get("chart").is_some() && m.output.is_none() {
            return Err("chart inspection requires a built cage".into());
        }
        let mut report = review::inspect(&m.reference, r)?;
        report["revision"] = json!(revision);
        report["recipe"] = m.recipe.clone();
        report["solution"] = m.solution.clone();
        report["dirty"] = json!(m.dirty);
        report["reference_guides_changed"] =
            json!(m.reference_guides != dependencies(mesh, &m.recipe, &Value::Null));
        if let Some(out) = &m.output {
            if let Some(k) = r.get("chart") {
                let id = k.as_str().ok_or("expected chart id")?;
                report["chart"] = out.cage.info["charts"]
                    .get(id)
                    .ok_or("unknown chart")?
                    .clone();
            }
            let stale = dependencies(mesh, &m.recipe, &out.options) != out.guides;
            report["output"] = json!({"object":out.object,"options":out.options,"guides_changed":stale,"externally_edited":!out.intact(mesh),"layout":out.cage.info});
        }
        return Ok(report);
    }
    let mut apply = r.clone();
    let id = name(r)?;
    let bound = mesh.structures.get(id).is_some_and(|m| m.output.is_some());
    let command = if r.get("recipe").is_some() && r.get("options").is_none() {
        "define_structure"
    } else if bound {
        "regenerate_structure"
    } else {
        "build_structure"
    };
    if r.get("charts").is_some() && command != "regenerate_structure" {
        return Err("charts require a regeneration preview of a bound network".into());
    }
    apply["command"] = json!(command);
    apply["revision"] = json!(revision);
    let mut scratch = mesh.clone();
    if let Some(recipe) = r.get("recipe") {
        let (field, solution) = solve::resolve(mesh, recipe)?;
        if solution["feasible"] != true {
            let mut report = review::inspect(&field, r)?;
            report["solution"] = solution;
            report["revision"] = json!(revision);
            return Ok(report);
        }
    }
    let mut report = edit(&mut scratch, command, &apply)?;
    report["revision"] = json!(revision);
    report["apply"] = apply;
    Ok(report)
}

pub(super) fn edit(mesh: &mut Mesh, command: &str, r: &Value) -> Result<Value, String> {
    let id = name(r)?;
    let old = mesh.structures.remove(id);
    if command == "forget_structure" {
        if old.is_none() {
            return Err("unknown structure".into());
        }
        return Ok(json!({"forgot":id}));
    }
    if command == "define_structure" && r.get("recipe").is_none() {
        return Err("define_structure requires recipe".into());
    }
    let recipe = r
        .get("recipe")
        .or_else(|| old.as_ref().map(|m| &m.recipe))
        .ok_or("missing recipe")?
        .clone();
    let (reference, solution) = solve::resolve(mesh, &recipe)?;
    if solution["feasible"] != true {
        return Err(format!(
            "constraint conflict, preview_structure for details: {}",
            solution["constraints"]
        ));
    }
    let output = old.and_then(|m| m.output);
    let mut model = Model {
        reference_guides: dependencies(mesh, &recipe, &Value::Null),
        recipe,
        reference,
        solution,
        dirty: output.is_some(),
        output,
    };
    let mut result = if command == "define_structure" {
        review::inspect(&model.reference, r)?
    } else {
        generate(mesh, &mut model, r, command == "regenerate_structure")?
    };
    result["solution"] = model.solution.clone();
    result["name"] = json!(id);
    mesh.structures.insert(id.to_owned(), model);
    validate(mesh)?;
    Ok(result)
}

fn check_geometry(mesh: &Mesh, object: u64) -> Result<(), String> {
    use crate::layout::check;
    check(mesh, object, "base")?;
    crate::layout::check_subdivision(mesh, object)
}

fn generate(mesh: &mut Mesh, m: &mut Model, r: &Value, rebuild: bool) -> Result<Value, String> {
    let old = m.output.take();
    if rebuild != old.is_some() {
        return Err("use build_structure once, then regenerate_structure".into());
    }
    let options = r
        .get("options")
        .or_else(|| old.as_ref().map(|o| &o.options))
        .ok_or("expected options")?
        .clone();
    let spacing = options["spacing"]
        .as_f64()
        .filter(|s| *s > 0.)
        .ok_or("expected positive spacing")?;
    let steps = options.get("fit").map_or(Ok(2), |v| {
        v.as_u64().filter(|s| *s <= 8).ok_or("fit must be 0..8")
    })?;
    let field = &m.reference;
    let retopo = r.get("retopology").map_or(Ok(false), |v| {
        v.as_bool().ok_or("expected retopology boolean")
    })?;
    let selection = r.get("charts");
    if selection.is_some() && (!rebuild || retopo || options["network"].get("charts").is_none()) {
        return Err("charts need a bound multi-chart network with fixed connectivity".into());
    }
    let local = r.get("center").is_some() || r.get("radius").is_some();
    let pins: BTreeSet<u64> = serde_json::from_value(r.get("pinned").cloned().unwrap_or(json!([])))
        .map_err(|_| "expected pinned IDs")?;
    if (local || !pins.is_empty()) && (!rebuild || retopo) && options.get("seed").is_none() {
        return Err("local edits require an existing fixed cage".into());
    }
    if old.as_ref().is_some_and(|o| !o.intact(mesh)) {
        return Err(
            "production cage changed externally. Detach with forget_structure before replacing"
                .into(),
        );
    }
    if let Some(out) = &old {
        if out.options.get("seed") != options.get("seed") {
            return Err("detach before changing seed selection".into());
        }
    }
    if options.get("seed").is_some() {
        if retopo {
            return Err("seed cannot change connectivity".into());
        }
        return seed::generate(mesh, m, r, &options, steps, spacing);
    }
    let guides = dependencies(mesh, &m.recipe, &options);
    let mut cage = if let Some(out) = old.as_ref().filter(|_| !retopo) {
        let editing_flow = out.options["network"]["flow"].is_object()
            && options["network"]["flow"].is_object();
        if (!editing_flow && out.options["network"] != options["network"])
            || out.options["spacing"] != options["spacing"]
            || out.options["density"] != options["density"]
            || out.options["redistribute"] != options["redistribute"]
        {
            return Err("layout changes require retopology:true".into());
        }
        if !pins.is_subset(&mesh.objects[&out.object].vertices) {
            return Err("pin outside structure".into());
        }
        if let Some(network) = options.get("network") {
            let new = network::build(mesh, field, network, spacing)?;
            if new.quads != out.cage.quads {
                return Err("guide connectivity changed, use retopology:true".into());
            }
            if editing_flow {
                let mut layout = new.info.clone();
                if new.points.len() != out.vertices.len() {
                    return Err("flow sample count changed, use retopology:true".into());
                }
                network::flow::bind(&mut layout, &out.vertices);
                if layout["paths"] != out.cage.info["paths"] {
                    return Err("flow path assignments changed, use retopology:true".into());
                }
            }
            new
        } else {
            let mut new = out.cage.clone();
            for p in &mut new.points {
                *p = field.project(*p, spacing * 1.5);
            }
            new
        }
    } else if let Some(network) = options.get("network") {
        network::build(mesh, field, network, spacing)?
    } else {
        net::build(field, &options, spacing)?
    };
    cage.validate()?;
    let mut weights = vec![1.; cage.points.len()];
    if let Some(out) = old.as_ref().filter(|_| !retopo) {
        let mask = if local {
            let c: P =
                serde_json::from_value(r["center"].clone()).map_err(|_| "expected center")?;
            Some((
                c,
                r["radius"]
                    .as_f64()
                    .filter(|v| *v > 0.)
                    .ok_or("expected radius")?,
            ))
        } else {
            None
        };
        for (i, p) in cage.points.iter_mut().enumerate() {
            let start = out.cage.points[i];
            let t = mask.map_or(1., |(c, rad)| (1. - length(sub(start, c)) / rad).max(0.));
            weights[i] = if pins.contains(&out.vertices[i]) {
                0.
            } else {
                t * t * (3. - 2. * t)
            };
            *p = lerp(start, *p, weights[i]);
        }
    }
    if let Some(charts) = cage.info["charts"].as_object() {
        let selected: BTreeSet<String> = match selection {
            Some(v) => serde_json::from_value(v.clone()).map_err(|_| "expected charts array")?,
            None => charts.keys().cloned().collect(),
        };
        if selected.is_empty() || selected.iter().any(|k| !charts.contains_key(k)) {
            return Err("unknown or empty chart selection".into());
        }
        let mut affected = selected.clone();
        if let Some(out) = old.as_ref().filter(|_| !retopo) {
            for (id, seam) in cage.info["seams"].as_object().unwrap() {
                if out.guides[id] != guides[id] {
                    for user in seam["charts"].as_array().unwrap() {
                        affected.insert(user.as_str().unwrap().to_string());
                    }
                }
            }
            for (id, c) in charts {
                let locked = c["locked"] == true;
                if affected.contains(id) && !locked {
                    continue;
                }
                let [a, b]: [usize; 2] = serde_json::from_value(c["range"].clone()).unwrap();
                for &i in cage.quads[a..b].iter().flatten() {
                    if locked
                        && length(sub(cage.points[i], out.cage.points[i])) > field.span() * 1e-8
                    {
                        return Err(format!("locked chart {id} would move"));
                    }
                    weights[i] = 0.;
                    cage.points[i] = out.cage.points[i];
                }
                affected.remove(id);
            }
        }
        for seam in cage.info["seams"].as_object().unwrap().values() {
            for index in seam["indices"].as_array().unwrap() {
                weights[index.as_u64().unwrap() as usize] = 0.;
            }
        }
        cage.info["affected"] = json!(affected);
    }
    if let Some(charts) = cage.info["charts"].as_object() {
        for c in charts.values().filter(|c| c["locked"] == true) {
            let [a, b]: [usize; 2] = serde_json::from_value(c["range"].clone()).unwrap();
            for &i in cage.quads[a..b].iter().flatten() {
                weights[i] = 0.;
            }
        }
    }
    if let Some(anchors) = cage.info["anchors"].as_array() {
        for index in anchors {
            weights[index.as_u64().unwrap() as usize] = 0.;
        }
    }
    let unfitted = cage.points.clone();
    let mut fit = review::fit(field, &mut cage, &weights, steps, spacing)?;
    let object = if let Some(out) = &old {
        out.object
    } else {
        objects::destination_object(mesh, &json!({"name":name(r)?}))?
    };
    let (vertices, faces) = if let Some(out) = old.as_ref().filter(|_| !retopo) {
        for (&v, &p) in out.vertices.iter().zip(&cage.points) {
            mesh.vertices.insert(v, p);
        }
        (out.vertices.clone(), out.faces.clone())
    } else {
        if let Some(out) = old {
            for id in out.faces {
                mesh.faces.remove(&id);
            }
            for id in out.vertices {
                mesh.vertices.remove(&id);
                mesh.selection.remove(&id);
            }
            mesh.objects.get_mut(&object).unwrap().vertices.clear();
        }
        let mut vertices = Vec::new();
        for &p in &cage.points {
            vertices.push(mesh.add_vertex(p)?);
        }
        mesh.objects
            .get_mut(&object)
            .unwrap()
            .vertices
            .extend(vertices.iter().copied());
        let mut faces = Vec::new();
        for q in &cage.quads {
            faces.push(mesh.add_face(q.map(|i| vertices[i]).to_vec())?);
        }
        (vertices, faces)
    };
    topology::validate_topology(mesh)?;
    let fitted = cage.points.clone();
    let mut fraction = 1.;
    for next in [0.5, 0.25, 0.125, 0.] {
        match check_geometry(mesh, object) {
            Ok(()) => break,
            Err(e) if steps == 0 || fit["accepted"] == 0 => return Err(e),
            Err(e) => fit["rejected"] = json!(e),
        }
        fraction = next;
        for (i, &v) in vertices.iter().enumerate() {
            cage.points[i] = lerp(unfitted[i], fitted[i], fraction);
            mesh.vertices.insert(v, cage.points[i]);
        }
        if fraction == 0. {
            check_geometry(mesh, object)?;
        }
    }
    if fraction < 1. {
        let refined = subdivision::refined_positions(&cage.points, &cage.quads)?;
        fit["subdivision_after"] = review::error(field, &refined).1;
    }
    fit["fraction"] = json!(fraction);
    let quality = crate::surface_intent::query(
        mesh,
        &json!({"object":object,"command":"inspect_topology"}),
        0,
    )?;
    if let Some(seams) = cage.info["seams"].as_object_mut() {
        let mut normals: BTreeMap<(usize, usize), P> = BTreeMap::new();
        for q in &cage.quads {
            for i in 0..4 {
                let [a, b, d] = [q[i], q[(i + 1) % 4], q[(i + 3) % 4]];
                normals.insert(
                    (a, b),
                    unit(cross(
                        sub(cage.points[b], cage.points[a]),
                        sub(cage.points[d], cage.points[a]),
                    )),
                );
            }
        }
        for seam in seams.values_mut() {
            let order: Vec<usize> = serde_json::from_value(seam["indices"].clone()).unwrap();
            let mut angles = vec![];
            for w in order.windows(2) {
                if let (Some(a), Some(b)) = (normals.get(&(w[0], w[1])), normals.get(&(w[1], w[0])))
                {
                    angles.push(dot(*a, *b).clamp(-1., 1.).acos().to_degrees());
                }
            }
            if seam["charts"].as_array().unwrap().len() == 2 && angles.len() + 1 != order.len() {
                return Err("unpaired internal seam".into());
            }
            seam["normal_jump_max_degrees"] = json!(angles.into_iter().reduce(f64::max));
            let idx = seam["indices"].as_array().unwrap();
            seam["vertices"] = json!(
                idx.iter()
                    .map(|v| vertices[v.as_u64().unwrap() as usize])
                    .collect::<Vec<_>>()
            );
        }
    }
    network::flow::bind(&mut cage.info, &vertices);
    let local = local || selection.is_some();
    let mut result = json!({"object":object,"vertices":vertices,"faces":faces,"layout":cage.info,"quality":quality,"fit":fit,"partial":local || !pins.is_empty()});
    if r["include_geometry"] == true {
        result["points"] = json!(cage.points);
        result["quads"] = json!(cage.quads);
    }
    m.output = Some(Output {
        object,
        vertices,
        faces,
        options,
        cage,
        guides,
    });
    m.dirty = local || !pins.is_empty();
    Ok(result)
}
