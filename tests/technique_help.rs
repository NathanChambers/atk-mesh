use atk_mesh::session::Session;
use serde_json::json;

#[test]
fn discovered_topic_is_readable_without_an_editor() {
    let run = |args: &[&str]| {
        std::process::Command::new(env!("CARGO_BIN_EXE_atk-mesh-cli")).args(args).output().unwrap()
    };
    let search = run(&["discover", "human head"]);
    let result: serde_json::Value = serde_json::from_slice(&search.stdout).unwrap();
    let topic = result["result"]["techniques"][0]["read"]["topic"].as_str().unwrap();
    let page = run(&["discover", "--topic", topic, "1"]);
    let reply: serde_json::Value = serde_json::from_slice(&page.stdout).unwrap();
    assert_eq!(reply["result"]["offset"], 1);
    assert!(reply["result"]["text"].as_str().unwrap().contains("inspect_loop"));
    assert!(!run(&["discover", "--topic"]).status.success());
    assert!(!run(&["discover", "--topic", "unknown-topic"]).status.success());
}
#[test]
fn search_is_read_only_and_topics_resolve() {
    let root = std::env::temp_dir().join(format!("mesh-intent-{}", std::process::id()));
    let mut session = Session::new(root.clone()).unwrap();
    let initial = session.state();
    let index = session.execute(json!({"command":"help"}));
    let start = session.execute(index["result"]["start"].clone());
    assert!(start["result"]["text"].as_str().unwrap().contains("Choosing a construction strategy"));
    let topic = &index["result"]["tasks"]["model_hard_surfaces"][0];
    assert_eq!(topic, "hard-surface-modeling");
    for intent in ["hard surface modeling", "industrial machinery", "spacecraft bevels"] {
        let result = session.execute(json!({"command":"help","intent":intent}));
        let read = &result["result"]["techniques"][0]["read"];
        assert_eq!(&read["topic"], topic);
        let page = session.execute(read.clone());
        assert!(page["result"]["text"].as_str().unwrap().contains("bevel_edges"));
    }
    let model = session.execute(json!({"command":"help","intent":"organic character"}));
    for intent in ["human head", "stylised creature portrait", "anatomical edge flow"] {
        let result = session.execute(json!({"command":"help","intent":intent}));
        let read = &result["result"]["techniques"][0]["read"];
        assert_eq!(read["topic"], "anatomical-edge-flow");
        let topic = session.execute(read.clone());
        let text = topic["result"]["text"].as_str().unwrap();
        for term in ["inspect_loop", "shared", "profile", "globe", "nostril", "shaded"] {
            assert!(text.contains(term), "{term}");
        }
    }
    let alternatives = model["result"]["compare"].as_array().unwrap();
    assert_eq!(alternatives.len(), 3);
    for request in alternatives {
        let response = session.execute(request.clone());
        assert_eq!(response["result"]["techniques"][0]["technique"], request["intent"]);
    }
    let ear = session.execute(index["result"]["find_techniques"].clone());
    let cards = &ear["result"]["techniques"];
    assert_eq!(cards[0]["technique"], "Shared attachment");
    assert_eq!(cards[1]["technique"], "Folded relief");
    let all = session.execute(ear["result"]["browse"].clone());
    for card in all["result"]["techniques"].as_array().unwrap() {
        assert_eq!(session.execute(card["read"].clone())["ok"], true);
    }
    for (intent, expected) in [
        ("primary masses", "Volume first"),
        ("crossing directional guides", "Intersecting profiles"),
        ("continuous feature integration", "Surface-integrated detail"),
        ("branching paths", "Branch junction"),
        ("flap undercut", "Folded relief"),
        ("aperture cavities", "Nested openings"),
        ("variable resolution", "Density transition"),
        ("curvature continuity", "Surface refinement"),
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
