use atk_mesh::session::Session;
use serde_json::{Value, json};
use std::path::PathBuf;

#[test]
fn task_words_find_panel_and_component_workflows() {
    let mut doc = atk_mesh::Document::empty();
    for (intent, topic, command) in [
        ("preserve seams around wheel arches", "linked-panel-controls", "surface_control"),
        ("radio buttons and dials", "fitted-assemblies", "assembly"),
        ("repeated engine nozzles", "fitted-assemblies", "assembly"),
    ] {
        let reply = doc.execute(json!({"command":"help","intent":intent})).unwrap();
        let read = &reply["techniques"][0]["read"];
        assert_eq!(read["topic"], topic, "{intent}");
        let page = doc.execute(read.clone()).unwrap();
        assert!(page["text"].as_str().unwrap().contains(command));
    }
}

#[test]
fn primary_forms_are_discoverable_before_detailing() {
    let mut doc = atk_mesh::Document::empty();
    for brief in ["blockout", "primary forms", "industrial workstation blockout", "rounded primitives"] {
        let reply = doc.execute(json!({"command":"help","intent":brief})).unwrap();
        let read = &reply["techniques"][0]["read"];
        assert_eq!(read["topic"], "primary-form-blockout", "{brief}");
        let page = doc.execute(read.clone()).unwrap();
        let text = page["text"].as_str().unwrap();
        for cue in ["controlling section", "extrude_polygon", "plain shaded", "inspect_defects"] {
            assert!(text.contains(cue), "{cue}");
        }
    }
}

#[test]
fn natural_briefs_find_modelling_intent() {
    let mut doc = atk_mesh::Document::empty();
    for brief in ["quick prototype", "low-poly lantern", "game-ready prop", "realistic replica", "low poly game ready"] {
        let reply = doc.execute(json!({"command":"help","intent":brief})).unwrap();
        let read = &reply["techniques"][0]["read"];
        assert_eq!(read["topic"], "modelling-intent", "{brief}");
        let mut request = read.clone();
        request["limit"] = json!(256);
        let page = doc.execute(request).unwrap();
        let text = page["text"].as_str().unwrap();
        assert!(text.contains("Default to a complete object"));
        assert!(text.contains("Low-poly describes a construction style"));
        assert!(text.contains("construction-and-feature-importance"));
    }
}

#[test]
fn critical_review_follows_the_brief_and_is_discoverable_directly() {
    let mut doc = atk_mesh::Document::empty();
    for topic in ["modelling-intent", "construction-and-feature-importance"] {
        let page = doc.execute(json!({"command":"help","topic":topic})).unwrap();
        assert!(page["text"].as_str().unwrap().contains("critical-review"), "{topic}");
    }
    for intent in ["critical review", "critique physical credibility"] {
        let reply = doc.execute(json!({"command":"help","intent":intent})).unwrap();
        let read = &reply["techniques"][0]["read"];
        assert_eq!(read["topic"], "critical-review");
        let page = doc.execute(read.clone()).unwrap();
        for cue in ["after correcting assembly errors", "baseline", "exposure", "observable acceptance test", "same camera", "review-only"] {
            assert!(page["text"].as_str().unwrap().contains(cue), "{cue}");
        }
    }
}

#[test]
fn radial_patterns_and_pressed_windows_are_discoverable() {
    let mut doc = atk_mesh::Document::empty();
    for intent in ["radial array", "repeat tyre tread", "circular studs"] {
        let help = doc.execute(json!({"command":"help","intent":intent})).unwrap();
        let read = &help["techniques"][0]["read"];
        assert_eq!(read["topic"], "linked-radial-patterns", "{intent}");
        let page = doc.execute(read.clone()).unwrap();
        assert!(page["text"].as_str().unwrap().contains("array.pivot"));
    }
    let help = doc.execute(json!({"command":"help","intent":"pressed door window"})).unwrap();
    let page = doc.execute(help["techniques"][0]["read"].clone()).unwrap();
    let example = page["text"].as_str().unwrap().lines()
        .find(|line| line.contains("\"pressing\"")).unwrap();
    let result = doc.execute(serde_json::from_str(example).unwrap()).unwrap();
    assert_eq!(result["operation"]["hole_count"], 1);
}

