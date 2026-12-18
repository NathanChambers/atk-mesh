use crate::{Mesh, command_catalog::tool, geometry::*, patches};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

type Point = [f64; 3];
mod candidates;
pub(crate) use candidates::inspect_turns;
pub(super) mod profile;

pub(super) fn tools() -> Vec<Value> {
    let mut tools = vec![];
    for (name, description, required) in [
        (
            "inspect_edge_flow",
            "Find guide-following chains or loops, alternatives, neighbors and disk options. Use response full to reuse suggested requests.",
            vec!["radius"],
        ),
        (
            "select_guide_band",
            "Return nearby vertex IDs, positions, and incident faces for a guide radius in metres.",
            vec!["radius"],
        ),
        (
            "align_to_guide",
            "Move an ordered connected chain or loop along a guide with a per-vertex distance limit.",
            vec!["vertices", "max_move"],
        ),
        (
            "preview_patch",
            "Preview a disk reroute with guide, weighted ridges with ridge_patch, or a nested opening with opening_guides. Returns ordered boundaries, positions and polygons without editing.",
            vec!["faces"],
        ),
        (
            "reroute_edge_flow",
            "Replace a disk with a quad grid following an open guide. Preview using preview_patch first.",
            vec!["faces"],
        ),
    ] {
        let mut schema = json!({"type":"object","properties":{"object":{"type":"integer"},"guide":{"type":"string"},"revision":{"type":"integer"}},"required":["object","guide"]});
        for key in required {
            schema["required"].as_array_mut().unwrap().push(json!(key));
            schema["properties"][key] = match key {
                "vertices" | "faces" => json!({"type":"array","items":{"type":"integer"}}),
                _ => json!({"type":"number","exclusiveMinimum":0}),
            };
        }
        if name == "align_to_guide" {
            for key in ["fade_start", "fade_end"] {
                schema["properties"][key] = json!({"type":"number","minimum":0,"description":"Smoothly taper movement to zero at this end over this chain distance in metres."});
            }
            schema["properties"]["blend_vertices"] = json!({"type":"array","items":{"type":"integer"},"description":"Explicit off-chain immediate neighbors to follow half the mean adjacent displacement."});
            schema["properties"]["strength"] =
                json!({"type":"number","exclusiveMinimum":0,"maximum":1});
        }
        if name == "preview_patch" || name == "reroute_edge_flow" {
            schema["properties"]["anchors"] = json!({"type":"array","minItems":2,"maxItems":2,"items":{"type":"integer"}});
            schema["properties"]["rows"] = json!({"type":"integer","default":2,"description":"Even number of rows across the guide"});
        }
        if name == "preview_patch" {
            schema["required"] = json!(["object","faces"]);
            schema["properties"]["fit_sheet"] = json!({"type":"boolean","description":"Fit support and sections, compare valid quad layouts and return an executable apply plan for ridge_patch.sheet. Optional sheet.charts controls attachment, rear, rim and front row counts."});
            schema["properties"]["feature"]=json!({"type":"string","description":"Save a ridge patch recipe and original host for regeneration."});
            schema["properties"]["opening_guides"] = json!({"type":"array","minItems":1,"items":{"type":["string","object"]},"description":"Closed guide names or flow curves from outer to inner. See edge-networks."});
            schema["properties"]["ridge_patch"] = json!({"type":"object","required":["normal","up","spacing"],"description":"Weighted paths on a disk, or sheet with outline, release, center, inset and columns for a partially attached flap. Paths take guide, height, optional signed curl and join_start/join_end outside sheet mode. Fields take center, radii, depth and tilt. For broad support use guide_fields with open side-peak-top ridge or valley guide names."});
            schema["properties"]["guide_sampling"] = json!({"enum":["radial","landmarks"]});
            schema["properties"]["boundary"] = json!({"type":"array","items":{"type":"integer"}});
        }
        tools.push(tool(name, description, schema));
    }
    tools
}

struct Path {
    points: Vec<Point>,
    lengths: Vec<f64>,
    closed: bool,
}

impl Path {
    fn read(mesh: &Mesh, r: &Value) -> Result<Self, String> {
        let name = r["guide"].as_str().ok_or("guide name required")?;
        let guide = mesh.form_guides.get(name).ok_or("unknown form guide")?;
        let mut samples = guide.samples();
        if guide.closed {
            samples.push(samples[0]);
        }
        Self::from_samples(samples, guide.closed)
    }

