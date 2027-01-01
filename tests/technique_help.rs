use atk_mesh::session::Session;
use serde_json::json;

#[test]
fn assembly_discovery_keeps_review_and_exact_command_signatures() {
    let mut document = atk_mesh::Document::empty();
    let request = json!({"command":"help","intent":"small space station with solar panels and colour","brief":true});
    let guide = document.execute(request).unwrap();
    for name in ["revolve", "extrude_polygon", "vertex_color_set", "collection_create", "capture"] {
        assert!(guide["signatures"][name].is_object(), "{name}");
    }
    let procedure = guide["procedure"].as_str().unwrap();
    for step in ["intent", "topology", "form:true", "check_source", "assembly-review"] {
        assert!(procedure.contains(step), "{step}");
    }
    let review = document.execute(guide["review"].clone()).unwrap();
    let text = review["text"].as_str().unwrap();
    for check in ["inspect_defects", "next_offset", "critical-review", "reverse", "lighting"] {
        assert!(text.contains(check), "{check}");
    }
    let exact = document.execute(json!({"command":"help","intent":"capture"})).unwrap();
    assert_eq!(guide["signatures"]["capture"], exact["signatures"]["capture"]);
    assert!(exact.get("procedure").is_none());
    assert!(document.execute(json!({"command":"help","brief":true})).is_err());
    assert!(document.execute(json!({"command":"help","intent":"lamp","brief":1})).is_err());
}

#[test]
fn open_design_guidance_connects_the_situation_to_visible_structure() {
    let mut document = atk_mesh::Document::empty();
    let guide = document.execute(json!({
        "command":"help","intent":"fantasy merchant wagon","brief":true
    })).unwrap();
    let procedure = guide["procedure"].as_str().unwrap();
    let concept = procedure.find("different physical demands").unwrap();
    let structure = procedure.find("inspect the structure").unwrap();
    let repeat = procedure.find("object_instance").unwrap();
    assert!(concept < structure && structure < repeat);

    let review = document.execute(guide["review"].clone()).unwrap();
    let text = review["text"].as_str().unwrap();
    assert!(text.contains("operator's side"));
    assert!(text.contains("structure or materials"));
    assert!(text.contains("inspect_defects"));
    let full = document.execute(json!({"command":"help","topic":"modelling-intent","limit":256})).unwrap();
    let text = full["text"].as_str().unwrap();
    assert!(text.contains("Supporting structure"));
    assert!(text.contains("Skip alternatives for faithful reproductions"));
}

#[test]
fn craftsmanship_guidance_reaches_both_blockout_and_review() {
    let mut document = atk_mesh::Document::empty();
    let guide = document
        .execute(json!({
            "command":"help","intent":"traveller backpack","brief":true
        }))
        .unwrap();
    let procedure = guide["procedure"].as_str().unwrap();
    assert!(procedure.find("form-and-fit").unwrap() < procedure.find("object_instance").unwrap());
    let topic = document
        .execute(json!({"command":"help","topic":"form-and-fit"}))
        .unwrap();
    let text = topic["text"].as_str().unwrap();
    assert!(text.contains("object craftsmanship"));
    assert!(text.contains("material, construction, weight or use"));
    let review = document.execute(guide["review"].clone()).unwrap();
    assert!(review["text"]
        .as_str()
        .unwrap()
        .contains("Keep the stronger version"));
}

#[test]
fn playable_interior_discovery_checks_composition_before_repetition() {
    let mut document = atk_mesh::Document::empty();
    let guide = document.execute(json!({
        "command":"help","intent":"space station module with a playable interior","brief":true
    })).unwrap();
    let techniques = guide["techniques"].as_array().unwrap();
    assert!(techniques.iter().any(|card| card["read"]["topic"] == "modelling-intent"));

    let procedure = guide["procedure"].as_str().unwrap();
    let viewpoint = procedure.find("eye height").unwrap();
    let repetition = procedure.find("object_instance").unwrap();
    assert!(viewpoint < repetition);
    assert!(procedure.contains("change the layout"));

    let review = document.execute(guide["review"].clone()).unwrap();
    let text = review["text"].as_str().unwrap();
    assert!(text.contains("approach and arrival"));
    assert!(text.contains("inspect_defects"));
}

