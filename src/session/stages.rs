use super::Session;
use crate::{diagnostics, objects, vector, workflow};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

fn name(request: &Value) -> Result<&str, String> {
    request["name"]
        .as_str()
        .filter(|s| !s.trim().is_empty() && s.len() <= 128 && !s.chars().any(char::is_control))
        .ok_or("stage needs a printable name of 1..128 bytes".into())
}

fn fingerprints(report: &Value) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    if let Some(entries) = report["fixed_views"].as_array() {
        for (index, entry) in entries.iter().enumerate() {
            let frame = &report["views"][format!("view_{}", index + 1)];
            if let (Some(key), Some(data)) = (entry["name"].as_str(), frame["png_base64"].as_str())
            {
                map.insert(key.into(), workflow::hash_bytes(data.as_bytes()));
            }
        }
    }
    map
}

// Permit only position edits. A new mesh field is compared automatically.
fn moved_objects(previous: &Value, current: &Value) -> Option<BTreeSet<u64>> {
    let a = previous.as_object()?;
    let b = current.as_object()?;
    let geometry = |key: &str| matches!(key, "vertices" | "objects" | "selection");
    for key in a.keys().chain(b.keys()) {
        if !geometry(key) && a.get(key) != b.get(key) {
            return None;
        }
    }
    let old = previous["objects"].as_object()?;
    let new = current["objects"].as_object()?;
    if old.len() != new.len() {
        return None;
    }
    let positions = previous["vertices"].as_object()?;
    let now = current["vertices"].as_object()?;
    if positions.len() != now.len() {
        return None;
    }
    let mut changed = BTreeSet::new();
    for (id, object) in old {
        let other = new.get(id)?;
        let mut affected = object["origin"] != other["origin"];
        if object != other {
            let mut expected = object.clone();
            expected["origin"] = other["origin"].clone();
            if expected != *other {
                return None;
            }
        }
        for vertex in object["vertices"].as_array()? {
            let key = vertex.as_u64()?.to_string();
            if positions.get(&key)? != now.get(&key)? {
                affected = true;
            }
        }
        if affected {
            changed.insert(id.parse().ok()?);
        }
    }
    Some(changed)
}

impl Session {
    fn stage_guard(&self, r: &Value) -> Result<(), String> {
        if r["revision"].as_u64() != Some(self.document.revision()) {
            return Err(
                "missing or stale revision; query_mesh objects before saving or restoring".into(),
            );
        }
        Ok(())
    }

    pub(super) fn save_stage(
        &mut self,
        meta: &Value,
        request: &Value,
        review: Option<(&Value, &Value)>,
    ) -> Result<Value, String> {
        self.stage_guard(request)?;
        let key = name(meta)?;
        if self.workflow.stages.contains_key(key) {
            return Err("stage already exists; use a new revision name".into());
        }
        if self.workflow.stages.len() >= 256 {
            return Err("stage limit reached".into());
        }
        let mut record = json!({"name":key,"revision":self.document.revision()});
        for field in ["inputs", "evidence"] {
            if let Some(value) = meta.get(field) {
                let links: Vec<String> = serde_json::from_value(value.clone())
                    .map_err(|_| format!("{field} requires string links"))?;
                if links.len() > 64 || links.iter().any(|s| s.len() > 1024) {
                    return Err("use at most 64 short links".into());
                }
                record[field] = value.clone();
            }
        }
        for field in ["variant", "next"] {
            if let Some(value) = meta.get(field) {
                if value.as_str().is_none_or(|s| s.len() > 2048) {
                    return Err(format!("invalid {field}"));
                }
                record[field] = value.clone();
            }
        }
        if let Some((preset, report)) = review {
            record["preset"] = preset.clone();
            record["review"] = report["name"].clone();
            record["frames"] = json!(fingerprints(report));
            record["findings"] = report["defects"]["total"].clone();
            record["complete"] = report["defects"]["complete"].clone();
            record["export"] = report["export_verification"]["status"].clone();
            record["session"] = json!(self.id);
            record["event"] = json!(self.command_id + 1);
        }
        let bytes = serde_json::to_vec(&self.document.execute(json!({"command":"save"}))?)
            .map_err(|e| e.to_string())?;
        record["project"] = workflow::cache_file(self.workflow_directory(), &bytes, "json")?;
        let mut workflow = self.workflow.clone();
        workflow.stages.insert(key.into(), record.clone());
        workflow.save(self.workflow_directory())?;
        self.workflow = workflow;
        Ok(record)
    }

    fn stage_project(&self, record: &Value) -> Result<Value, String> {
        let file = &record["project"];
        let path = file["path"].as_str().ok_or("missing stage path")?;
        let bytes = workflow::read_workspace_file(self.workflow_directory(), path)?;
        if file["content_hash"] != workflow::hash_bytes(&bytes) {
            return Err("stage content changed".into());
        }
        serde_json::from_slice(&bytes).map_err(|e| e.to_string())
    }