#[test]
fn construction_questions_find_interface_checks() {
    let mut doc = atk_mesh::Document::empty();
    for intent in ["construction authenticity", "feature importance", "manufacturing interfaces", "bonnet latches"] {
        let reply = doc.execute(json!({"command":"help","intent":intent})).unwrap();
        let read = &reply["techniques"][0]["read"];
        assert_eq!(read["topic"], "construction-and-feature-importance", "{intent}");
        let page = doc.execute(read.clone()).unwrap();
        let text = page["text"].as_str().unwrap();
        assert!(text.contains("Rank features by omission"));
        assert!(text.contains("upper wheel arch"));
        assert!(text.contains("solid_boolean"));
        assert!(text.contains("inspect_defects"));
    }
}

#[test]
fn workflow_is_discoverable_without_a_project() {
    let mut doc = atk_mesh::Document::empty();
    let reply = doc
        .execute(json!({"command":"help","intent":"resume checkpoint"}))
        .unwrap();
    let read = &reply["techniques"][0]["read"];
    assert_eq!(read["topic"], "reference-modelling-workflow");
    let topic = doc.execute(read.clone()).unwrap();
    assert!(topic["text"].as_str().unwrap().contains("silhouette"));
}

fn send(s: &mut Session, r: Value) -> Value {
    let a = s.execute(r);
    assert_eq!(a["ok"], true, "{a}");
    a["result"].clone()
}
fn report(s: &mut Session, mut request: Value) -> Value {
    request["command"] = json!("review_run");
    request["name"] = json!("fit");
    request["response"] = json!("compact");
    let result = send(s, request);
    let path = result["artifacts"]["report"]["path"].as_str().unwrap();
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}
fn fixture(name: &str) -> (PathBuf, Session) {
    let root = std::env::temp_dir().join(format!(
        "mesh-stages-{name}-{}-{:?}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let mut s = Session::open_workspace(root.clone()).unwrap();
    send(
        &mut s,
        json!({"command":"surface_add","name":"skin","points":[[-1,-1,0],[1,-1,0],[1,1,0],[-1,1,0]],"polygons":[[0,1,2,3]]}),
    );
    send(
        &mut s,
        json!({"command":"surface_add","name":"wing","points":[[2,-2,-1],[2,2,-1],[2,2,1],[2,-2,1]],"polygons":[[0,1,2,3]]}),
    );
    send(&mut s, json!({"command":"select_object","object":1}));
    let camera = json!({"width":96,"height":96,"yaw":20,"pitch":15,"center":[0,0,0],"zoom":15});
    send(
        &mut s,
        json!({"command":"review_define","name":"fit","defects":{"spatial":true},"views":[{"name":"all","view":camera,"mode":"shaded"},{"name":"skin","view":camera,"mode":"shaded","visibility":{"solo_objects":[1]}}]}),
    );
    let review = report(
        &mut s,
        json!({"revision":3,"checkpoint":{"name":"uncut","variant":"RHD","inputs":["photo"],"next":"doors"}}),
    );
    assert_eq!(review["defects"]["total"], 0);
    (root, s)
}

#[test]
fn reopened_checkpoint_guards_restores_and_preserves_unrelated_work() {
    let (root, mut s) = fixture("restore");
    let initial = send(&mut s, json!({"command":"save","response":"full"}));
    send(
        &mut s,
        json!({"command":"object_move","object":2,"value":[-2,0,0]}),
    );
    std::fs::write(root.join("notes.txt"), "keep").unwrap();
    drop(s);
    let mut s = Session::open_workspace(root.clone()).unwrap();
    let state = send(
        &mut s,
        json!({"command":"model_stage","action":"show","name":"uncut"}),
    );
    assert_eq!(state["stage"]["variant"], "RHD");
    assert_eq!(state["stage"]["inputs"], json!(["photo"]));
    let rev = state["revision"].clone();
    assert_eq!(
        s.execute(json!({"command":"model_stage","action":"restore","name":"uncut","revision":3}))
            ["ok"],
        false
    );
    assert_eq!(
        s.execute(json!({"command":"model_stage","action":"save","name":"uncut","revision":rev}))["ok"],
        false
    );
    send(
        &mut s,
        json!({"command":"model_stage","action":"save","name":"scratch","revision":rev}),
    );
    send(
        &mut s,
        json!({"command":"model_stage","action":"restore","name":"uncut","revision":rev}),
    );
    assert_eq!(
        send(&mut s, json!({"command":"save","response":"full"})),
        initial
    );
    assert_eq!(
        send(&mut s, json!({"command":"model_stage","action":"list"}))["stages"]["total"],
        2
    );
    assert_eq!(
        std::fs::read_to_string(root.join("notes.txt")).unwrap(),
        "keep"
    );
    send(&mut s, json!({"command":"undo"}));
    assert_eq!(report(&mut s, json!({}))["defects"]["total"], 1);
    drop(s);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn scoped_intersection_matches_full_and_motion_never_commits() {
    let (root, mut s) = fixture("fault");
    send(
        &mut s,
        json!({"command":"object_move","object":2,"value":[-2,0,0]}),
    );
    let before = send(&mut s, json!({"command":"save","response":"full"}));
    let scoped = report(
        &mut s,
        json!({"since":"uncut","motion":{"object":2,"pivot":[2,0,0],"angles":[[0,0,0],[0,90,0]]}}),
    );
    let full = report(&mut s, json!({}));
    assert_eq!(
        scoped["coverage"]["mode"], "scoped",
        "{}",
        scoped["coverage"]
    );
    assert_eq!(scoped["coverage"]["skipped_views"], json!(["skin"]));
    assert_eq!(scoped["coverage"]["changed_views"], json!(["all"]));
    assert_eq!(scoped["defects"]["total"], 1);
    assert_eq!(
        scoped["defects"]["items"][0]["faces"],
        full["defects"]["items"][0]["faces"]
    );
    assert_eq!(scoped["motion"]["samples"][0]["findings"], 1);
    assert_eq!(scoped["motion"]["samples"][1]["findings"], 0);
    assert_eq!(
        before,
        send(&mut s, json!({"command":"save","response":"full"}))
    );
    drop(s);
    std::fs::remove_dir_all(root).unwrap();
}
#[test]
fn uncertain_changes_run_full_checks() {
    let (root, mut s) = fixture("fallback");
    send(
        &mut s,
        json!({"command":"object_move","object":2,"value":[-2,0,0]}),
    );
    for change in [
        json!({"command":"texture_define","name":"new","width":1,"height":1,"rgba_base64":"/////w=="}),
        json!({"command":"triangulate","object":1}),
    ] {
        send(&mut s, change);
        let result = report(&mut s, json!({"since":"uncut"}));
        assert_eq!(result["coverage"]["mode"], "full");
        assert_eq!(result["fixed_views"].as_array().unwrap().len(), 2);
        send(&mut s, json!({"command":"undo"}));
    }
    for (yaw, light) in [(20, 40), (30, 40)] {
        send(
            &mut s,
            json!({"command":"review_update","name":"fit","views":[{"name":"all","view":{"width":96,"height":96,"yaw":yaw,"pitch":15},"lighting":{"light_yaw":light}}]}),
        );
        assert_eq!(
            report(&mut s, json!({"since":"uncut"}))["coverage"]["mode"],
            "full"
        );
    }
    assert_eq!(
        report(&mut s, json!({"since":"missing"}))["coverage"]["mode"],
        "full"
    );
    drop(s);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn incomplete_baselines_and_damaged_checkpoints_cannot_clear_faults() {
    let (root, mut s) = fixture("incomplete");
    send(
        &mut s,
        json!({"command":"object_move","object":2,"value":[-2,0,0]}),
    );
    let dirty = report(
        &mut s,
        json!({"revision":4,"checkpoint":{"name":"contacts"}}),
    );
    assert_eq!(dirty["defects"]["total"], 1);
    send(
        &mut s,
        json!({"command":"object_move","object":2,"value":[0.2,0,0]}),
    );
    let repeated = report(&mut s, json!({"since":"contacts"}));
    assert_eq!(repeated["coverage"]["mode"], "full");
    assert_eq!(repeated["defects"]["total"], 1);
    let info = send(
        &mut s,
        json!({"command":"model_stage","action":"show","name":"uncut"}),
    );
    let file = info["stage"]["project"]["path"].as_str().unwrap();
    std::fs::write(root.join(file), b"{}").unwrap();
    let before = send(&mut s, json!({"command":"save","response":"full"}));
    let failed =
        s.execute(json!({"command":"model_stage","action":"restore","name":"uncut","revision":5}));
    assert_eq!(failed["ok"], false);
    assert!(
        failed["error"]
            .as_str()
            .unwrap()
            .contains("content changed")
    );
    assert_eq!(
        send(&mut s, json!({"command":"save","response":"full"})),
        before
    );
    let fallback = report(&mut s, json!({"since":"uncut"}));
    assert_eq!(fallback["coverage"]["mode"], "full");
    assert_eq!(fallback["defects"]["total"], 1);
    drop(s);
    std::fs::remove_dir_all(root).unwrap();
}
