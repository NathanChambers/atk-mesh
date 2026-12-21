use super::Session;
use crate::{base64, workflow};
use serde_json::{Value, json};
use std::path::Path;

impl Session {
    pub(super) fn execute_resources(&mut self, request: &Value) -> Result<Value, String> {
        if request["command"] == "query_resources" {
            return self.workflow.query_resources(request);
        }
        let link = request.get("url").is_some();
        let file = request.get("path").is_some();
        let trace = request.get("session").is_some() || request.get("event").is_some();
        if usize::from(link) + usize::from(file) + usize::from(trace) != 1 {
            return Err("provide one resource source: url, path, or session and event".into());
        }
        let kind = if trace { "capture" } else { "reference" };
        let kind = request
            .get("kind")
            .map(|v| v.as_str().ok_or("kind must be a string"))
            .transpose()?
            .unwrap_or(kind);
        if !matches!(kind, "reference" | "capture" | "image" | "evidence") {
            return Err("unknown resource kind".into());
        }
        if !trace && request.get("capture").is_some() {
            return Err("capture selects an artifact from a recorded event".into());
        }
        if let Some(id) = request.get("object") {
            let id = id.as_u64().ok_or("object must be an ID")?;
            if !trace && self.state["mesh"]["objects"].get(id.to_string()).is_none() {
                return Err("unknown object".into());
            }
        }
        let directory = self.workflow_directory();
        let mut resource = if trace {
            self.cache_recorded_resource(request)?
        } else if link {
            let url = request["url"]
                .as_str()
                .ok_or("url must be an HTTP(S) URL")?;
            let authority = url
                .strip_prefix("https://")
                .or_else(|| url.strip_prefix("http://"))
                .and_then(|rest| rest.split(['/', '?', '#']).next())
                .unwrap_or("");
            if authority.is_empty()
                || url.len() > 8192
                || url.chars().any(|c| c.is_whitespace() || c.is_control())
            {
                return Err("url must be an HTTP(S) URL with a host".into());
            }
            json!({"url":url})
        } else {
            let source = request["path"]
                .as_str()
                .ok_or("path must be a workspace file")?;
            let bytes = workflow::read_workspace_file(directory, source)?;
            let ext = Path::new(source)
                .extension()
                .and_then(|v| v.to_str())
                .unwrap_or("bin");
            let mut resource = workflow::cache_file(directory, &bytes, ext)?;
            resource["source"] = json!({"path":source});
            resource
        };
        resource["kind"] = json!(kind);
        let mut updated = self.workflow.clone();
        let result = updated.add_resource(request, resource)?;
        updated.save(directory)?;
        self.workflow = updated;
        Ok(result)
    }

    fn cache_recorded_resource(&self, request: &Value) -> Result<Value, String> {
        let session = request["session"].as_str().ok_or("session is required")?;
        let event = request["event"]
            .as_u64()
            .ok_or("event must be an integer")?;
        let record = self.read(&format!("/sessions/{session}/events/{event}"))?;
        let command = record["input"]["command"].as_str().unwrap_or("");
        if record["output"]["ok"] != true
            || !matches!(command, "capture" | "compare_reference" | "review_run" | "capture_views")
        {
            return Err(
                "resource trace must name a successful capture, comparison or review run".into(),
            );
        }
        if let Some(object) = request["object"].as_u64() {
            let snapshot = record["summary"]["snapshot"]
                .as_u64()
                .ok_or("recorded snapshot is missing")?;
            let state = self.read(&format!("/sessions/{session}/states/{snapshot}"))?;
            if state["mesh"]["objects"].get(object.to_string()).is_none() {
                return Err("object is missing from the recorded mesh".into());
            }
        }
        let mut result = record["full_output"]["result"].clone();
        let directory = self.workflow_directory();
        let selection = request
            .get("capture")
            .map(|value| value.as_str().ok_or("capture must name an artifact"))
            .transpose()?;
        let mut artifacts = serde_json::Map::new();
        let mut image = |key: &str, view: &mut Value| -> Result<(), String> {
            if let Some(png) = view
                .as_object_mut()
                .and_then(|fields| fields.remove("png_base64"))
            {
                if selection.is_none_or(|selected| selected == key) {
                    let bytes = base64::decode(png.as_str().ok_or("invalid recorded PNG")?)?;
                    let mut item = workflow::cache_file(directory, &bytes, "png")?;
                    for field in ["name", "camera", "tiles"] {
                        if let Some(value) = view.get(field) {
                            item[field] = value.clone();
                        }
                    }
                    artifacts.insert(key.to_owned(), item);
                }
            }
            Ok(())
        };
        image("png", &mut result)?;
        if let Some(views) = result["views"].as_object_mut() {
            for (key, view) in views {
                image(key, view)?;
            }
        }
        if matches!(command, "review_run" | "capture_views") && selection.is_none_or(|key| key == "report") {
            let bytes = serde_json::to_vec_pretty(&result).map_err(|e| e.to_string())?;
            artifacts.insert(
                "report".to_owned(),
                workflow::cache_file(directory, &bytes, "json")?,
            );
        }
        let default = if matches!(command, "review_run" | "capture_views") {
            if artifacts.contains_key("contact_sheet") {
                "contact_sheet"
            } else {
                "neutral"
            }
        } else {
            "png"
        };
        let selected = selection.unwrap_or(default);
        let mut resource = artifacts
            .get(selected)
            .ok_or_else(|| format!("recorded event has no {selected} artifact"))?
            .clone();
        resource["artifacts"] = Value::Object(artifacts);
        resource["revision"] = record["summary"]["revision_after"].clone();
        resource["source"] =
            json!({"session":session,"event":event,"command":command,"capture":selected});
        if command == "review_run" {
            resource["source"]["review"] = json!({"name":result["name"],"preset_version":result["preset_version"],"capture":selected});
        }
        Ok(resource)
    }
}
