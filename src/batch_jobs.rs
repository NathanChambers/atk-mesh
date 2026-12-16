use crate::{ViewerUpdates, WorkspaceHost, validate_batch};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Instant;

#[derive(Default)]
struct Activity {
    active: Option<String>,
    finished_at: Option<Instant>,
}

pub(crate) struct Jobs {
    directory: PathBuf,
    activity: Arc<Mutex<Activity>>,
}

impl Jobs {
    pub(crate) fn new(workspace: &Path) -> Self {
        Self {
            directory: workspace.join("batch-jobs"),
            activity: Arc::new(Mutex::new(Activity::default())),
        }
    }

    pub(crate) fn activity(&self) -> (bool, Option<Instant>) {
        let activity = self.activity.lock().unwrap_or_else(|error| error.into_inner());
        (activity.active.is_some(), activity.finished_at)
    }

    pub(crate) fn route(
        &self,
        method: &str,
        body: &[u8],
        host: &Arc<Mutex<WorkspaceHost>>,
        updates: &Arc<ViewerUpdates>,
        closing: bool,
    ) -> Result<Value, String> {
        let request: Value = serde_json::from_slice(body).map_err(|error| error.to_string())?;
        match request["command"].as_str() {
            Some("batch_submit") if request.get("commands").is_none() => return Err("commands must be an array".into()),
            Some("batch_status") if request.get("commands").is_some() => return Err("batch_status does not accept commands".into()),
            _ => {}
        }
        let id = request["id"].as_str().filter(|id| {
            !id.is_empty() && id.len() <= 80 && id.bytes().all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
        }).ok_or("job id must contain 1..80 lowercase letters, digits or hyphens")?;
        let directory = self.directory.join(format!("job-{id}"));
        let status_path = directory.join("status.json");

        if method == "POST" && request.get("commands").is_some() {
            let commands = request["commands"].as_array().ok_or("commands must be an array")?;
            validate_batch(commands).map_err(|error| error.to_string())?;
            if directory.join("request.json").exists() {
                if read(&directory.join("request.json"))? != request["commands"] {
                    return Err("job id already belongs to a different batch".into());
                }
            } else {
                if closing {
                    return Err("editor is closing and cannot accept a new batch job".into());
                }
                let mut activity = self.activity.lock().map_err(|error| error.to_string())?;
                if activity.active.is_some() {
                    return Err("editor already has an active batch job".into());
                }
                fs::create_dir_all(&directory).map_err(|error| error.to_string())?;
                let initial = json!({"id":id,"state":"queued","total":commands.len(),"completed":0});
                write(&status_path, &initial)?;
                write(&directory.join("request.json"), &request["commands"])?;
                activity.active = Some(id.to_owned());

                let host = Arc::clone(host);
                let updates = Arc::clone(updates);
                let worker_activity = Arc::clone(&self.activity);
                let worker_directory = directory.clone();
                let commands = commands.clone();
                let worker = std::thread::Builder::new().name("mesh-batch-job".into()).spawn(move || {
                    if let Err(error) = run(&worker_directory, initial, commands, &host, &updates) {
                        eprintln!("Batch job interrupted: {error}");
                    }
                    if let Ok(mut activity) = worker_activity.lock() {
                        activity.finished_at = Some(Instant::now());
                        activity.active = None;
                    }
                });
                if let Err(error) = worker {
                    activity.active = None;
                    return Err(error.to_string());
                }
            }
        } else if method != "POST" {
            return Err("use POST for batch jobs".into());
        }

        let activity = self.activity.lock().map_err(|error| error.to_string())?;
        let mut status = read(&status_path).map_err(|error| format!("cannot read batch job {id}: {error}"))?;
        if activity.active.as_deref() != Some(id) && matches!(status["state"].as_str(), Some("queued" | "running")) {
            status["state"] = json!("interrupted");
        }
        if let Some(reply) = request.get("reply") {
            let index = reply.as_u64().filter(|index| *index > 0 && *index <= 1024).ok_or("reply must be a one-based command index")?;
            status["reply"] = read(&directory.join(format!("reply-{index}.json")))?;
        }
        Ok(status)
    }
}

fn run(
    directory: &Path,
    mut status: Value,
    commands: Vec<Value>,
    host: &Mutex<WorkspaceHost>,
    updates: &ViewerUpdates,
) -> Result<(), String> {
    let mut host = host.lock().map_err(|error| error.to_string())?;
    let session = host.editor(None)?;
    let status_path = directory.join("status.json");
    status["state"] = json!("running");
    status["saved_revision"] = json!(session.revision());

    let mut bindings = atk_mesh::composition::Bindings::default();
    for (index, command) in commands.into_iter().enumerate() {
        let index = index + 1;
        status["current_command"] = json!(index);
        write(&status_path, &status)?;

        let previous_revision = session.revision();
        let reply = session.execute_step(command, &mut bindings);
        let recording_failed = reply["recording_error"].is_string();
        let failed = reply["ok"] != true || recording_failed;
        if session.revision() != previous_revision {
            updates.publish();
        }
        if !recording_failed || reply["persistence"]["project_saved"] == true {
            status["saved_revision"] = json!(session.revision());
        }
        write(&directory.join(format!("reply-{index}.json")), &reply)?;
        status["completed"] = json!(index);
        status["current_command"] = Value::Null;
        if failed {
            status["state"] = json!("failed");
            status["failed_command"] = json!(index);
            return write(&status_path, &status);
        }
        if status["completed"] == status["total"] {
            status["state"] = json!("completed");
        }
        write(&status_path, &status)?;
    }
    Ok(())
}

fn read(path: &Path) -> Result<Value, String> {
    let bytes = fs::read(path).map_err(|error| error.to_string())?;
    serde_json::from_slice(&bytes).map_err(|error| error.to_string())
}

fn write(path: &Path, value: &Value) -> Result<(), String> {
    let temporary = path.with_extension("tmp");
    let bytes = serde_json::to_vec(value).map_err(|error| error.to_string())?;
    fs::write(&temporary, bytes).map_err(|error| error.to_string())?;
    fs::rename(temporary, path).map_err(|error| error.to_string())
}