#[test]
fn offline_discovery_reuses_grouped_schema_and_brief() {
    let run = |args: &[&str]| {
        std::process::Command::new(env!("CARGO_BIN_EXE_atk-mesh-cli")).args(args).output().unwrap()
    };
    let grouped = run(&["discover", "--commands", "capture", "revolve"]);
    let schema = run(&["--command", r#"{"command":"mesh_schema","names":["capture","revolve"]}"#]);
    assert!(grouped.status.success());
    assert_eq!(grouped.stdout, schema.stdout);
    assert!(!run(&["discover", "--commands"]).status.success());
    assert!(!run(&["discover", "--brief"]).status.success());
    let brief = run(&["discover", "--brief", "industrial lamp"]);
    let reply: serde_json::Value = serde_json::from_slice(&brief.stdout).unwrap();
    assert_eq!(reply["result"]["review"]["topic"], "assembly-review");
}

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
fn spatial_acceptance_requires_explicit_contact_allowances() {
    let root = std::env::temp_dir().join(format!("mesh-acceptance-{}", std::process::id()));
    let mut session = Session::new(root.clone()).unwrap();
    let duplicate = session.execute(json!({"command":"object_duplicate","object":1,"name":"Duplicate"}));
    assert_eq!(duplicate["ok"], true);
    assert_eq!(session.preview_spatial()["status"], "needs_repair");
    for request in [
        json!({"command":"region_define","name":"original","object":1,"faces":[1,2,3,4,5,6]}),
        json!({"command":"region_define","name":"copy","object":2,"faces":[7,8,9,10,11,12]}),
        json!({"command":"intersection_allow","regions":["original","copy"],"reason":"Paired test surfaces"}),
    ] {
        let reply = session.execute(request);
        assert_eq!(reply["ok"], true, "{reply}");
    }
    assert_eq!(session.preview_spatial()["status"], "intentional");
    drop(session);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn search_is_read_only_and_topics_resolve() {
    let root = std::env::temp_dir().join(format!("mesh-intent-{}", std::process::id()));
    let mut session = Session::new(root.clone()).unwrap();
    let initial = session.state();
    let quick = session.execute(json!({"command":"help","topic":"skill"}));
    assert!(quick["result"]["text"].as_str().unwrap().contains("mesh_edit"));
    let combined = session.execute(json!({"command":"help","intent":"lathe, paint, object_move and query_mesh"}));
    let guide = &combined["result"];
    for command in ["revolve", "vertex_color_set", "object_move", "query_mesh"] {
        assert!(guide["signatures"][command].is_object(), "{guide}");
    }
    assert!(guide["workflow"].as_str().unwrap().contains("spatial.status"));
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

#[test]
fn curved_cage_guidance_is_discoverable() {
    let mut document = atk_mesh::Document::empty();
    for intent in ["build a draped cloak", "loft a deforming limb", "loft warped quads for a panel"] {
        let result = document.execute(json!({"command":"help","intent":intent})).unwrap();
        let read = &result["techniques"][0]["read"];
        assert_eq!(read["topic"], "loft-topology", "{intent}");
        let page = document.execute(read.clone()).unwrap();
        let text = page["text"].as_str().unwrap();
        assert!(text.contains("warped_quads") && text.contains("strain"));
    }
    for topic in ["character-construction", "joint-deformation-topology", "vehicle-body-surfacing"] {
        let page = document.execute(json!({"command":"help","topic":topic})).unwrap();
        assert!(page["text"].as_str().unwrap().contains("loft-topology"), "{topic}");
    }
}

#[test]
fn character_briefs_and_transition_studies() {
    let mut document = atk_mesh::Document::empty();
    for (intent, topic) in [
        ("build a bald man in underwear for a military shooter", "character-construction"),
        ("build a human man character for a military shooter masculine and bauld", "character-construction"),
        ("make a stylised female adventurer", "character-construction"),
        ("create a muscular fantasy creature", "character-construction"),
        ("make an articulated humanoid robot", "character-construction"),
        ("create a realistic human head", "anatomical-edge-flow"),
        ("animate a walking character", "motion-authoring"),
    ] {
        let result = document.execute(json!({"command":"help","intent":intent})).unwrap();
        assert_eq!(result["techniques"][0]["read"]["topic"], topic, "{intent}");
    }
    let result = document.execute(json!({"command":"help","intent":"a the with for"})).unwrap();
    assert_eq!(result["techniques"], json!([]));

    for topic in ["character-construction", "character-proportions", "hands-and-feet", "body-anatomical-edge-flow", "joint-deformation-topology"] {
        let page = document.execute(json!({"command":"help","topic":topic})).unwrap();
        let text = page["text"].as_str().unwrap();
        assert!(!text.is_empty());
        if matches!(topic, "body-anatomical-edge-flow" | "joint-deformation-topology") {
            let study = text.lines().find(|line| line.trim_start().starts_with('{')).unwrap();
            let request = serde_json::from_str(study).unwrap();
            let mut study = atk_mesh::Document::empty();
            let result = study.execute(request).unwrap();
            assert_eq!(result["topology"]["non_manifold_edges"], 0);
            assert_eq!(result["topology"]["disconnected_components"], 1, "{}", result["topology"]);
        }
    }
}

#[test]
fn automatic_cell_guidance_respects_layout_and_opt_out() {
    let mut construction = atk_mesh::Construction::default();
    let mut seen = Default::default();
    for request in [
        json!({"command":"build_structure","name":"Head","options":{"network":{}}}),
        json!({"command":"build_structure","name":"Torso","options":{"seed":{}}}),
        json!({"command":"build_structure","name":"Head","suggestions":false}),
        json!({"command":"transaction","commit":false,"commands":[{"command":"build_structure","name":"Head"}]}),
    ] {
        assert!(!construction.observe(&request));
    }
    for (name, topic) in [("Torso", "body-anatomical-edge-flow"), ("Head", "anatomical-edge-flow"), ("Left leg", "edge-networks"), ("Right leg", "joint-deformation-topology")] {
        assert!(construction.observe(&json!({"command":"build_structure","name":name})));
        let mut result = json!({});
        construction.suggest(&mut result, &mut seen);
        assert_eq!(result["suggestion"]["request"]["topic"], topic);
    }
}

#[test]
fn session_warns_about_head_cells_once_and_links_to_readable_help() {
    let root = std::env::temp_dir().join(format!("mesh-character-advice-{}", std::process::id()));
    let mut session = Session::new(root.clone()).unwrap();
    let build = |name: &str| json!({
        "command":"build_structure", "name":name,
        "recipe":{"bounds":[[-1.5,-1.5,-1.5],[1.5,1.5,1.5]],
                  "parts":[{"kind":"volume","id":"shell","radii":[1,0.9,0.8]}]},
        "options":{"spacing":0.25}
    });
    let first = session.execute(build("Head"));
    assert_eq!(first["ok"], true, "{first}");
    let request = &first["result"]["suggestion"]["request"];
    assert_eq!(request["topic"], "anatomical-edge-flow");
    let help = session.execute(request.clone());
    assert_eq!(help["ok"], true);

    let second = session.execute(build("Jaw"));
    assert_eq!(second["ok"], true);
    assert_ne!(second["result"]["suggestion"]["request"], *request);
    drop(session);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn art_direction_reaches_existing_modelling_and_review_topics() {
    let cli = env!("CARGO_BIN_EXE_atk-mesh-cli");
    let search = std::process::Command::new(cli).args(["discover", "art direction"]).output().unwrap();
    assert!(search.status.success());
    let reply: serde_json::Value = serde_json::from_slice(&search.stdout).unwrap();
    assert_eq!(reply["result"]["techniques"][0]["read"]["topic"], "modelling-intent");

    for (topic, cue) in [
        ("modelling-intent", "specific moment"),
        ("modelling-intent", "player eye height"),
        ("modelling-intent", "three distinct concepts"),
        ("modelling-intent", "supported section"),
        ("modelling-intent", "standalone asset"),
        ("modelling-intent", "Form before detail"),
        ("modelling-intent", "Modelling hierarchy"),
        ("modelling-intent", "Work recursively"),
        ("modelling-intent", "check the child in its parent"),
        ("modelling-intent", "solo_collections"),
        ("modelling-intent", "group.collection"),
        ("workflow", "modelling-intent"),
        ("character-construction", "gesture"),
        ("construction-and-feature-importance", "sightlines"),
        ("critical-review", "intentional regularity"),
        ("critical-review", "read the image before the brief"),
        ("critical-review", "Inspect each prominent object individually"),
        ("critical-review", "clear the solo filter"),
    ] {
        let output = std::process::Command::new(cli).args(["discover", "--topic", topic]).output().unwrap();
        assert!(output.status.success(), "{topic}");
        let page: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        let text = page["result"]["text"].as_str().unwrap();
        assert!(text.contains(cue), "{topic}");
    }
}

#[test]
fn static_vehicle_brief_reaches_the_visual_checkpoint() {
    let discover = |args: &[&str]| {
        let output = std::process::Command::new(env!("CARGO_BIN_EXE_atk-mesh-cli"))
            .args(args)
            .output()
            .unwrap();
        assert!(output.status.success());
        serde_json::from_slice::<serde_json::Value>(&output.stdout).unwrap()["result"].clone()
    };
    let results = discover(&["discover", "manufactured truck"]);
    let topic = results["techniques"][0]["read"]["topic"].as_str().unwrap();
    assert_eq!(topic, "construction-and-feature-importance");
    let page = discover(&["discover", "--topic", topic]);
    let text = page["text"].as_str().unwrap();
    for cue in ["cross-section", "form:true", "Skip small edits", "critical-review"] {
        assert!(text.contains(cue), "{cue}");
    }
    let reference = discover(&["discover", "--topic", "reference-modelling-workflow"]);
    let workflow = reference["text"].as_str().unwrap();
    assert!(workflow.contains("Batch resolved edits within a milestone"));
    assert!(!workflow.contains("after each change"));
    for route in ["workflow", "hard-surface-modeling", "primary-form-blockout", "blockout-review", "vehicle-body-surfacing"] {
        let page = discover(&["discover", "--topic", route]);
        assert!(page["text"].as_str().unwrap().contains(topic), "{route}");
    }
    let review = discover(&["discover", "--topic", "critical-review"]);
    assert!(review["text"].as_str().unwrap().contains("only for a fit or motion brief"));
}

#[test]
fn assembly_review_is_discoverable_before_modelling() {
    let cli = env!("CARGO_BIN_EXE_atk-mesh-cli");
    for (topic, evidence) in [
        ("reference-modelling-workflow", "actual images"),
        ("construction-and-feature-importance", "through every layer"),
        ("critical-review", "intentional_count"),
    ] {
        let page = std::process::Command::new(cli).args(["discover", "--topic", topic]).output().unwrap();
        let reply: serde_json::Value = serde_json::from_slice(&page.stdout).unwrap();
        assert!(reply["result"]["text"].as_str().unwrap().contains(evidence), "{topic}");
    }
}

#[test]
fn portrait_advice_survives_neutral_names_and_offline_builds() {
    let root = std::env::temp_dir().join(format!("mesh-portrait-guidance-{}", std::process::id()));
    let mut session = Session::new(root.clone()).unwrap();
    let brief = json!({"command":"intent","description":"An original human portrait bust"});
    let saved = session.execute(brief.clone());
    let read = &saved["result"]["suggestion"]["request"];
    assert_eq!(read["topic"], "anatomical-edge-flow", "{saved}");
    assert!(session.execute(brief.clone())["result"].get("suggestion").is_none());

    let page = session.execute(read.clone());
    let text = page["result"]["text"].as_str().unwrap();
    let example = text.lines().find(|line| line.trim_start().starts_with(r#"{"command":"surface_add""#)).unwrap();
    let patch: serde_json::Value = serde_json::from_str(example).unwrap();
    let before = session.batch_summary()["counts"]["faces"].as_u64().unwrap();
    let study = session.execute(patch);
    assert_eq!(study["ok"], true, "{study}");
    assert_eq!(session.batch_summary()["counts"]["faces"], before + 210);
    assert!(study["result"].get("suggestion").is_none());

    let points: Vec<_> = (0..65 * 65).map(|i| [i % 65, i / 65, 0]).collect();
    let polygons: Vec<_> = (0..64 * 64).map(|i| {
        let start = i + i / 64;
        [start, start + 1, start + 66, start + 65]
    }).collect();
    let grid = json!({"command":"surface_add","name":"Study","points":points,"polygons":polygons});
    let edit = session.execute(grid.clone());
    assert_eq!(edit["result"]["suggestion"]["request"], *read);
    assert!(edit["result"]["suggestion"]["reason"].as_str().unwrap().contains("4096 explicit"));
    drop(session);

    let recipe = root.join("portrait.json");
    std::fs::write(&recipe, json!([brief, grid]).to_string()).unwrap();
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_atk-mesh-cli"))
        .current_dir(&root)
        .args(["--new-workspace", "native", "--file", "portrait.json", "--output", "portrait.glb"])
        .output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let receipt: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(receipt["result"]["suggestion"]["request"], *read);
    assert!(!root.join("native/sessions").exists());
    let workflow = std::fs::read(root.join("native/workflow.json")).unwrap();
    let saved: serde_json::Value = serde_json::from_slice(&workflow).unwrap();
    assert_eq!(saved["workflow"]["intent"], receipt["result"]["modelling_intent"]);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn explicit_density_counts_committed_edits_once_and_respects_opt_out() {
    let mut construction = atk_mesh::Construction::default();
    let mut seen = Default::default();
    let surface = json!({"command":"surface_add","polygons":vec![[0,1,2];2048]});
    let mut result = json!({"counts":{"faces":20000}});
    construction.observe(&json!({"command":"transaction","commit":false,"commands":[surface]}));
    construction.observe(&json!({"command":"surface_add","suggestions":false,"polygons":surface["polygons"]}));
    construction.observe(&json!({"command":"surface_add","flow":{"bands":[]}}));
    construction.observe(&surface);
    construction.suggest(&mut result, &mut seen);
    assert!(result.get("suggestion").is_none());
    construction.observe(&json!({"command":"transaction","commit":true,"commands":[surface]}));
    construction.suggest(&mut result, &mut seen);
    assert_eq!(result["suggestion"]["request"]["topic"], "edge-networks");
    result.as_object_mut().unwrap().remove("suggestion");
    construction.suggest(&mut result, &mut seen);
    assert!(result.get("suggestion").is_none());
}

#[test]
fn brief_guidance_distinguishes_portraits_from_product_faces() {
    let root = std::env::temp_dir().join(format!("mesh-subject-{}", std::process::id()));
    let mut session = Session::new(root.clone()).unwrap();
    for (description, topic) in [
        ("The face of a watch", None),
        ("A jacket with a lining", Some("physical-construction")),
        ("A full body human character", Some("character-construction")),
        ("An industrial vehicle", Some("construction-and-feature-importance")),
        ("A human face", Some("anatomical-edge-flow")),
    ] {
        let result = session.execute(json!({"command":"intent","description":description}));
        assert_eq!(result["result"]["suggestion"]["request"]["topic"].as_str(), topic);
    }
    drop(session);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn static_glb_discovery_distinguishes_native_assembly() {
    let mut document = atk_mesh::Document::empty();
    let guide = document.execute(json!({"command":"help","intent":"import GLB with UVs and vertex colours"})).unwrap();
    assert_eq!(guide["techniques"][0]["read"]["topic"], "importing-glb-geometry");
    assert!(guide["signatures"]["import_glb"].is_object());
    assert!(guide["signatures"]["import_mesh"].is_null());
}

#[test]
fn modular_character_gear_discovers_native_mesh_import() {
    let mut document = atk_mesh::Document::empty();
    let intent = "modular character gear assembly from a sibling workspace";
    let guide = document.execute(json!({"command":"help","intent":intent})).unwrap();
    let card = &guide["techniques"][0];
    assert_eq!(card["read"]["topic"], "modular-equipment-import");
    let signature = &guide["signatures"]["import_mesh"];
    assert_eq!(signature["required"], json!(["name"]));
    for key in ["name", "path", "session", "source_revision", "objects", "scale", "value", "bone"] {
        assert!(signature["parameters"].as_array().unwrap().contains(&json!(key)), "{key}");
    }
    let topic = document.execute(card["read"].clone()).unwrap();
    let text = topic["text"].as_str().unwrap();
    for term in ["import_mesh", "Chest", "operation.object_map", "include_neighbors"] {
        assert!(text.contains(term), "{term}");
    }
}