    pub(super) fn model_stage(&mut self, r: &Value) -> Result<Value, String> {
        let revision = self.document.revision();
        match r["action"].as_str() {
            Some("save") => self.save_stage(r, r, None),
            Some("list") => {
                let mut items = Vec::new();
                for stage in self.workflow.stages.values() {
                    items.push(json!({
                        "name":stage["name"],"revision":stage["revision"],
                        "variant":stage["variant"],"next":stage["next"]
                    }));
                }
                Ok(json!({"revision":revision,"stages":crate::responses::slice(&json!(items),r)?}))
            }
            Some("show" | "restore") => {
                let record = self.workflow.stages.get(name(r)?).ok_or("unknown stage")?;
                if r["action"] == "show" {
                    return Ok(json!({"revision":revision,"stage":record}));
                }
                self.stage_guard(r)?;
                let project = self.stage_project(record)?;
                self.document
                    .execute(json!({"command":"load","project":project,"revision":revision}))?;
                Ok(
                    json!({"revision":self.document.revision(),"restored":record["name"],"variant":record["variant"],"next":record["next"]}),
                )
            }
            _ => Err("use list, show, save or restore".into()),
        }
    }

    pub(super) fn review_scope(
        &self,
        r: &Value,
        mut preset: Value,
    ) -> Result<(Value, Option<Value>), String> {
        let Some(since) = r.get("since") else {
            return Ok((preset, None));
        };
        let key = since.as_str().ok_or("since needs a stage name")?;
        if r.get("checkpoint").is_some() || r.get("compare_event").is_some() {
            return Err("use a full review for checkpoint or compare_event".into());
        }
        let full = |reason: &str| Some(json!({"mode":"full","since":key,"reason":reason}));
        if preset["defects"] != json!({"spatial":true}) {
            let mut options = preset["defects"].as_object().cloned().unwrap_or_default();
            for key in [
                "faces",
                "object",
                "objects",
                "region",
                "include_neighbors",
                "offset",
            ] {
                options.remove(key);
            }
            options.insert("spatial".into(), json!(true));
            preset["defects"] = Value::Object(options);
            return Ok((preset, full("custom or missing spatial coverage")));
        }
        let Some(record) = self.workflow.stages.get(key) else {
            return Ok((preset, full("unknown stage")));
        };
        if record["review"] != r["name"] || record["preset"] != preset {
            return Ok((preset, full("review settings changed")));
        }
        if record["complete"] != true || record["findings"] != 0 {
            return Ok((preset, full("requires a clean full spatial baseline")));
        }
        let Some(entries) = preset["views"].as_array() else {
            return Ok((preset, full("no named cameras")));
        };
        self.check_references(&preset["views"])?;
        let Ok(project) = self.stage_project(record) else {
            return Ok((preset, full("checkpoint unavailable")));
        };
        let Some(ids) = moved_objects(&project["mesh"], &self.state["mesh"]) else {
            return Ok((preset, full("topology, appearance or other state changed")));
        };
        if ids.is_empty() {
            return Ok((preset, full("no localized position changes")));
        }
        let mut views = Vec::new();
        let mut skipped = Vec::new();
        for view in entries {
            let visibility = view.get("visibility").unwrap_or(&preset["visibility"]);
            let solo = visibility["solo_objects"].as_array();
            let independent = solo.is_some_and(|objects| {
                !objects.is_empty()
                    && objects
                        .iter()
                        .all(|id| id.as_u64().is_some_and(|id| !ids.contains(&id)))
            });
            if independent
                && visibility.get("solo_collections").is_none()
                && view.get("reference").is_none()
                && view.get("form_guides").is_none()
                && preset.get("landmark_pairs").is_none()
            {
                skipped.push(&view["name"]);
            } else {
                views.push(view.clone());
            }
        }
        if views.is_empty() {
            return Ok((preset, full("no matching views")));
        }
        let coverage = json!({"mode":"scoped","since":key,"objects":ids,"skipped_views":skipped,"neighbors":"all","export":preset.get("export").is_some()});
        preset["views"] = json!(views);
        preset["defects"] = json!({"objects":ids,"include_neighbors":true,"spatial":true});
        Ok((preset, Some(coverage)))
    }

    pub(super) fn compare_stage(
        &self,
        report: &mut Value,
        mut coverage: Value,
    ) -> Result<(), String> {
        if coverage["mode"] == "scoped" {
            let key = coverage["since"].as_str().ok_or("missing stage name")?;
            let prior = &self.workflow.stages[key]["frames"];
            let changed: Vec<_> = fingerprints(report)
                .into_iter()
                .filter_map(|(k, v)| (prior[&k] != v).then_some(k))
                .collect();
            coverage["changed_views"] = json!(changed);
        }
        report["coverage"] = coverage;
        Ok(())
    }

    pub(super) fn check_motion(&self, r: &Value) -> Result<Value, String> {
        let id = r["object"].as_u64().ok_or("motion requires object ID")?;
        let source = &self.document.mesh;
        let obj = source.objects.get(&id).ok_or("unknown moving object")?;
        let pivot = r
            .get("pivot")
            .map(vector)
            .transpose()?
            .unwrap_or(obj.origin);
        let samples = r["angles"]
            .as_array()
            .filter(|s| (1..=24).contains(&s.len()))
            .ok_or("supply 1..24 XYZ rotations")?;
        let mut mesh = source.clone();
        let mut rows = Vec::new();
        for value in samples {
            let angles = vector(value)?;
            for v in &obj.vertices {
                mesh.vertices
                    .insert(*v, objects::rotate_point(source.vertices[v], pivot, angles));
            }
            let report = diagnostics::inspect(
                &mesh,
                &json!({"object":id,"include_neighbors":true,"limit":8}),
                self.document.revision(),
            )?;
            rows.push(json!({"angles":angles,"complete":report["complete"],"findings":report["total"],"items":report["items"]}));
        }
        Ok(json!({"object":id,"pivot":pivot,"samples":rows,"continuous":false}))
    }
}
