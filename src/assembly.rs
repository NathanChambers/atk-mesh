use crate::{Mesh, appearance_tools, collections, objects, shaping, topology, uv, vector};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Serialize, Deserialize)]
pub struct Assembly {
    parts: Vec<Part>,
    members: BTreeMap<String, u64>,
    parent: String,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Part {
    role: String,
    #[serde(default)]
    reflected: bool,
    #[serde(default)]
    slot: Option<String>,
    create: Value,
}

impl Assembly {
    fn check(&self, mesh: &Mesh, id: u64) -> Result<(), String> {
        let current = &mesh.collections[&id].objects;
        let known: BTreeSet<_> = self.members.values().copied().collect();
        if &known != current
            || known.len() != self.parts.len()
            || !self.members.contains_key(&self.parent)
        {
            return Err("assembly membership changed; rebuild from original recipe".into());
        }
        for part in &self.parts {
            if !self.members.contains_key(&part.role) {
                return Err("missing assembly role".into());
            }
        }
        Ok(())
    }
}

fn resolve(mesh: &Mesh, id: u64) -> Result<Assembly, String> {
    let collection = mesh
        .collections
        .get(&id)
        .ok_or("unknown assembly collection")?;
    let record = collection
        .assembly
        .as_ref()
        .ok_or("collection has no assembly recipe")?;
    record.check(mesh, id)?;
    Ok(record.clone())
}

fn create(mesh: &mut Mesh, part: &Part, mirror: bool, name: &str) -> Result<(u64, Value), String> {
    let mut step = part.create.clone();
    let command = step["command"]
        .as_str()
        .ok_or("missing part command")?
        .to_owned();
    if step.get("object").is_some() || step.get("objects").is_some() {
        return Err("parts must create new independent objects".into());
    }
    step["name"] = json!(format!("{name} {}", part.role));
    let radial = command == "revolve"
        && matches!(step["axis"].as_str(), Some("Z" | "Y"))
        && step.get("sweep").is_none()
        && step.get("start").is_none()
        && step["segments"].as_u64().is_some_and(|n| n % 2 == 0);
    if mirror && radial {
        for key in ["center", "origin"] {
            if let Some(value) = step.get_mut(key) {
                let mut p = vector(value)?;
                p[0] = -p[0];
                *value = json!(p);
            }
        }
    }
    let previous = mesh.objects.keys().next_back().copied().unwrap_or(0);
    match command.as_str() {
        "revolve" | "extrude_polygon" | "sweep" => shaping::edit(mesh, &command, &step)?,
        "object_create_box" => objects::edit(mesh, &command, &step)?,
        _ => return Err("use revolve, sweep, extrude_polygon or object_create_box".into()),
    };
    let (&id, obj) = mesh.objects.last_key_value().ok_or("no new object")?;
    if id <= previous || obj.vertices.is_empty() {
        return Err("part did not create an object".into());
    }
    if mirror && !radial {
        for v in &obj.vertices {
            mesh.vertices.get_mut(v).ok_or("missing vertex")?[0] *= -1.;
        }
        for face in mesh.faces.values_mut() {
            if obj.vertices.contains(&face[0]) {
                face.reverse();
            }
        }
        mesh.objects.get_mut(&id).unwrap().origin[0] *= -1.;
    }
    Ok((id, step))
}

fn build(mesh: &mut Mesh, r: &Value) -> Result<(u64, Value), String> {
    let name = r["name"].as_str().ok_or("assembly needs a name")?;
    let mut inherited = None;
    let mut parts: Vec<Part> = if let Some(source) = r.get("from") {
        if r.get("parts").is_some() {
            return Err("use parts or from".into());
        }
        let source = resolve(mesh, source.as_u64().ok_or("from requires collection ID")?)?;
        inherited = Some(source.parent);
        source.parts
    } else {
        serde_json::from_value(r["parts"].clone()).map_err(|e| format!("invalid parts: {e}"))?
    };
    if parts.is_empty() || parts.len() > 64 {
        return Err("use 1..64 parts".into());
    }
    let mirror = r
        .get("mirror_x")
        .map(|x| x.as_bool().ok_or("mirror_x must be boolean"))
        .transpose()?
        .unwrap_or(false);
    let mut overrides: BTreeMap<String, Value> =
        serde_json::from_value(r.get("overrides").cloned().unwrap_or(json!({})))
            .map_err(|_| "overrides must map roles to replacement commands")?;
    let mut members = BTreeMap::new();
    let mut steps = vec![];
    for part in &mut parts {
        if part.role.trim().is_empty() || members.contains_key(&part.role) {
            return Err("roles must be unique and nonempty".into());
        }
        let replacement = overrides.remove(&part.role);
        if let Some(command) = replacement {
            part.create = command;
            part.reflected = false;
        } else if mirror {
            part.reflected = !part.reflected;
        }
        let (id, step) = create(mesh, part, part.reflected, name)?;
        members.insert(part.role.clone(), id);
        steps.push(step);
    }
    if !overrides.is_empty() {
        return Err("unknown override role".into());
    }
    let parent = r["parent"]
        .as_str()
        .or(inherited.as_deref())
        .unwrap_or(&parts[0].role)
        .to_owned();
    let objects: Vec<_> = members.values().copied().collect();
    let collection = collections::edit(
        mesh,
        "collection_create",
        &json!({"objects":objects,"name":name}),
    )?;
    let id = collection["collection"]
        .as_u64()
        .ok_or("missing collection")?;
    let record = Assembly {
        parts,
        members,
        parent,
    };
    record.check(mesh, id)?;
    mesh.collections.get_mut(&id).unwrap().assembly = Some(record);
    Ok((id, json!(steps)))
}

fn finish(mesh: &mut Mesh, ids: &[u64], finish: &Value) -> Result<Value, String> {
    let mut targets = BTreeSet::new();
    let mut slots: BTreeMap<String, Vec<u64>> = BTreeMap::new();
    for &id in ids {
        let record = resolve(mesh, id)?;
        for part in record.parts {
            let object = record.members[&part.role];
            if !targets.insert(object) {
                return Err("duplicate assembly target".into());
            }
            if let Some(slot) = part.slot {
                slots.entry(slot).or_default().push(object);
            }
        }
    }
    if let Some(projection) = finish.get("uv") {
        let mode = projection.as_str().ok_or("uv requires mode")?;
        appearance_tools::edit(mesh, "uv_project", &json!({"objects":targets,"mode":mode}))?;
    }
    if let Some(angle) = finish.get("smooth") {
        for id in &targets {
            shaping::edit(mesh, "shade_smooth", &json!({"object":id,"angle":angle}))?;
        }
    }
    let mut assignments = vec![];
    if let Some(mapping) = finish.get("slots") {
        for (slot, texture) in mapping
            .as_object()
            .ok_or("slots must map names to textures")?
        {
            let objects = slots
                .get(slot)
                .ok_or_else(|| format!("unknown slot {slot}"))?;
            assignments.push(json!({"objects":objects,"texture":texture}));
        }
    }
    if !assignments.is_empty() {
        uv::edit(
            mesh,
            "texture_assign_many",
            &json!({"assignments":assignments}),
        )?;
    }
    Ok(json!({"objects":targets,"slots":slots}))
}

fn apply(mesh: &mut Mesh, r: &Value) -> Result<Value, String> {
    match r["action"].as_str() {
        Some("build") => {
            let (id, steps) = build(mesh, r)?;
            let bindings = finish(mesh, &[id], &r["finish"])?;
            Ok(
                json!({"collection":id,"recipe":mesh.collections[&id].assembly,"commands":steps,"bindings":bindings}),
            )
        }
        Some("finish") => {
            let ids: Vec<u64> = serde_json::from_value(r["groups"].clone())
                .map_err(|_| "groups needs collection IDs")?;
            if ids.is_empty() || ids.len() > 128 {
                return Err("use 1..128 groups".into());
            }
            finish(mesh, &ids, &r["finish"])
        }
        Some("rotate") => {
            let id = r["group"].as_u64().ok_or("group needs collection ID")?;
            let record = resolve(mesh, id)?;
            let role = r["pivot"].as_str().unwrap_or(&record.parent);
            let root = record.members.get(role).ok_or("unknown pivot role")?;
            let pivot = mesh.objects[root].origin;
            let angles = vector(&r["value"])?;
            for object in record.members.values() {
                objects::edit(
                    mesh,
                    "object_rotate",
                    &json!({"object":object,"pivot":pivot,"value":r["value"]}),
                )?;
                let child = mesh.objects.get_mut(object).ok_or("missing member")?;
                child.origin = objects::rotate_point(child.origin, pivot, angles);
            }
            Ok(json!({"pivot":pivot,"objects":record.members}))
        }
        _ => Err("use build, finish or rotate".into()),
    }
}

pub(super) fn edit(mesh: &mut Mesh, r: &Value) -> Result<Value, String> {
    let deferred = mesh.defer_validation;
    mesh.defer_validation = true;
    let result = apply(mesh, r);
    mesh.defer_validation = deferred;
    let report = result?;
    topology::validate_topology(mesh)?;
    Ok(report)
}
