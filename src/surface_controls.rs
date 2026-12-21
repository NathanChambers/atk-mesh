use crate::{
    Mesh, form_guides,
    geometry::{add, dot, length, mul, sub},
    grab::Dab,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

type Point = [f64; 3];
type Ids = BTreeSet<u64>;

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Control {
    definition: Definition,
    bands: BTreeMap<String, Ids>,
    pairs: Vec<[u64; 2]>,
    topology: String,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Definition {
    bands: BTreeMap<String, Scope>,
    #[serde(default)]
    pinned: Vec<String>,
    #[serde(default)]
    pairs: Vec<[u64; 2]>,
    #[serde(default)]
    seams: Vec<Seam>,
    #[serde(default)]
    dimensions: Vec<Dimension>,
    #[serde(default)]
    links: Vec<Link>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Seam {
    bands: [String; 2],
    max_gap: f64,
}

impl Seam {
    fn match_pairs(
        &self,
        mesh: &Mesh,
        bands: &BTreeMap<String, Ids>,
    ) -> Result<Vec<[u64; 2]>, String> {
        use rstar::{RTree, primitives::GeomWithData};
        let [left, right] = &self.bands;
        let a = bands
            .get(left)
            .ok_or_else(|| format!("unknown seam band {left}"))?;
        let b = bands
            .get(right)
            .ok_or_else(|| format!("unknown seam band {right}"))?;
        if self.max_gap <= 0. || !a.is_disjoint(b) {
            return Err("seams need distinct nonoverlapping bands and a positive max_gap".into());
        }
        let index = |ids: &Ids| {
            RTree::bulk_load(
                ids.iter()
                    .map(|id| GeomWithData::new(mesh.vertices[id], *id))
                    .collect(),
            )
        };
        let first = index(a);
        let second = index(b);
        let mut pairs = vec![];
        for id in b {
            let point = mesh.vertices[id];
            let Some(nearest) = first.nearest_neighbor(point) else {
                continue;
            };
            let other = mesh.vertices[&nearest.data];
            if length(sub(point, other)) > self.max_gap {
                continue;
            }
            if second
                .nearest_neighbor(other)
                .is_some_and(|item| item.data == *id)
            {
                pairs.push([nearest.data, *id]);
            }
        }
        if pairs.is_empty() {
            return Err(format!("no mutual seam matches for {left} and {right}"));
        }
        Ok(pairs)
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Scope {
    objects: Ids,
    #[serde(default)]
    vertices: Option<Value>,
    #[serde(default)]
    bounds: Option<[Point; 2]>,
    #[serde(default)]
    mirror_x: bool,
    #[serde(default)]
    rings: usize,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Station {
    guide: String,
    point: usize,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Link {
    #[serde(default)]
    shared: Vec<Station>,
    guide: String,
    point: usize,
    band: String,
    radii: Point,
    #[serde(default)]
    opposite: Option<String>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Dimension {
    vertices: [u64; 2],
    target: f64,
    tolerance: f64,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum Step {
    Grab {
        band: String,
        dabs: Vec<Dab>,
    },
    Translate {
        band: String,
        delta: Point,
        #[serde(default)]
        radius: f64,
    },
    Taper {
        band: String,
        axis: String,
        center: Point,
        profile: Vec<[f64; 3]>,
    },
    Guide {
        guide: String,
        point: usize,
        delta: Point,
    },
}

fn reflected([x, y, z]: Point) -> Point {
    [-x, y, z]
}

impl Scope {
    fn select(&self, mesh: &Mesh) -> Result<Ids, String> {
        if self.objects.is_empty() || self.rings > 32 {
            return Err("a band needs objects and at most 32 adjacency rings".into());
        }
        let mut allowed = Ids::new();
        for id in &self.objects {
            let object = mesh
                .objects
                .get(id)
                .ok_or_else(|| format!("missing scope object {id}"))?;
            allowed.extend(&object.vertices);
        }
        let mut ids = if let Some(source) = &self.vertices {
            let mut value = source.clone();
            crate::selections::resolve(mesh, "vertices", &mut value)?;
            let mut seeds: Ids = serde_json::from_value(value)
                .map_err(|_| "expected vertex IDs or a named selection or region")?;
            if !seeds.is_subset(&allowed) {
                return Err("vertex outside band objects".into());
            }
            if self.mirror_x {
                let key = |p: Point| p.map(|x| if x == 0. { 0 } else { x.to_bits() });
                let mut opposite = BTreeMap::<_, Vec<u64>>::new();
                for id in &allowed {
                    opposite
                        .entry(key(mesh.vertices[id]))
                        .or_default()
                        .push(*id);
                }
                for id in seeds.clone() {
                    let p = reflected(mesh.vertices[&id]);
                    if p[0] == 0. {
                        continue;
                    }
                    let Some([mirror]) = opposite.get(&key(p)).map(Vec::as_slice) else {
                        return Err(format!(
                            "missing or ambiguous mirrored vertex {id}; use a mirrored box for asymmetric topology"
                        ));
                    };
                    seeds.insert(*mirror);
                }
            }
            seeds
        } else {
            allowed.clone()
        };
        if let Some([low, high]) = self.bounds {
            if (0..3).any(|i| low[i] > high[i]) {
                return Err("inverted band bounds".into());
            }
            let inside = |p: Point| (0..3).all(|i| low[i] <= p[i] && p[i] <= high[i]);
            ids.retain(|id| {
                let p = mesh.vertices[id];
                inside(p) || self.mirror_x && inside(reflected(p))
            });
        }
        if ids.is_empty() {
            return Err("empty band".into());
        }
        for _ in 0..self.rings {
            let mut next = ids.clone();
            for face in mesh.faces.values() {
                for (&a, &b) in face.iter().zip(face.iter().cycle().skip(1)) {
                    if ids.contains(&a) && allowed.contains(&b) {
                        next.insert(b);
                    }
                    if ids.contains(&b) && allowed.contains(&a) {
                        next.insert(a);
                    }
                }
            }
            if next == ids {
                break;
            }
            ids = next;
        }
        Ok(ids)
    }
}

impl Definition {
    fn topology(&self, mesh: &Mesh) -> Result<String, String> {
        // Hash incidence and ownership, never the coordinates being edited.
        let objects: Ids = self
            .bands
            .values()
            .flat_map(|s| s.objects.iter().copied())
            .collect();
        let mut ids = Ids::new();
        let mut words = Vec::new();
        for id in objects {
            let object = mesh
                .objects
                .get(&id)
                .ok_or_else(|| format!("missing object {id}"))?;
            words.extend([id, object.vertices.len() as u64]);
            words.extend(&object.vertices);
            ids.extend(&object.vertices);
        }
        for (face, path) in &mesh.faces {
            if path.first().is_some_and(|id| ids.contains(id)) {
                words.extend([*face, path.len() as u64]);
                words.extend(path);
            }
        }
        Ok(crate::workflow::hash_byte_sequence(
            words.into_iter().flat_map(u64::to_le_bytes),
        ))
    }

    fn bind(self, mesh: &Mesh) -> Result<Control, String> {
        if !(1..=64).contains(&self.bands.len())
            || self.links.len() > 256
            || self.pairs.len() > 16384
            || self.seams.len() > 32
            || self.dimensions.len() > 256
        {
            return Err(
                "control requires 1..64 bands, at most 256 links and dimensions and 16384 pairs"
                    .into(),
            );
        }
        let mut bands = BTreeMap::new();
        for (name, scope) in &self.bands {
            if name.trim().is_empty() {
                return Err("empty band name".into());
            }
            let vertices = scope
                .select(mesh)
                .map_err(|e| format!("band {name}: {e}"))?;
            bands.insert(name.clone(), vertices);
        }
        let topology = self.topology(mesh)?;
        let mut pairs = self.pairs.clone();
        for seam in &self.seams {
            pairs.extend(seam.match_pairs(mesh, &bands)?);
            if pairs.len() > 16384 {
                return Err("too many seam pairs; narrow the bands".into());
            }
        }
        let control = Control {
            definition: self,
            bands,
            pairs,
            topology,
        };
        control.validate(mesh)?;
        control.check_dimensions(mesh)?;
        Ok(control)
    }
}

impl Control {
    fn pins(&self) -> Ids {
        self.definition
            .pinned
            .iter()
            .flat_map(|key| self.bands[key].iter().copied())
            .collect()
    }

    fn validate(&self, mesh: &Mesh) -> Result<(), String> {
        for key in &self.definition.pinned {
            if !self.bands.contains_key(key) {
                return Err(format!("unknown pinned band {key}"));
            }
        }
        for (name, scope) in &self.definition.bands {
            let ids = self.bands.get(name).ok_or("missing bound band")?;
            if ids.is_empty()
                || ids.iter().any(|id| {
                    !scope.objects.iter().any(|obj| {
                        mesh.objects
                            .get(obj)
                            .is_some_and(|o| o.vertices.contains(id))
                    })
                })
            {
                return Err(format!("band {name} lost vertices"));
            }
        }
        if self.bands.len() != self.definition.bands.len() {
            return Err("band count changed".into());
        }
        let mut used = Ids::new();
        for pair in &self.pairs {
            for id in pair {
                if !used.insert(*id) || !self.bands.values().any(|band| band.contains(id)) {
                    return Err(format!("seam vertex {id} must be in a band and used once"));
                }
            }
        }
        for link in &self.definition.links {
            if !self.bands.contains_key(&link.band) || link.radii.iter().any(|r| *r <= 0.) {
                return Err(format!("invalid link for {}", link.guide));
            }
            let get = |name: &str| {
                mesh.form_guides
                    .get(name)
                    .and_then(|g| g.points.get(link.point))
                    .copied()
                    .ok_or_else(|| format!("missing station {} on {name}", link.point))
            };
            let point = get(&link.guide)?;
            for station in &link.shared {
                let other = mesh
                    .form_guides
                    .get(&station.guide)
                    .and_then(|guide| guide.points.get(station.point))
                    .ok_or("missing shared station")?;
                if *other != point {
                    return Err(format!("shared station conflict: {}", station.guide));
                }
            }
            if let Some(other) = &link.opposite {
                if other == &link.guide || length(sub(reflected(point), get(other)?)) > 1e-8 {
                    return Err(format!("inconsistent mirrored guide {other}"));
                }
            }
        }
        Ok(())
    }

    fn check(&self, mesh: &Mesh) -> Result<(), String> {
        if self.definition.topology(mesh)? != self.topology {
            return Err("stale control after topology change; preview then rebind".into());
        }
        self.validate(mesh)
    }

    fn check_dimensions(&self, mesh: &Mesh) -> Result<(), String> {
        for dim in &self.definition.dimensions {
            let [a, b] = dim.vertices;
            let distance = length(sub(
                *mesh.vertices.get(&a).ok_or("missing dimension anchor")?,
                *mesh.vertices.get(&b).ok_or("missing dimension anchor")?,
            ));
            if dim.target < 0.
                || dim.tolerance < 0.
                || (distance - dim.target).abs() > dim.tolerance
            {
                return Err(format!(
                    "dimension conflict {a}-{b}: {distance} outside {} ± {}",
                    dim.target, dim.tolerance
                ));
            }
        }
        Ok(())
    }

    fn summary(&self) -> Value {
        let counts: BTreeMap<_, _> = self
            .bands
            .iter()
            .map(|(name, band)| (name, band.len()))
            .collect();
        json!({"counts":counts,"pinned":self.pins().len(),"seam_pairs":self.pairs.len(),"links":self.definition.links})
    }
}

impl Control {
    fn band(&self, name: &str) -> Result<&Ids, String> {
        self.bands
            .get(name)
            .ok_or_else(|| format!("missing band {name}"))
    }

    fn grab(&self, mesh: &mut Mesh, name: &str, dabs: &[Dab]) -> Result<(), String> {
        if dabs.is_empty()
            || dabs.len() > 256
            || dabs.iter().any(|d| d.radii.iter().any(|x| *x <= 0.))
        {
            return Err("expected 1..256 brushes with positive radii".into());
        }
        let ids = self.band(name)?;
        for id in ids {
            let point = mesh.vertices.get_mut(id).ok_or("stale band")?;
            let delta = dabs
                .iter()
                .fold([0.; 3], |sum, d| add(sum, d.offset(*point)));
            *point = add(*point, delta);
        }
        Ok(())
    }

    fn apply(&self, mesh: &mut Mesh, steps: Vec<Step>) -> Result<Value, String> {
        if steps.is_empty() || steps.len() > 64 {
            return Err("provide 1..64 surface control steps".into());
        }
        let pins = self.pins();
        let before = mesh.vertices.clone();
        for step in steps {
            match step {
                Step::Grab { band, dabs } => self.grab(mesh, &band, &dabs)?,
                Step::Translate {
                    band,
                    delta,
                    radius,
                } => {
                    let ids = self.band(&band)?;
                    for obj in &self.definition.bands[&band].objects {
                        let members = &mesh.objects[obj].vertices;
                        let seeds: Ids = ids.intersection(members).copied().collect();
                        if seeds.is_empty() {
                            continue;
                        }
                        let fixed: Ids = pins.intersection(members).copied().collect();
                        crate::surface::shape_region(
                            mesh,
                            &json!({"object":obj,"vertices":seeds,"pinned":fixed,"radius":radius,"delta":delta}),
                        )?;
                    }
                }
                Step::Taper {
                    band,
                    axis,
                    center,
                    profile,
                } => {
                    let keep = std::mem::replace(&mut mesh.selection, self.band(&band)?.clone());
                    let result = crate::shaping::edit(
                        mesh,
                        "taper",
                        &json!({"axis":axis,"center":center,"profile":profile}),
                    );
                    mesh.selection = keep;
                    result?;
                }
                Step::Guide {
                    guide,
                    point,
                    delta,
                } => {
                    let link = self
                        .definition
                        .links
                        .iter()
                        .find(|link| link.guide == guide && link.point == point)
                        .ok_or("station not linked to this control")?;
                    self.shift(mesh, link, delta)?;
                }
            }
            self.constrain(mesh, &before, &pins);
        }
        self.finish(mesh, &before)
    }

    fn shift(&self, mesh: &mut Mesh, link: &Link, delta: Point) -> Result<(), String> {
        let center = mesh.form_guides[&link.guide].points[link.point];
        let target = add(center, delta);
        mesh.form_guides.get_mut(&link.guide).unwrap().points[link.point] = target;
        if let Some(other) = &link.opposite {
            mesh.form_guides.get_mut(other).unwrap().points[link.point] = reflected(target);
        }
        for station in &link.shared {
            mesh.form_guides.get_mut(&station.guide).unwrap().points[station.point] = target;
        }
        self.grab(
            mesh,
            &link.band,
            &[Dab {
                center,
                delta,
                radii: link.radii,
                mirror_x: link.opposite.is_some(),
            }],
        )
    }

    fn constrain(&self, mesh: &mut Mesh, before: &BTreeMap<u64, Point>, pins: &Ids) {
        for id in pins {
            mesh.vertices.insert(*id, before[id]);
        }
        for &[a, b] in &self.pairs {
            let da = sub(mesh.vertices[&a], before[&a]);
            let db = sub(mesh.vertices[&b], before[&b]);
            if da == db {
                continue;
            }
            let delta = if pins.contains(&a) || pins.contains(&b) {
                [0.; 3]
            } else {
                mul(add(da, db), 0.5)
            };
            mesh.vertices.insert(a, add(before[&a], delta));
            mesh.vertices.insert(b, add(before[&b], delta));
        }
    }

    fn finish(&self, mesh: &Mesh, before: &BTreeMap<u64, Point>) -> Result<Value, String> {
        self.validate(mesh)?;
        self.check_dimensions(mesh)?;
        let mut moved = Ids::new();
        let mut maximum = 0.0_f64;
        for (id, p) in &mesh.vertices {
            if before[id] == *p {
                continue;
            }
            let distance = length(sub(*p, before[id]));
            if !distance.is_finite() {
                return Err("invalid displacement".into());
            }
            maximum = maximum.max(distance);
            moved.insert(*id);
        }
        if moved.is_empty() {
            return Err("no movement: check band, pins and falloff".into());
        }
        for (&id, face) in &mesh.faces {
            if face.iter().any(|v| moved.contains(v)) {
                crate::diagnostics::triangle_indices(mesh, id, face)?;
            }
        }
        Ok(
            json!({"moved_vertices":moved.len(),"max_displacement":maximum,"binding":self.summary()}),
        )
    }
}

fn check_ownership(mesh: &Mesh, name: &str, control: &Control) -> Result<(), String> {
    let mut stations = BTreeSet::new();
    for (key, item) in mesh
        .surface_controls
        .iter()
        .filter(|(key, _)| key.as_str() != name)
        .map(|(k, c)| (k.as_str(), c))
        .chain([(name, control)])
    {
        for link in &item.definition.links {
            let direct = std::iter::once((&link.guide, link.point));
            let mirror = link.opposite.iter().map(|g| (g, link.point));
            let shared = link.shared.iter().map(|s| (&s.guide, s.point));
            for (guide, index) in direct.chain(mirror).chain(shared) {
                if !stations.insert((guide, index)) {
                    return Err(format!("guide station conflict {guide}[{index}] in {key}"));
                }
            }
        }
    }
    Ok(())
}

pub(super) fn guide_edit(mesh: &mut Mesh, command: &str, request: &Value) -> Result<Value, String> {
    let name = request["name"].as_str().unwrap_or_default();
    let mut bound = Vec::new();
    for (key, control) in &mesh.surface_controls {
        if control.definition.links.iter().any(|l| {
            l.guide == name
                || l.opposite.as_deref() == Some(name)
                || l.shared.iter().any(|s| s.guide == name)
        }) {
            if command == "form_guide_remove" {
                return Err(format!("guide is bound to {key}; remove the control first"));
            }
            control.check(mesh)?;
            bound.push(control.clone());
        }
    }
    if bound.is_empty() {
        return form_guides::edit(mesh, command, request);
    }
    let before = mesh.form_guides[name].points.clone();
    let mut result = form_guides::edit(mesh, command, request)?;
    let after = mesh.form_guides[name].points.clone();
    if before.len() != after.len() {
        return Err("linked guide station count changed; detach and rebind".into());
    }
    let mut changes = vec![];
    for control in bound {
        let positions = mesh.vertices.clone();
        let mut changed = false;
        for link in &control.definition.links {
            if link.guide == name && before[link.point] != after[link.point] {
                mesh.form_guides.get_mut(name).unwrap().points[link.point] = before[link.point];
                control.shift(mesh, link, sub(after[link.point], before[link.point]))?;
                changed = true;
            }
        }
        control.validate(mesh)?;
        if changed {
            control.constrain(mesh, &positions, &control.pins());
            changes.push(control.finish(mesh, &positions)?);
        }
    }
    result["surface_changes"] = json!(changes);
    Ok(result)
}

fn parse(value: &Value) -> Result<Definition, String> {
    serde_json::from_value(value.clone()).map_err(|e| format!("invalid control definition: {e}"))
}

pub(super) fn edit(mesh: &mut Mesh, r: &Value) -> Result<Value, String> {
    let name = crate::selections::name(r)?;
    let current = mesh.surface_controls.get(name);
    let action = r["action"]
        .as_str()
        .ok_or("action must be define, apply, rebind or remove")?;
    if r.get("preview").is_some() {
        return Err("use query_surface_controls for membership or transaction with commit:false for a deformation preview".into());
    }
    if action == "remove" {
        mesh.surface_controls
            .remove(name)
            .ok_or("unknown surface control")?;
        return Ok(json!({"removed":name}));
    }
    let control = match action {
        "define" => {
            if current.is_some() {
                return Err("control exists; use rebind".into());
            }
            if mesh.surface_controls.len() >= 128 {
                return Err("control limit reached".into());
            }
            parse(&r["definition"])?.bind(mesh)?
        }
        "rebind" => {
            let previous = current.ok_or("unknown surface control")?;
            let spec = if let Some(value) = r.get("definition") {
                parse(value)?
            } else {
                previous.definition.clone()
            };
            spec.bind(mesh)?
        }
        "apply" => {
            if r.get("definition").is_some() {
                return Err("use rebind to replace a definition".into());
            }
            let saved = current.ok_or("unknown surface control")?;
            saved.check(mesh)?;
            saved.clone()
        }
        _ => return Err("unknown surface control action".into()),
    };
    check_ownership(mesh, name, &control)?;
    let mut result = if let Some(steps) = r.get("steps") {
        let parsed =
            serde_json::from_value(steps.clone()).map_err(|e| format!("invalid steps: {e}"))?;
        control.apply(mesh, parsed)?
    } else {
        if action == "apply" {
            return Err("apply requires steps".into());
        }
        control.summary()
    };
    result["name"] = json!(name);
    mesh.surface_controls.insert(name.into(), control);
    Ok(result)
}

pub(super) fn query(mesh: &Mesh, r: &Value, revision: u64) -> Result<Value, String> {
    let name = r["name"].as_str();
    if name.is_none() && r.get("definition").is_none() {
        let names: Vec<_> = mesh.surface_controls.keys().collect();
        return Ok(json!({"revision":revision,"names":names}));
    }
    let preview;
    let control = if let Some(value) = r.get("definition") {
        preview = parse(value)?.bind(mesh)?;
        check_ownership(mesh, name.unwrap_or(""), &preview)?;
        &preview
    } else {
        mesh.surface_controls
            .get(name.unwrap())
            .ok_or("unknown surface control")?
    };
    let mut result = match control.check(mesh) {
        Ok(()) => control.summary(),
        Err(reason) => json!({"stale":true,"reason":reason}),
    };
    if let Some(band) = r.get("band") {
        let ids = control.band(band.as_str().ok_or("band must be a name")?)?;
        result["vertices"] = crate::responses::slice(&json!(ids), r)?;
    }
    if r["response"] == "full" {
        result["definition"] = json!(control.definition);
        result["pairs"] = json!(control.pairs);
    }
    result["revision"] = json!(revision);
    Ok(result)
}

// Samples on each side run from the boundary into the panel. The two inward
// tangents should oppose each other. Curvature vectors are direction invariant.
fn section(mesh: &Mesh, ids: [u64; 3]) -> Result<(Point, Point, Point), String> {
    let [a, b, c] = ids;
    let point = |id| {
        mesh.vertices
            .get(&id)
            .copied()
            .ok_or_else(|| format!("unknown section vertex {id}"))
    };
    let first = point(a)?;
    let middle = point(b)?;
    let last = point(c)?;
    let u = sub(middle, first);
    let v = sub(last, middle);
    let s = length(u);
    let t = length(v);
    if s <= 1e-12 || t <= 1e-12 || a == c {
        return Err("degenerate section samples".into());
    }
    let velocity = mul(u, 1. / s);
    let acceleration = mul(sub(mul(v, 1. / t), velocity), 2. / (s + t));
    let tangent = sub(velocity, mul(acceleration, s / 2.));
    let speed = length(tangent);
    let unit = mul(tangent, 1. / speed);
    let curve = mul(
        sub(acceleration, mul(unit, dot(unit, acceleration))),
        1. / (speed * speed),
    );
    Ok((first, unit, curve))
}

pub(super) fn continuity(mesh: &Mesh, r: &Value, revision: u64) -> Result<Value, String> {
    let rows: Vec<[[u64; 3]; 2]> = serde_json::from_value(r["sections"].clone())
        .map_err(|_| "sections are pairs of three vertex IDs, rim first")?;
    if !(1..=512).contains(&rows.len()) {
        return Err("provide 1..512 sections".into());
    }
    let mut gaps = [f64::INFINITY, 0.0_f64];
    let mut angle = 0.0_f64;
    let mut bend = 0.0_f64;
    let mut samples = Vec::new();
    for [left, right] in rows {
        let (a, u, k) = section(mesh, left)?;
        let (b, v, j) = section(mesh, right)?;
        let gap = length(sub(a, b));
        let degrees = (-dot(u, v)).clamp(-1., 1.).acos().to_degrees();
        let deviation = length(sub(k, j));
        gaps[0] = gaps[0].min(gap);
        gaps[1] = gaps[1].max(gap);
        angle = angle.max(degrees);
        bend = bend.max(deviation);
        samples.push(json!({"gap":gap,"tangent_degrees":degrees,"curvature_delta":deviation}));
    }
    let mut report = crate::responses::slice(&Value::Array(samples), r)?;
    report["revision"] = json!(revision);
    report["gap_range"] = json!(gaps);
    report["max_tangent_degrees"] = json!(angle);
    report["max_curvature_delta"] = json!(bend);
    report["units"] =
        json!("world metres, degrees and inverse metres; local three-point estimates");
    Ok(report)
}