    fn from_samples(samples: Vec<Point>, closed: bool) -> Result<Self, String> {
        let mut points = vec![];
        let mut lengths = vec![];
        let mut total = 0.;
        for p in samples {
            if let Some(&previous) = points.last() {
                let distance = length(sub(p, previous));
                if distance < 1e-12 {
                    continue;
                }
                total += distance;
            }
            points.push(p);
            lengths.push(total);
        }
        if points.len() < 2 {
            return Err("guide needs two distinct points".into());
        }
        Ok(Self {
            points,
            lengths,
            closed,
        })
    }

    fn at(&self, t: f64) -> Point {
        let distance = t * self.lengths.last().unwrap();
        let i = self
            .lengths
            .partition_point(|&v| v < distance)
            .clamp(1, self.points.len() - 1);
        let fraction = (distance - self.lengths[i - 1]) / (self.lengths[i] - self.lengths[i - 1]);
        lerp(self.points[i - 1], self.points[i], fraction)
    }

    fn nearest(&self, p: Point) -> (f64, Point) {
        let (distance, tangent, _, _) = self.project(p);
        (distance, tangent)
    }

    fn project(&self, p: Point) -> (f64, Point, Point, f64) {
        let mut best = (f64::INFINITY, [0.; 3], [0.; 3], 0.);
        for (i, line) in self.points.windows(2).enumerate() {
            let axis = sub(line[1], line[0]);
            let t = (dot(sub(p, line[0]), axis) / dot(axis, axis)).clamp(0., 1.);
            let offset = sub(p, lerp(line[0], line[1], t));
            let distance = length(offset);
            if distance < best.0 {
                let arc = self.lengths[i] + t * (self.lengths[i+1] - self.lengths[i]);
                best = (distance, axis, offset, arc);
            }
        }
        best
    }
}

fn positive(r: &Value, key: &str) -> Result<f64, String> {
    r[key]
        .as_f64()
        .filter(|v| *v > 0.)
        .ok_or_else(|| format!("positive {key} required"))
}

fn scope(mesh: &Mesh, r: &Value) -> Result<BTreeSet<u64>, String> {
    let id = r["object"].as_u64().ok_or("object required")?;
    let object = mesh.objects.get(&id).ok_or("unknown object")?;
    Ok(object.vertices.iter().copied().collect())
}

fn edges(face: &[u64]) -> impl Iterator<Item = (u64, u64)> + '_ {
    face.iter()
        .copied()
        .zip(face.iter().copied().cycle().skip(1))
}

pub(super) fn inspect(mesh: &Mesh, r: &Value, revision: u64) -> Result<Value, String> {
    let path = Path::read(mesh, r)?;
    let radius = positive(r, "radius")?;
    let mut selected = BTreeMap::new();
    let vertices = scope(mesh, r)?;
    for &id in &vertices {
        let point = mesh.vertices[&id];
        let (d, _) = path.nearest(point);
        if d <= radius {
            selected.insert(id, point);
        }
    }
    let mut faces = vec![];
    let mut seen = BTreeSet::new();
    let mut report = vec![];
    for (&id, face) in &mesh.faces {
        if !face.iter().all(|v| vertices.contains(v)) {
            continue;
        }
        if face.iter().any(|v| selected.contains_key(v)) {
            faces.push(id);
        }
        if r["command"] == "select_guide_band" {
            continue;
        }
        for (a, b) in edges(face) {
            if !seen.insert((a.min(b), a.max(b))) {
                continue;
            }
            let p = mesh.vertices[&a];
            let q = mesh.vertices[&b];
            let (distance, tangent) = path.nearest(lerp(p, q, 0.5));
            if distance > radius {
                continue;
            }
            let edge = sub(q, p);
            if length(edge) < 1e-12 {
                continue;
            }
            let cosine = dot(edge, tangent).abs() / (length(edge) * length(tangent));
            let angle = cosine.min(1.).acos().to_degrees();
            report.push(json!({"vertices":[a,b],"distance":distance,"angle_deg":angle}));
        }
    }
    let ids: Vec<_> = selected.keys().collect();
    let mut result = json!({"revision":revision,"vertices":ids,"positions":selected,"faces":faces,"edges":report});
    if r["command"] == "inspect_edge_flow" {
        result["closed"] = json!(path.closed);
        result["candidates"] = candidates::find(mesh, r, revision, &path, &selected, radius);
        result["hint"] = json!(
            "Use response: full for ordered IDs and reusable requests. If no path spans the guide, widen the radius or shorten the guide."
        );
    }
    Ok(result)
}

fn fade_length(r: &Value, key: &str) -> Result<f64, String> {
    let Some(value) = r.get(key) else {
        return Ok(0.);
    };
    value
        .as_f64()
        .filter(|x| *x >= 0.)
        .ok_or_else(|| format!("{key} must be a nonnegative distance"))
}

