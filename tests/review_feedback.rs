use atk_mesh::viewer_context::{model_revision, run};
use serde_json::{Value, json};
use std::fs;
use std::path::PathBuf;

const ID: &str = "45ca642b-b4a5-41c6-bd6b-1cf0ce82ccf2";

struct Trial(PathBuf);
impl Trial {
    fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!(
            "mesh-review-{}-{name}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(root.join("prop")).unwrap();
        fs::write(root.join("prop/project.json"), "{}").unwrap();
        Self(root)
    }

    fn send(&self, mut input: Value) -> Result<Value, String> {
        input["command"] = json!("review_feedback");
        run(&self.0, &input, |session| model_revision(&self.0, session)).unwrap()
    }

    fn draft(&self) -> Value {
        let revision = model_revision(&self.0, "prop").unwrap();
        json!({"action":"create","id":ID,"recording":ID,"at_ms":1000,
            "comment":"Align the rim","rect":[0.1,0.2,0.6,0.7],
            "image":"data:image/jpeg;base64,/9j/2Q==",
            "context":{"session":"prop","revision":revision,"selected_objects":["1"],"state":{"camera":{}}},
            "frames":[{"ms":0,"state":{"camera":{}}},{"ms":1000,"state":{"camera":{}}}]})
    }
}
impl Drop for Trial {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

#[test]
fn review_survives_revision_and_rejects_competing_claims() {
    let trial = Trial::new("workflow");
    let draft = trial.draft();
    assert_eq!(trial.send(draft.clone()).unwrap()["status"], "queued");
    assert_eq!(trial.send(draft.clone()).unwrap()["version"], 1);
    let list = trial
        .send(json!({"action":"list","status":"queued","session":"prop"}))
        .unwrap();
    assert_eq!(list.as_array().unwrap().len(), 1);
    assert!(list[0].get("image").is_none());
    assert_eq!(
        trial
            .send(json!({"action":"list","session":"another"}))
            .unwrap(),
        json!([])
    );
    let claim = json!({"action":"claim","id":ID,"version":1});
    assert_eq!(trial.send(claim.clone()).unwrap()["version"], 2);
    assert!(trial.send(claim).is_err());
    assert!(
        trial
            .send(json!({"action":"accept","id":ID,"version":2}))
            .is_err()
    );
    assert!(
        trial
            .send(json!({"action":"submit","id":ID,"version":2}))
            .is_err()
    );
    fs::write(trial.0.join("prop/project.json"), r#"{"revision":5}"#).unwrap();
    let old = trial
        .send(json!({"action":"get","id":ID,"media":true}))
        .unwrap();
    assert_eq!(old["stale"], true);
    assert_eq!(old["frames"], draft["frames"]);
    assert_eq!(old["image"], draft["image"]);
    for (version, action, status) in [
        (2, "submit", "review"),
        (3, "accept", "accepted"),
        (4, "reopen", "queued"),
        (5, "claim", "claimed"),
        (6, "release", "queued"),
        (7, "reply", "queued"),
    ] {
        let reply = trial
            .send(json!({"action":action,"id":ID,"version":version,"note":"Checked the rim"}))
            .unwrap();
        assert_eq!(reply["status"], status);
    }
    assert_eq!(
        fs::read_to_string(trial.0.join("prop/project.json")).unwrap(),
        r#"{"revision":5}"#
    );
}

#[test]
fn invalid_recordings_never_enter_the_queue() {
    let trial = Trial::new("validation");
    for (key, value) in [
        ("id", json!("../bad")),
        ("comment", json!(" ")),
        ("rect", json!([0, 0, 2, 3])),
        ("at_ms", json!(10)),
        ("frames", json!([])),
    ] {
        let mut draft = trial.draft();
        draft[key] = value;
        assert!(trial.send(draft).is_err(), "{key}");
    }
    let mut stale = trial.draft();
    stale["context"]["revision"] = json!("stale");
    assert!(trial.send(stale).is_err());
    assert_eq!(trial.send(json!({"action":"list"})).unwrap(), json!([]));
}
