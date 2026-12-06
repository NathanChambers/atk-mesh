mod common;

use atk_mesh::session::Session;
use serde_json::{Value, json};
use std::fs;
use std::time::{SystemTime, UNIX_EPOCH};

fn send(session: &mut Session, request: Value) -> Value {
    let reply = session.execute(request);
    assert_eq!(reply["ok"], true, "{reply}");
    reply
}

#[test]
fn resources_keep_external_links_local_files_and_historical_captures() {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let root = std::env::temp_dir().join(format!("mesh-resource-{nonce}"));
    common::write_cube_project(&root);
    let legacy =
        json!({"stage":"detail","records":{"intent":{"assessment":"Keep the toe profile"}}});
    fs::write(
        root.join("workflow.json"),
        json!({"version":1,"workflow":legacy}).to_string(),
    )
    .unwrap();
    let mut session = Session::open_workspace(root.clone()).unwrap();
    let url = "https://example.org/boot";
    let link = send(
        &mut session,
        json!({"command":"resource_add","url":url,"object":1,"name":"boot"}),
    );
    assert_eq!(link["result"]["url"], url);
    let capture = send(
        &mut session,
        json!({"command":"capture","width":64,"height":64,"response":"full"}),
    );
    send(
        &mut session,
        json!({"command":"object_move","object":1,"value":[1,0,0]}),
    );
    let saved = send(
        &mut session,
        json!({"command":"resource_add","session":capture["trace"]["session"],"event":capture["trace"]["event"],"object":1,"name":"before"}),
    );
    let cached = root.join(saved["result"]["path"].as_str().unwrap());
    let png = fs::read(cached).unwrap();
    assert!(png.starts_with(b"\x89PNG"));
    assert!(saved["result"]["revision"].as_u64().unwrap() < session.revision());
    fs::write(root.join("reference.png"), &png).unwrap();
    let file = send(
        &mut session,
        json!({"command":"resource_add","path":"reference.png","name":"image"}),
    );
    let registry: Value =
        serde_json::from_slice(&fs::read(root.join("workflow.json")).unwrap()).unwrap();
    assert_eq!(registry["workflow"]["records"], legacy["records"]);
    assert_eq!(registry["workflow"]["stage"], legacy["stage"]);
    fs::write(root.join("reference.png"), b"changed").unwrap();
    drop(session);
    let mut session = Session::open_workspace(root.clone()).unwrap();
    let found = send(
        &mut session,
        json!({"command":"query_resources","object":1,"limit":1}),
    );
    assert_eq!(found["result"]["total"], 2);
    assert_eq!(found["result"]["next_offset"], 1);
    let found = send(
        &mut session,
        json!({"command":"query_resources","id":file["result"]["id"],"name":"image"}),
    );
    let item = &found["result"]["items"][0];
    assert_eq!(
        fs::read(root.join(item["path"].as_str().unwrap())).unwrap(),
        png
    );
    let invalid =
        session.execute(json!({"command":"resource_add","url":url,"path":"reference.png"}));
    assert_eq!(invalid["ok"], false);
    send(
        &mut session,
        json!({"command":"review_define","name":"boot","views":[
            {"name":"Side","view":{"width":128,"height":128,"yaw":90}},
            {"name":"Oblique","view":{"width":128,"height":128,"yaw":35}}
        ]}),
    );
    let run = send(&mut session, json!({"command":"review_run","name":"boot"}));
    let saved = send(
        &mut session,
        json!({"command":"resource_add","session":run["trace"]["session"],"event":run["trace"]["event"],"name":"before edit","object":1}),
    );
    let artifacts = &saved["result"]["artifacts"];
    assert_eq!(saved["result"]["source"]["review"]["name"], "boot");
    assert_eq!(saved["result"]["path"], artifacts["contact_sheet"]["path"]);
    assert_eq!(artifacts["view_2"]["name"], "Oblique");
    for key in ["contact_sheet", "view_1", "view_2", "report"] {
        assert!(
            root.join(artifacts[key]["path"].as_str().unwrap())
                .is_file()
        );
    }
    fs::remove_dir_all(root).unwrap();
}