fn fade(distance: f64, width: f64) -> f64 {
    if width == 0. {
        return 1.;
    }
    let t = (distance / width).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

pub(super) fn align(mesh: &mut Mesh, r: &Value) -> Result<Value, String> {
    let path = Path::read(mesh, r)?;
    let start = fade_length(r, "fade_start")?;
    let end = fade_length(r, "fade_end")?;
    if path.closed && (start > 0. || end > 0.) {
        return Err("endpoint fades require an open guide".into());
    }
    let cap = positive(r, "max_move")?;
    let strength = match r.get("strength") {
        None => 1.,
        Some(_) => positive(r, "strength")?,
    };
    if strength > 1. {
        return Err("strength exceeds one".into());
    }
    let mut ids: Vec<u64> =
        serde_json::from_value(r["vertices"].clone()).map_err(|_| "ordered vertices required")?;
    let scope = scope(mesh, r)?;
    let unique: BTreeSet<_> = ids.iter().copied().collect();
    if ids.len() < 2 || ids.len() != unique.len() || !unique.is_subset(&scope) {
        return Err("select distinct vertices on the object".into());
    }
    let links: BTreeSet<_> = mesh.faces.values().flat_map(|f| edges(f)).collect();
    if path.closed {
        if ids.len() < 3 {
            return Err("a loop needs at least three vertices".into());
        }
        ids.push(ids[0]);
    }
    let mut lengths = vec![0.];
    for pair in ids.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        if !links.contains(&(a, b)) && !links.contains(&(b, a)) {
            return Err(format!("missing edge {a}-{b}"));
        }
        let distance = length(sub(mesh.vertices[&a], mesh.vertices[&b]));
        if distance < 1e-12 {
            return Err("zero length edge".into());
        }
        lengths.push(lengths.last().unwrap() + distance);
    }
    let total = *lengths.last().unwrap();
    if path.closed {
        ids.pop();
    }
    let mut offsets = BTreeMap::new();
    for (&id, s) in ids.iter().zip(lengths) {
        let delta = sub(path.at(s / total), mesh.vertices[&id]);
        let d = length(delta);
        let weight = fade(s, start) * fade(total - s, end);
        let step = if d > 1e-12 {
            mul(delta, strength.min(cap / d) * weight)
        } else {
            [0.; 3]
        };
        offsets.insert(id, step);
    }
    let blend: BTreeSet<u64> = match r.get("blend_vertices") {
        Some(value) => {
            serde_json::from_value(value.clone()).map_err(|_| "invalid blend_vertices")?
        }
        None => BTreeSet::new(),
    };
    if !blend.is_disjoint(&unique) || !blend.is_subset(&scope) {
        return Err("blend vertices must be off the chain and on the same object".into());
    }
    let mut adjacent = BTreeMap::<u64, BTreeSet<u64>>::new();
    for (a, b) in links {
        for (i, j) in [(a, b), (b, a)] {
            if blend.contains(&i) && unique.contains(&j) {
                adjacent.entry(i).or_default().insert(j);
            }
        }
    }
    for &id in &blend {
        let connected = adjacent
            .get(&id)
            .ok_or_else(|| format!("blend vertex {id} is not edge-adjacent to the chain"))?;
        let sum = connected
            .iter()
            .fold([0.; 3], |acc, i| add(acc, offsets[i]));
        offsets.insert(id, mul(sum, 0.5 / connected.len() as f64));
    }
    let mut changed = vec![];
    for (id, step) in offsets {
        if length(step) > 1e-12 {
            let point = mesh.vertices.get_mut(&id).unwrap();
            *point = add(*point, step);
            changed.push(id);
        }
    }
    Ok(json!({"moved":changed.len(),"chain":ids,"changed_vertices":changed}))
}

