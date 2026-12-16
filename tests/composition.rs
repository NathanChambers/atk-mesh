use atk_mesh::Document;
use serde_json::json;

#[test]
fn exact_cap_survives_region_growth_and_roundtrip() {
    let mut d = Document::empty();
    d.execute(json!({"command":"cube"})).unwrap();
    let result = d.execute(json!({"command":"transaction","commit":true,"commands":[
        {"command":"region_define","object":1,"name":"panel","faces":[1]},
        {"command":"extrude","object":1,"region":"panel","distance":0.1,"as":"rise"},
        {"command":"selection_define","name":"top","kind":"faces","faces":{"ref":"rise.cap_faces"}},
        {"command":"inset_region","object":1,"faces":{"selection":"top"},"distance":0.02}
    ]})).unwrap();
    assert_eq!(result["operations"][1]["cap_faces"], json!([1]));
    let project = d.execute(json!({"command":"save"})).unwrap();
    let mut fresh = Document::empty();
    fresh
        .execute(json!({"command":"load","project":project}))
        .unwrap();
    let top = fresh
        .execute(json!({"command":"query_selections","name":"top"}))
        .unwrap();
    assert_eq!(top["selection"]["faces"], json!([1]));
    d.execute(json!({"command":"undo"})).unwrap();
    assert!(
        d.execute(json!({"command":"query_selections","name":"top"}))
            .is_err()
    );
}

#[test]
fn ordered_paths_are_checked_and_invalidated() {
    let mut d = Document::empty();
    d.execute(json!({"command":"cube"})).unwrap();
    assert!(d.execute(json!({"command":"selection_define","name":"diagonal","kind":"path","closed":false,"vertices":[1,3]})).is_err());
    d.execute(json!({"command":"selection_define","name":"rim","kind":"path","closed":true,"vertices":[4,3,2,1]})).unwrap();
    let path = d
        .execute(json!({"command":"inspect_loop","path":{"selection":"rim"},"closed":true}))
        .unwrap();
    assert_eq!(path["vertices"], json!([4, 3, 2, 1]));
    let result = d
        .execute(json!({"command":"split_edge","edge":[1,2],"factor":0.5}))
        .unwrap();
    assert_eq!(
        result["operation"]["invalidated_selections"],
        json!(["rim"])
    );
}

#[test]
fn bad_refs_rollback_and_do_not_escape_scope() {
    let mut d = Document::empty();
    d.execute(json!({"command":"cube"})).unwrap();
    let before = d.execute(json!({"command":"save"})).unwrap();
    for path in ["missing.faces", "a.walls.999", "a.unknown"] {
        let failure = d
            .execute(json!({"command":"transaction","commit":true,"commands":[
                {"command":"extrude","object":1,"faces":[1],"distance":0.2,"as":"a"},
                {"command":"select","vertices":{"ref":path}}
            ]}))
            .unwrap_err();
        assert!(failure.contains("transaction step 1"), "{failure}");
        assert_eq!(before, d.execute(json!({"command":"save"})).unwrap());
    }
}

#[test]
fn compact_batch_keeps_full_ids_and_rejects_duplicate_bindings() {
    use atk_mesh::{composition::Bindings, session::Session};
    let root = std::env::temp_dir().join(format!("mesh-composition-{}", std::process::id()));
    let mut session = Session::new(root.clone()).unwrap();
    let mut refs = Bindings::default();
    let reply=session.execute_step(json!({"command":"revolve","name":"Dense","profile":[[0,0],[1,0],[1,1],[0,1]],"segments":128,"as":"part"}),&mut refs);
    assert_eq!(reply["result"]["selection"]["count"], 258);
    let save=session.execute_step(json!({"command":"selection_define","name":"all","kind":"vertices","vertices":{"ref":"part.created_vertices"}}),&mut refs);
    assert_eq!(save["ok"], true);
    let query = session.execute(json!({"command":"query_selections"}));
    assert_eq!(query["result"]["items"]["all"]["count"], 258);
    let error = session.execute_step(json!({"command":"cube","as":"part"}), &mut refs);
    assert_eq!(error["ok"], false);
    let error = session.execute_step(
        json!({"command":"select","vertices":{"ref":"part.created_vertices"}}),
        &mut Bindings::default(),
    );
    assert_eq!(error["ok"], false);
    drop(session);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn explicit_transform_keeps_active_selection() {
    let mut d = Document::empty();
    d.execute(json!({"command":"cube"})).unwrap();
    d.execute(json!({"command":"select","vertices":[6]}))
        .unwrap();
    d.execute(
        json!({"command":"selection_define","kind":"vertices","name":"pair","vertices":[1,2]}),
    )
    .unwrap();
    let before = d.execute(json!({"command":"save"})).unwrap();
    d.execute(json!({"command":"move","vertices":{"selection":"pair"},"value":[0,0,-0.1]}))
        .unwrap();
    let after = d.execute(json!({"command":"save"})).unwrap();
    assert_eq!(after["mesh"]["selection"], json!([6]));
    assert_eq!(
        before["mesh"]["vertices"]["6"],
        after["mesh"]["vertices"]["6"]
    );
    assert_ne!(
        before["mesh"]["vertices"]["1"],
        after["mesh"]["vertices"]["1"]
    );
}
