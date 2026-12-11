use atk_mesh::session::Session;
use serde_json::{Value, json};
use std::{
    fs,
    time::{SystemTime, UNIX_EPOCH},
};

#[test]
fn advisory_brief_preserves_evidence_and_never_gates_export() {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let path =
        std::env::temp_dir().join(format!("atk-visual-brief-{}-{nonce}", std::process::id()));
    let mut session = Session::open_workspace(path.clone()).unwrap();
    let first = session.execute(json!({"command":"cube"}));
    assert_eq!(first["ok"], true);
    assert_eq!(first["result"]["brief_advice"]["kind"], "missing_brief");
    let requirement = json!({"subject":"cover and shoulder","target":"Cover reads as one plane with a deliberate edge","basis":"sketch","check":"Inspect the transition from an oblique camera"});
    let set = session.execute(
        json!({"command":"visual_brief","action":"set","id":"cover","requirement":requirement}),
    );
    assert_eq!(set["ok"], true);
    assert_eq!(
        set["result"]["requirements"][0]["evidence_state"],
        "unchecked"
    );
    let export = session.execute(json!({"command":"export","format":"glb"}));
    assert_eq!(export["ok"], true);
    assert_eq!(export["result"]["brief_advice"]["review"], json!(["cover"]));
    let view = session.execute(json!({"command":"capture","width":160,"height":128}));
    let check = |trace: &Value, finding: &str| {
        json!({"command":"visual_brief","action":"review","id":"cover","observation":{
        "finding":finding,"note":"The oblique view shows the step clearly.",
        "evidence":{"session":trace["session"],"event":trace["event"]}}})
    };
    assert_eq!(
        session.execute(check(&export["trace"], "matches"))["ok"],
        false
    );
    let found = session.execute(check(&view["trace"], "differs"));
    assert_eq!(found["ok"], true);
    assert_eq!(found["result"]["advice"]["revisit"], json!(["cover"]));
    let edit = session.execute(
        json!({"command":"object_create_box","name":"Anchor","min":[2.,0.,0.],"max":[3.,1.,1.]}),
    );
    assert_eq!(edit["ok"], true);
    assert_eq!(
        session.execute(check(&view["trace"], "matches"))["ok"],
        false
    );
    drop(session);
    let mut session = Session::open_workspace(path.clone()).unwrap();
    let reopened = session.execute(json!({"command":"visual_brief"}));
    assert_eq!(
        reopened["result"]["requirements"][0]["evidence_state"],
        "stale"
    );
    assert_eq!(
        reopened["result"]["requirements"][0]["observation"]["finding"],
        "differs"
    );
    let view = session.execute(json!({"command":"capture","width":160,"height":128}));
    assert_eq!(
        session.execute(check(&view["trace"], "matches"))["result"]["advice"],
        Value::Null
    );
    let rewritten = session.execute(json!({"command":"visual_brief","action":"set","id":"cover","requirement":{"subject":"cover","target":"Edges align","basis":"revised sketch","check":"Front view"}}));
    assert_eq!(
        rewritten["result"]["requirements"][0]["evidence_state"],
        "unchecked"
    );
    drop(session);
    fs::remove_dir_all(path).unwrap();
}
