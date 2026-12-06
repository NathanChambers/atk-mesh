mod common;

use atk_mesh::session::Session;
use serde_json::json;

fn root(name: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("mesh-workflow-{name}-{}", std::process::id()))
}

#[test]
fn projected_face_regions_survive_reload_and_track_later_uv_edits() {
    let mut doc=atk_mesh::Document::default();
    doc.execute(json!({"command":"uv_project","object":1,"mode":"box","region":[0.1,0.1,0.4,0.4]})).unwrap();
    doc.execute(json!({"command":"uv_transform","faces":[1],"offset":[0.45,0]})).unwrap();
    let saved=doc.execute(json!({"command":"save"})).unwrap();
    let mut loaded=atk_mesh::Document::default();
    loaded.execute(json!({"command":"load","project":saved})).unwrap();
    let report=loaded.execute(json!({"command":"inspect"})).unwrap();
    let outside=report["source_metrics"]["region_violations"].as_array().unwrap();
    assert_eq!(outside.len(),4);
    assert!(outside.iter().all(|issue|issue["face"]==1 && issue["region"]==json!([0.1,0.1,0.4,0.4])));
}

#[test]
fn reference_comparison_is_persisted_and_recorded_as_read_only_evidence() {
    let root = root("comparison");
    common::write_cube_project(&root);
    let mut session = Session::open_workspace(root.clone()).unwrap();
    let capture = session.execute(json!({"command":"capture","width":64,"height":64}));
    let path = capture["result"]["artifacts"]["png"]["path"]
        .as_str()
        .unwrap();
    std::fs::copy(path, root.join("reference.png")).unwrap();
    let resource = session.execute(json!({"command":"resource_add","kind":"reference","path":"reference.png","description":"Synthetic reference fixture","view":{"width":64,"height":64,"yaw":0,"pitch":0,"crop":[0,0,64,64]}}));
    let id = resource["result"]["id"].clone();
    let state = session.state();
    let comparison = session.execute(json!({"command":"compare_reference","reference":id}));
    assert_eq!(comparison["ok"], true);
    assert_eq!(comparison["result"]["width"], 128);
    assert_eq!(comparison["result"]["height"], 64);
    assert!(
        std::path::Path::new(
            comparison["result"]["artifacts"]["png"]["path"]
                .as_str()
                .unwrap()
        )
        .is_file()
    );
    assert_eq!(session.state(), state);
    let invalid =
        session.execute(json!({"command":"compare_reference","reference":id,"crop":[0,0,999,64]}));
    assert_eq!(invalid["ok"], false);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn corrupt_workflow_is_not_silently_reset() {
    let root = root("corrupt");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("workflow.json"), "{invalid").unwrap();
    assert!(Session::open_workspace(root.clone()).is_err());
    assert_eq!(
        std::fs::read_to_string(root.join("workflow.json")).unwrap(),
        "{invalid"
    );
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn taper_preserves_ids_and_rejects_invalid_profiles_atomically() {
    let mut document = atk_mesh::Document::default();
    document
        .execute(json!({"command":"select_object","object":1}))
        .unwrap();
    let before = document.execute(json!({"command":"inspect"})).unwrap();
    let tapered = document.execute(json!({"command":"taper","axis":"X","center":[0,0,0],"profile":[[-1,1,1],[1,1,0.5]],"object":1})).unwrap();
    assert_eq!(before["mesh"]["faces"], tapered["mesh"]["faces"]);
    for (id, point) in before["mesh"]["vertices"].as_object().unwrap() {
        let x = point[0].as_f64().unwrap();
        let z = point[2].as_f64().unwrap();
        let expected = z * (1.0 - (x + 1.0) * 0.25);
        assert!((tapered["mesh"]["vertices"][id][2].as_f64().unwrap() - expected).abs() < 1e-12);
    }
    assert!(
        document
            .execute(json!({"command":"taper","profile":[[0,1,1],[0,1,-1]]}))
            .is_err()
    );
    assert_eq!(
        document.execute(json!({"command":"inspect"})).unwrap()["mesh"],
        tapered["mesh"]
    );
    let undo = document.execute(json!({"command":"undo"})).unwrap();
    assert_eq!(undo["mesh"], before["mesh"]);
}
