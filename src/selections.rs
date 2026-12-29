use crate::{Mesh, construction};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

/// Exact membership, independent of region inheritance and the active selection.
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub(crate) enum Selection {
    Edges {
        edges: Vec<[u64; 2]>,
    },
    Weighted {
        vertices: Vec<u64>,
        weights: Vec<f64>,
    },
    Faces {
        faces: Vec<u64>,
    },
    Vertices {
        vertices: Vec<u64>,
    },
    Path {
        vertices: Vec<u64>,
        closed: bool,
    },
}

pub(super) fn name(request: &Value) -> Result<&str, String> {
    let name = request["name"].as_str().unwrap_or_default();
    if name.trim().is_empty() || name.len() > 128 || name.chars().any(char::is_control) {
        return Err("selection needs a printable name of 1..128 bytes".into());
    }
    Ok(name)
}

fn edges(mesh: &Mesh) -> BTreeSet<(u64, u64)> {
    let mut result = BTreeSet::new();
    for face in mesh.faces.values() {
        for (&a, &b) in face.iter().zip(face.iter().cycle().skip(1)) {
            result.insert((a.min(b), a.max(b)));
        }
    }
    result
}

impl Selection {
    fn check(&self, mesh: &Mesh, edges: &BTreeSet<(u64, u64)>) -> Result<(), String> {
        let ids = match self {
            Self::Edges { edges: selected } => {
                let unique: BTreeSet<_> = selected
                    .iter()
                    .map(|&[a, b]| (a.min(b), a.max(b)))
                    .collect();
                if selected.is_empty() || unique.len() != selected.len() || !unique.is_subset(edges)
                {
                    return Err("expected distinct mesh edges".into());
                }
                return Ok(());
            }
            Self::Weighted { vertices, weights } => {
                if vertices.len() != weights.len()
                    || weights.iter().any(|w| !(0.0..=1.0).contains(w))
                {
                    return Err("expected one weight in 0..1 per vertex".into());
                }
                vertices
            }
            Self::Faces { faces } => faces,
            Self::Vertices { vertices } | Self::Path { vertices, .. } => vertices,
        };
        let distinct: BTreeSet<_> = ids.iter().collect();
        if ids.is_empty() || distinct.len() != ids.len() {
            return Err("selection requires nonempty distinct IDs".into());
        }
        if matches!(self, Self::Faces { .. }) {
            if ids.iter().any(|i| !mesh.faces.contains_key(i)) {
                return Err("selection contains unknown faces".into());
            }
        } else if ids.iter().any(|i| !mesh.vertices.contains_key(i)) {
            return Err("selection contains unknown vertices".into());
        }
        if let Self::Path { closed, .. } = self {
            if ids.len() < if *closed { 3 } else { 2 } {
                return Err("path needs two vertices or three for a closed loop".into());
            }
            let count = if *closed { ids.len() } else { ids.len() - 1 };
            for (&a, &b) in ids.iter().zip(ids.iter().cycle().skip(1)).take(count) {
                if !edges.contains(&(a.min(b), a.max(b))) {
                    return Err(format!("path has no edge {a}-{b}"));
                }
            }
        }
        Ok(())
    }
}

pub(crate) fn reconcile(mesh: &mut Mesh, strict: bool) -> Result<Vec<String>, String> {
    if mesh.named_selections.is_empty() {
        return Ok(vec![]);
    }
    let paths = mesh
        .named_selections
        .values()
        .any(|s| matches!(s, Selection::Path { .. } | Selection::Edges { .. }));
    let edges = if paths { edges(mesh) } else { BTreeSet::new() };
    let mut stale = vec![];
    for (name, selection) in &mesh.named_selections {
        if let Err(error) = selection.check(mesh, &edges) {
            if strict {
                return Err(format!("selection '{name}': {error}"));
            }
            stale.push(name.clone());
        }
    }
    for name in &stale {
        mesh.named_selections.remove(name);
    }
    Ok(stale)
}

pub(crate) fn edit(mesh: &mut Mesh, command: &str, request: &Value) -> Result<Value, String> {
    let key = name(request)?;
    if command == "selection_remove" {
        mesh.named_selections
            .remove(key)
            .ok_or("unknown selection")?;
        return Ok(json!({"removed":key}));
    }
    let kind = request["kind"].as_str().unwrap_or_default();
    if request.get("faces").is_some() && request.get("vertices").is_some() {
        return Err("choose either faces or vertices".into());
    }
    if kind != "path" && request.get("closed").is_some() {
        return Err("closed only applies to paths".into());
    }
    let selection: Selection =
        serde_json::from_value(request.clone()).map_err(|e| e.to_string())?;
    let result = json!({"name":key,"selection":selection});
    mesh.named_selections.insert(key.into(), selection);
    Ok(result)
}

pub(crate) fn query(mesh: &Mesh, request: &Value, revision: u64) -> Result<Value, String> {
    let mut items = BTreeMap::new();
    if request.get("name").is_some() {
        let key = name(request)?;
        let entry = mesh.named_selections.get(key).ok_or("unknown selection")?;
        return Ok(json!({"revision":revision,"name":key,"selection":entry}));
    }
    for (key, selection) in &mesh.named_selections {
        let (kind, count) = match selection {
            Selection::Edges { edges } => ("edges", edges.len()),
            Selection::Weighted { vertices, .. } => ("weighted", vertices.len()),
            Selection::Faces { faces } => ("faces", faces.len()),
            Selection::Vertices { vertices } => ("vertices", vertices.len()),
            Selection::Path { vertices, .. } => ("path", vertices.len()),
        };
        items.insert(key, json!({"kind":kind,"count":count}));
    }
    Ok(json!({"revision":revision,"items":items}))
}

