use serde_json::{Value, json};
use std::time::{Duration, Instant};

pub(crate) struct EditorLease {
    pub(crate) workspace: Option<std::path::PathBuf>,
    timeout: Duration,
    idle_since: Instant,
    pinned: bool,
    closing: bool,
}

impl EditorLease {
    pub(crate) fn new(timeout: Duration, pinned: bool) -> Self {
        Self { workspace: None, timeout, idle_since: Instant::now(), pinned, closing: false }
    }

    pub(crate) fn renew(&mut self) {
        self.idle_since = Instant::now();
    }

    pub(crate) fn closing(&self) -> bool {
        self.closing
    }

    pub(crate) fn should_exit(&mut self, activity: (bool, Option<Instant>)) -> bool {
        let (job_active, finished_at) = activity;
        if let Some(finished_at) = finished_at {
            self.idle_since = self.idle_since.max(finished_at);
        }

        !job_active && (self.closing || (!self.pinned && self.idle_since.elapsed() >= self.timeout))
    }

    pub(crate) fn command(&mut self, request: &Value, job_active: bool) -> Result<Value, String> {
        if let Some(expected) = request.get("expected_workspace") {
            if expected.as_str() != self.workspace.as_deref().and_then(std::path::Path::to_str) {
                return Err("editor workspace mismatch".into());
            }
        }
        if !request.is_object() {
            return Err("editor lease request must be an object".into());
        }
        let action = request.get("action").map(Value::as_str).unwrap_or(Some("status"));
        match action {
            Some("status") => {}
            Some("close_when_idle") => self.closing = true,
            Some("renew" | "pin" | "unpin") if self.closing => return Err("editor is already closing".into()),
            Some("renew") => self.renew(),
            Some("pin") => self.pinned = true,
            Some("unpin") => {
                self.pinned = false;
                self.renew();
            }
            _ => return Err("action must be status, renew, pin, unpin or close_when_idle".into()),
        }

        let remaining = if self.pinned || job_active || self.closing {
            None
        } else {
            Some(self.timeout.saturating_sub(self.idle_since.elapsed()).as_millis() as u64)
        };
        Ok(json!({
            "editor_running": true,
            "pinned": self.pinned,
            "closing": self.closing,
            "job_active": job_active,
            "idle_timeout_seconds": self.timeout.as_secs(),
            "idle_remaining_ms": remaining
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_batch_defers_expiry_and_starts_a_fresh_idle_period() {
        let timeout = Duration::from_secs(1);
        let mut lease = EditorLease::new(timeout, false);
        lease.idle_since -= timeout;

        assert!(!lease.should_exit((true, None)));
        assert!(!lease.should_exit((false, Some(Instant::now()))));
        assert!(lease.command(&json!({}), false).unwrap()["idle_remaining_ms"].as_u64().unwrap() > 0);
    }
}
