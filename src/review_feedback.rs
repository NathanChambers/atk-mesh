use super::{file, model_revision, now, write_capture};
use serde_json::{Value, json};
use std::fs;
use std::path::Path;

const MAX_BYTES: usize = 2 * 1024 * 1024;

fn read(path: &Path) -> Result<Value, String> {
    let meta = fs::symlink_metadata(path).map_err(|e| e.to_string())?;
    if !meta.is_file() || meta.len() > MAX_BYTES as u64 {
        return Err("Invalid review file".into());
    }
    let bytes = fs::read(path).map_err(|e| e.to_string())?;
    let item: Value = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    if item["schema"] != 1 || !item["history"].is_array() {
        return Err("Unsupported review file".into());
    }
    Ok(item)
}

fn response(root: &Path, mut item: Value, detail: bool, media: bool) -> Value {
    let session = item["session"].as_str().unwrap_or_default();
    let current = model_revision(root, session).ok();
    item["stale"] = json!(current.as_ref() != Some(&item["context"]["revision"]));
    if !detail {
        return json!({
            "id":item["id"], "session":item["session"], "recording":item["recording"],
            "at_ms":item["at_ms"], "created":item["created"], "comment":item["comment"],
            "status":item["status"], "version":item["version"], "stale":item["stale"],
            "selected_objects":item["context"]["selected_objects"], "rect":item["rect"]
        });
    }
    if !media {
        item.as_object_mut().unwrap().remove("image");
    }
    item
}

fn list(root: &Path, dir: &Path, request: &Value) -> Result<Value, String> {
    let mut items = Vec::new();
    if !dir.exists() {
        return Ok(json!([]));
    }
    for entry in fs::read_dir(dir).map_err(|e| e.to_string())? {
        let path = entry.map_err(|e| e.to_string())?.path();
        if path.extension().and_then(|s| s.to_str()) != Some("json") {
            continue;
        }
        let item = read(&path)?;
        if request
            .get("session")
            .is_some_and(|s| s != &item["session"])
        {
            continue;
        }
        if request.get("status").is_some_and(|s| s != &item["status"]) {
            continue;
        }
        items.push(response(root, item, false, false));
    }
    items.sort_by_key(|i| (i["created"].as_u64(), i["at_ms"].as_u64()));
    Ok(Value::Array(items))
}

fn create(root: &Path, request: &Value) -> Result<Value, String> {
    let context = &request["context"];
    let session = context["session"]
        .as_str()
        .ok_or("Missing review session")?;
    if model_revision(root, session)? != context["revision"] {
        return Err("Model changed. Capture a new view before sending.".into());
    }
    let comment = request["comment"].as_str().unwrap_or_default().trim();
    if comment.is_empty() || comment.chars().count() > 2000 {
        return Err("Enter a comment of 1 to 2000 characters".into());
    }
    let recording = request["recording"]
        .as_str()
        .ok_or("Missing recording ID")?;
    file(root, recording)?;
    let end = request["at_ms"].as_u64().ok_or("Missing comment time")?;
    let frames = request["frames"].as_array().ok_or("Missing timeline")?;
    if frames.is_empty() || frames.len() > 600 || !context["state"].is_object() {
        return Err("Invalid timeline or viewer state".into());
    }
    let mut previous = 0;
    for frame in frames {
        let time = frame["ms"].as_u64().ok_or("Missing frame time")?;
        if time < previous || time > end || !frame["state"]["camera"].is_object() {
            return Err("Invalid frame order or camera".into());
        }
        previous = time;
    }
    if !request["rect"].is_null() {
        let [x, y, right, bottom]: [f64; 4] = serde_json::from_value(request["rect"].clone())
            .map_err(|_| "Expected normalized rectangle")?;
        if x < 0.0 || y < 0.0 || x >= right || y >= bottom || right > 1.0 || bottom > 1.0 {
            return Err("Rectangle must fit the captured viewport".into());
        }
    }
    let image = request["image"].as_str().ok_or("Missing annotated frame")?;
    if !image.starts_with("data:image/jpeg;base64,") {
        return Err("Expected a JPEG frame".into());
    }
    Ok(json!({
        "schema":1,"id":request["id"],"session":session,"context":context,"recording":recording,
        "created":now(),"at_ms":end,"comment":comment,"rect":request["rect"],"image":image,
        "frames":frames,"status":"queued","version":1,"history":[]
    }))
}