pub(super) fn route(mesh: &mut Mesh, r: &Value) -> Result<Value, String> {
    if let Some(option) = r.get("fit_sheet") {
        if option.as_bool().ok_or("fit_sheet must be boolean")? {
            return patches::fit_sheet(mesh,r);
        }
    }
    if r.get("opening_guides").is_some() || r.get("ridge_patch").is_some() {
        if r["command"] != "preview_patch" || ["guide","rows","anchors"].iter().any(|key| r.get(*key).is_some()) {
            return Err("preview an opening separately from a guide reroute".into());
        }
        let disk = patches::inspect(mesh, r, 0)?;
        let mut plan = r.clone();
        if plan.get("boundary").is_none() {
            plan["boundary"] = disk["boundary"].clone();
        }
        plan.as_object_mut().unwrap().remove("fit_sheet");
        plan["command"] = json!("replace_patch");
        let mut result = patches::replace(mesh, &plan)?;
        result["boundary_positions"] = disk["boundary_positions"].clone();
        result["interior"] = json!(result["created_vertices"].as_array().unwrap().iter()
            .map(|id| mesh.vertices[&id.as_u64().unwrap()]).collect::<Vec<_>>());
        result["polygons"] = json!(result["created_faces"].as_array().unwrap().iter()
            .map(|id| &mesh.faces[&id.as_u64().unwrap()]).collect::<Vec<_>>());
        result["apply"] = plan;
        return Ok(result);
    }
    let path = Path::read(mesh, r)?;
    if path.closed {
        return Err("grid rerouting needs an open guide. For a closed loop use the candidate disk with inspect_patch and replace_patch".into());
    }
    let disk = patches::inspect(mesh, r, 0)?;
    let boundary: Vec<u64> =
        serde_json::from_value(disk["boundary"].clone()).map_err(|_| "invalid perimeter")?;
    let n = boundary.len();
    let rows = match r.get("rows") {
        None => 2,
        Some(v) => v.as_u64().ok_or("integer rows required")? as usize,
    };
    if n % 2 != 0 || rows < 2 || rows % 2 != 0 || rows >= n / 2 || n / 2 - rows < 2 {
        return Err("need even perimeter, even rows >= 2 and at least two columns".into());
    }
    let columns = n / 2 - rows;
    if columns * rows > 4096 {
        return Err("grid exceeds 4096 faces".into());
    }
    let point = |i: usize| mesh.vertices[&boundary[i % n]];
    let score =
        |i: usize| length(sub(point(i), path.at(0.))) + length(sub(point(i + n / 2), path.at(1.)));
    let mut choices: Vec<_> = (0..n).map(|i| (i, score(i))).collect();
    choices.sort_by(|a,b| a.1.total_cmp(&b.1));
    let start = if let Some(anchors) = r.get("anchors") {
        let [a,b]: [u64; 2] = serde_json::from_value(anchors.clone()).map_err(|_| "anchors requires two vertex IDs")?;
        (0..n).find(|&i| boundary[i] == a && boundary[(i+n/2)%n] == b)
            .ok_or("anchors must be opposite vertices of the inspected perimeter")?
    } else {
        if choices[1].1 <= choices[0].1 * (1. + 1e-9) {
            let options = choices.iter().take(2).map(|&(i,_)| [boundary[i],boundary[(i+n/2)%n]]).collect::<Vec<_>>();
            return Err(format!("ambiguous guide endpoints. Specify one ordered pair of anchors from {options:?}"));
        }
        choices[0].0
    };
    // The first anchor lies halfway along the final side of the wound grid.
    // Advance to corner zero so the middle row runs from start to its opposite.
    let base = start + rows / 2;
    let corners = [
        base,
        base + columns,
        base + columns + rows,
        base + 2 * columns + rows,
    ]
    .map(|i| boundary[i % n]);
    let mut interior = vec![];
    for row in 1..rows {
        for col in 1..columns {
            let u = col as f64 / columns as f64;
            let ridge = path.at(u);
            let bottom = point(base + col);
            let top = point(base + n - rows - col);
            let weight = row.abs_diff(rows / 2) as f64 / (rows / 2) as f64;
            interior.push(lerp(
                ridge,
                if row < rows / 2 { bottom } else { top },
                weight,
            ));
        }
    }
    let plan = json!({"object":r["object"],"faces":disk["faces"],"boundary":boundary,"grid_corners":corners,"grid_interior":interior,"curved_quads":true});
    let distances = [length(sub(point(start), path.at(0.))), length(sub(point(start + n/2), path.at(1.)))];
    let mut result = patches::replace(mesh, &plan)?;
    result["anchors"] = json!([boundary[start], boundary[(start + n / 2) % n]]);
    result["anchor_distances"] = json!(distances);
    result["grid_corners"] = json!(corners);
    if r["command"] == "preview_patch" {
        let faces: Vec<u64> =
            serde_json::from_value(result["created_faces"].clone()).map_err(|_| "missing faces")?;
        let polygons: Vec<_> = faces.iter().map(|id| &mesh.faces[id]).collect();
        let mut apply = r.clone();
        apply.as_object_mut().unwrap().remove("fit_sheet");
        apply["command"] = json!("reroute_edge_flow");
        result["apply"] = apply;
        result["polygons"] = json!(polygons);
        result["interior"] = json!(interior);
        result["boundary_positions"] = disk["boundary_positions"].clone();
    }
    Ok(result)
}
