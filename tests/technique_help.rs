use atk_mesh::session::Session;
use serde_json::json;
#[test]
fn search_is_read_only_and_topics_resolve() {
    let root = std::env::temp_dir().join(format!("mesh-intent-{}", std::process::id()));
    let mut session = Session::new(root.clone()).unwrap();
    let initial = session.state();
    let index = session.execute(json!({"command":"help"}));
    let ear = session.execute(index["result"]["find_techniques"].clone());
    let cards = &ear["result"]["techniques"];
    assert_eq!(cards[0]["technique"], "Shared attachment");
    assert_eq!(cards[1]["technique"], "Folded relief");
    let all = session.execute(ear["result"]["browse"].clone());
    for card in all["result"]["techniques"].as_array().unwrap() {
        assert_eq!(session.execute(card["read"].clone())["ok"], true);
    }
    for (intent, expected) in [
        (
            "alien with six eyes and split jaw",
            "Feature-first construction",
        ),
        ("recessed headlight with transparent lens and panel gaps", "Panel joints and clear covers"),
        ("layered fabric cushion", "Layered contact"),
        ("folded fabric cuff", "Rim extension and fitted layers"),
        ("swivel joint", "Moving assemblies"),
        ("forked antler", "Branch junction"),
        (
            "reshape a blockout with wrong jaw loop orientation",
            "Rework a blockout",
        ),
        ("unequal boundary counts", "Density transition"),
        ("bend existing mesh preserve connectivity", "Bend existing geometry"),
        ("bridge open edges with existing ids", "Bridge existing edges"),
        ("simplify voxel remesh budget", "Whole object remeshing"),
    ] {
        let result = session.execute(json!({"command":"help","intent":intent}));
        assert_eq!(result["result"]["techniques"][0]["technique"], expected);
    }
    let exact = session.execute(json!({"command":"help","intent":"Folded relief"}));
    assert_eq!(exact["result"]["techniques"].as_array().unwrap().len(), 1);
    let unknown = session.execute(json!({"command":"help","intent":"xyzzy"}));
    assert_eq!(unknown["result"]["techniques"], json!([]));
    assert_eq!(initial, session.state());
    drop(session);
    std::fs::remove_dir_all(root).unwrap();
}
