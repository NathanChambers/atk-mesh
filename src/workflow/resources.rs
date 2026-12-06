use super::{Workflow, hash_bytes, text};
use serde_json::{Value, json};
use std::fs;
use std::io::Write;
use std::path::Path;

pub(crate) fn resource_tools() -> [Value; 2] {
    let string = json!({"type":"string","minLength":1});
    let object = json!({"type":"integer","minimum":1});
    [
        crate::command_catalog::tool(
            "resource_add",
            "Keep a reference URL, cache a workspace file, or keep images from a recorded capture or saved inspection run. Supply one source: url, path, or session and event. A review run keeps every view and its report unless capture selects a single artifact.",
            json!({
                "type":"object","properties":{"name":string,"description":string,"object":object,"kind":{"enum":["reference","image","capture","evidence"]},"url":string,"path":string,"session":string,"event":{"type":"integer","minimum":0},"capture":string,"view":{"type":"object"},"crop":{"type":"array","minItems":4,"maxItems":4,"items":{"type":"number"}}},
                "oneOf":[{"required":["url"]},{"required":["path"]},{"required":["session","event"]}]
            }),
        ),
        crate::command_catalog::tool(
            "query_resources",
            "Find saved resources, including historical captures, by ID, name, kind or object. Returns paginated items, cached paths and source metadata.",
            json!({
                "type":"object","properties":{"name":string,"id":string,"kind":string,"object":object,"offset":{"type":"integer","minimum":0},"limit":{"type":"integer","minimum":1},"response":{"enum":["full","compact"]}}
            }),
        ),
    ]
}

pub(crate) fn read_workspace_file(directory: &Path, source: &str) -> Result<Vec<u8>, String> {
    let root = directory.canonicalize().map_err(|e| e.to_string())?;
    let path = root
        .join(source)
        .canonicalize()
        .map_err(|e| e.to_string())?;
    if !path.starts_with(&root) || !path.is_file() {
        return Err("resource must be a file inside the workspace".into());
    }
    fs::read(path).map_err(|e| e.to_string())
}

pub(crate) fn cache_file(directory: &Path, bytes: &[u8], extension: &str) -> Result<Value, String> {
    let root = directory.canonicalize().map_err(|e| e.to_string())?;
    let cache = root.join("resources");
    fs::create_dir_all(&cache).map_err(|e| e.to_string())?;
    if !cache
        .canonicalize()
        .map_err(|e| e.to_string())?
        .starts_with(&root)
    {
        return Err("resource cache must be inside the workspace".into());
    }
    let hash = hash_bytes(bytes);
    let extension = extension.to_ascii_lowercase();
    let extension = if !extension.is_empty()
        && extension.len() <= 12
        && extension.bytes().all(|c| c.is_ascii_alphanumeric())
    {
        &extension
    } else {
        "bin"
    };
    let relative = format!("resources/{hash}.{extension}");
    let path = root.join(&relative);
    match fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
    {
        Ok(mut file) => {
            if let Err(error) = file.write_all(bytes) {
                drop(file);
                let _ = fs::remove_file(path);
                return Err(error.to_string());
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
            if read_workspace_file(&root, &relative)? != bytes {
                return Err("existing cached resource has different content".into());
            }
        }
        Err(error) => return Err(error.to_string()),
    }
    Ok(json!({"path":relative,"content_hash":hash,"bytes":bytes.len()}))
}

impl Workflow {
    pub(crate) fn query_resources(&self, request: &Value) -> Result<Value, String> {
        let (offset, limit) = crate::responses::page(request)?;
        let mut items = Vec::new();
        let mut total = 0;
        for resource in self.resources.values().filter(|resource| {
            ["name", "kind", "id", "object"].iter().all(|&key| request.get(key).is_none_or(|filter| filter == &resource[key]))
        }) {
            if total >= offset && items.len() < limit {
                if request["response"] == "full" {
                    items.push(resource.clone());
                } else {
                    let mut item = serde_json::Map::new();
                    for key in ["id", "name", "description", "kind", "object", "url", "path", "revision", "content_hash"] {
                        if let Some(value) = resource.get(key) {
                            item.insert(key.to_owned(), value.clone());
                        }
                    }
                    items.push(Value::Object(item));
                }
            }
            total += 1;
        }
        let next = offset.saturating_add(items.len());
        Ok(json!({"items":items,"total":total,"offset":offset,"next_offset":(next < total).then_some(next)}))
    }

    pub(crate) fn add_resource(
        &mut self,
        request: &Value,
        mut resource: Value,
    ) -> Result<Value, String> {
        for key in ["name", "description"] {
            if request.get(key).is_some() {
                resource[key] = json!(text(request, key)?);
            }
        }
        resource["object"] = request["object"].clone();
        for key in ["view", "crop"] {
            if let Some(value) = request.get(key) {
                resource[key] = value.clone();
            }
        }
        let mut next = self.resources.len() + 1;
        while self.resources.contains_key(&format!("resource-{next}")) {
            next += 1;
        }
        let id = format!("resource-{next}");
        resource["id"] = json!(id);
        self.resources.insert(id, resource.clone());
        Ok(resource)
    }
}