fn transition(root: &Path, item: &mut Value, request: &Value, action: &str) -> Result<(), String> {
    if request["version"] != item["version"] {
        return Err("Feedback changed. Refresh the queue before retrying.".into());
    }
    let note = request["note"].as_str().unwrap_or_default().trim();
    if note.chars().count() > 2000 || (matches!(action, "submit" | "reply") && note.is_empty()) {
        return Err("Submit and reply require a note. Notes are limited to 2000 characters.".into());
    }
    let current = item["status"].as_str().unwrap_or_default().to_owned();
    let next = match (Some(current.as_str()), action) {
        (Some(status), "reply") => status,
        (Some("queued"), "claim") => "claimed",
        (Some("claimed"), "release") => "queued",
        (Some("claimed"), "submit") => "review",
        (Some("review"), "accept") => "accepted",
        (Some("review" | "accepted"), "reopen") => "queued",
        _ => return Err("Invalid transition for this feedback status".into()),
    };
    let session = item["session"].as_str().ok_or("Missing session")?;
    let revision = model_revision(root, session)?;
    let event = json!({"action":action,"note":note,"at":now(),"revision":revision});
    let history = item["history"].as_array_mut().ok_or("Missing history")?;
    history.push(event);
    let version = history.len() + 1;
    item["version"] = json!(version);
    item["status"] = json!(next);
    Ok(())
}

pub fn run(root: &Path, request: &Value) -> Result<Value, String> {
    let root = root.canonicalize().map_err(|e| e.to_string())?;
    let mut dir = root.clone();
    for part in [".mesh", "review-feedback"] {
        dir.push(part);
        if let Ok(metadata) = fs::symlink_metadata(&dir) {
            if !metadata.is_dir() || metadata.is_symlink() {
                return Err("Review storage must be a project directory".into());
            }
        }
    }
    let action = request["action"]
        .as_str()
        .ok_or("Expected a review action")?;
    if action == "list" {
        return list(&root, &dir, request);
    }
    let id = request["id"].as_str().ok_or("Expected feedback ID")?;
    let path = file(&dir, id)?;
    if action == "get" {
        return Ok(response(
            &root,
            read(&path)?,
            true,
            request["media"] == true,
        ));
    }
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let lock = fs::File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join("queue.lock"))
        .map_err(|e| e.to_string())?;
    lock.try_lock()
        .map_err(|_| "Feedback queue busy. Retry shortly.")?;
    let item = if action == "create" {
        if path.exists() {
            let existing = read(&path)?;
            let same = [
                "recording",
                "comment",
                "context",
                "frames",
                "at_ms",
                "rect",
                "image",
            ]
            .iter()
            .all(|key| existing[*key] == request[*key]);
            if same {
                return Ok(response(&root, existing, false, false));
            }
            return Err("Feedback ID already used".into());
        }
        create(&root, request)?
    } else {
        let mut item = read(&path)?;
        transition(&root, &mut item, request, action)?;
        item
    };
    let bytes = serde_json::to_vec(&item).map_err(|e| e.to_string())?;
    let limit = if action == "create" {
        MAX_BYTES - 128 * 1024
    } else {
        MAX_BYTES
    };
    if bytes.len() > limit {
        return Err("Recording too large. Use a shorter segment.".into());
    }
    write_capture(&path, &bytes)?;
    Ok(response(&root, item, false, false))
}
