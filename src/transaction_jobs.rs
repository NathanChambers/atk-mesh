use serde_json::{Value, json};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

pub(crate) fn submission(request: &Value) -> Result<Option<Value>, String> {
    let wait = request.get("wait").map(|value| value.as_bool().ok_or("wait must be a boolean")).transpose()?;
    if wait == Some(true) {
        if request.get("job_id").is_some() {
            return Err("job_id is only available for background transactions".into());
        }
        return Ok(None);
    }

    let id = if let Some(value) = request.get("job_id") {
        value.as_str().ok_or("job_id must be a string")?.to_owned()
    } else {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let timestamp = SystemTime::now().duration_since(UNIX_EPOCH).map_err(|error| error.to_string())?.as_nanos();
        let sequence = NEXT.fetch_add(1, Ordering::Relaxed);
        format!("transaction-{timestamp}-{}-{sequence}", std::process::id())
    };
    let mut command = request.as_object().ok_or("transaction must be an object")?.clone();
    command.remove("job_id");
    command.remove("wait");
    Ok(Some(json!({"command":"batch_submit","id":id,"commands":[command]})))
}