pub(crate) fn resolve(mesh: &Mesh, field: &str, value: &mut Value) -> Result<(), String> {
    let Some(map) = value.as_object() else {
        return Ok(());
    };
    if map.len() != 1 {
        return Ok(());
    }
    if let Some(key) = map.get("region").and_then(Value::as_str) {
        let id = construction::named(mesh, key)?;
        let faces = &mesh.components[&id].faces;
        *value = match field {
            "faces" => json!(faces),
            "vertices" | "pinned" => json!(construction::vertices(mesh, faces)),
            _ => {
                return Err(format!(
                    "region '{key}' is unordered; use a named path for {field}"
                ));
            }
        };
    } else if let Some(key) = map.get("selection").and_then(Value::as_str) {
        let selection = mesh
            .named_selections
            .get(key)
            .ok_or_else(|| format!("unknown selection '{key}'"))?;
        *value = match (selection, field) {
            (Selection::Faces { faces }, "faces") => json!(faces),
            (Selection::Edges { edges }, "edges") => json!(edges),
            (
                Selection::Vertices { vertices } | Selection::Weighted { vertices, .. },
                "vertices" | "pinned",
            ) => json!(vertices),
            (Selection::Path { vertices, .. }, "edge") if vertices.len() == 2 => json!(vertices),
            (
                Selection::Path {
                    vertices,
                    closed: true,
                },
                "loops" | "boundary",
            ) => json!(vertices),
            (Selection::Path { vertices, .. }, "path" | "vertices" | "pinned" | "guides") => {
                json!(vertices)
            }
            _ => return Err(format!("selection '{key}' has the wrong kind for {field}")),
        };
    }
    Ok(())
}

pub(crate) fn expand(mesh: &Mesh, request: &mut Value) -> Result<(), String> {
    for key in ["faces", "vertices", "pinned", "boundary", "path", "edge"] {
        if let Some(value) = request.get_mut(key) {
            resolve(mesh, key, value)?;
        }
    }
    if request["command"] == "sculpt_profile" {
        for stroke in request
            .get_mut("strokes")
            .and_then(Value::as_array_mut)
            .into_iter()
            .flatten()
        {
            if let Some(vertices) = stroke.get_mut("vertices") {
                resolve(mesh, "path", vertices)?;
            }
        }
    }
    for key in ["loops", "guides"] {
        if let Some(items) = request.get_mut(key).and_then(Value::as_array_mut) {
            for item in items {
                resolve(mesh, key, item)?;
            }
        }
    }
    Ok(())
}

pub(crate) fn advertise(tools: &mut Vec<Value>) {
    use crate::command_catalog::tool;
    let name = json!({"type":"string","minLength":1,"maxLength":128});
    let ids = json!({"type":"array","items":{"type":"integer"},"minItems":1});
    tools.push(tool("selection_define","Save exact face IDs, vertices or an ordered edge path. Use {selection:name} in later geometry arguments. See help topic composition.",json!({
        "type":"object","properties":{"name":name,"kind":{"enum":["faces","vertices","path"]},"closed":{"type":"boolean"},"faces":ids,"vertices":ids,"revision":{"type":"integer"}},"required":["name","kind"]
    })));
    tools.push(tool(
        "query_selections",
        "List saved selections or read exact IDs by name.",
        json!({"type":"object","properties":{"name":name,"revision":{"type":"integer"}}}),
    ));
    tools.push(tool("selection_remove","Forget a named selection without changing geometry.",json!({"type":"object","properties":{"name":name,"revision":{"type":"integer"}},"required":["name"]})));

    let named = json!({"type":"object","properties":{"selection":name},"required":["selection"],"additionalProperties":false});
    let region = json!({"type":"object","properties":{"region":name},"required":["region"],"additionalProperties":false});
    for spec in tools {
        let command = spec["name"].as_str().unwrap_or_default().to_owned();
        if matches!(command.as_str(), "batch" | "transaction" | "batch_submit") {
            let description = spec["description"].as_str().unwrap_or_default();
            spec["description"] = json!(format!(
                "{description} Bind steps with as and use {{ref:'name.field'}} in later arguments. See help topic composition."
            ));
        }
        let props = &mut spec["inputSchema"]["properties"];
        if !props.is_object() {
            continue;
        }
        if command == "help" {
            continue;
        }
        if command == "sculpt_profile" {
            let vertices = &mut props["strokes"]["items"]["properties"]["vertices"];
            *vertices = json!({"anyOf":[vertices.take(),named]});
        }
        if matches!(command.as_str(), "move" | "scale" | "rotate") {
            props["vertices"] = ids.clone();
        }
        if command == "thicken" {
            props["faces"] = ids.clone();
        }
        for field in ["faces", "vertices", "pinned", "boundary", "edge", "path"] {
            let Some(schema) = props.get_mut(field) else {
                continue;
            };
            if schema["type"] == "string" || schema["type"] == "integer" {
                continue;
            }
            let mut options = vec![schema.take(), named.clone()];
            if matches!(field, "faces" | "vertices" | "pinned") {
                options.push(region.clone());
            }
            *schema = json!({"anyOf":options});
        }
        for field in ["loops", "guides"] {
            if let Some(items) = props
                .get_mut(field)
                .and_then(|schema| schema.get_mut("items"))
            {
                *items = json!({"anyOf":[items.take(),named]});
            }
        }
    }
}
