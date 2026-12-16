use atk_mesh::session::Session;
use serde_json::{Value, json};

fn editor(label: &str) -> Session {
    let root = std::env::temp_dir().join(format!("mesh-suggestion-{label}-{}", std::process::id()));
    Session::new(root).unwrap()
}

fn surface(x: f64) -> Value {
    json!({"command":"surface_add","name":format!("panel {x}"),"points":[[x,0,0],[x+1.,0,0],[x+1.,1,0],[x,1,0]],"polygons":[[0,1,2,3]]})
}

#[test]
fn overlapping_components_offer_one_runnable_section() {
    let mut session = editor("overlap");
    let a = session.execute(surface(5.));
    assert_eq!(a["ok"], true, "{a}");
    assert!(a["result"]["suggestion"].is_null());
    let b = session.execute(surface(7.));
    assert!(b["result"]["suggestion"].is_null());
    let mut off = surface(5.2);
    off["suggestions"] = json!(false);
    assert!(session.execute(off)["result"]["suggestion"].is_null());
    let c = session.execute(surface(5.4));
    let request = &c["result"]["suggestion"]["request"];
    assert_eq!(request["command"], "inspect_section", "{c}");
    let before = session.state();
    let section = session.execute(request.clone());
    assert_eq!(section["ok"], true, "{section}");
    assert!(!section["result"]["contours"].as_array().unwrap().is_empty());
    assert_eq!(before, session.state());
    let later = session.execute(surface(5.6));
    assert!(later["result"]["suggestion"].is_null());
    let contact = session.execute(json!({"command":"inspect_defects"}));
    let local = &contact["result"]["suggestion"]["request"];
    assert_eq!(local["command"], "query_neighborhood", "{contact}");
    assert_eq!(session.execute(local.clone())["ok"], true);
}

#[test]
fn hint_for_a_disconnected_region_works_in_full_mode() {
    let mut session = editor("region");
    let mut req = surface(3.);
    req["points"] = json!([
        [3, 0, 0],
        [4, 0, 0],
        [3, 1, 0],
        [3, 0, 1],
        [4, 0, 1],
        [3, 1, 1]
    ]);
    req["polygons"] = json!([[0, 1, 2], [3, 4, 5]]);
    let added = session.execute(req);
    let object = &added["result"]["operation"]["object"];
    let inspect = json!({"command":"inspect_region","object":object,"response":"full"});
    let result = session.execute(inspect.clone());
    let next = &result["result"]["suggestion"]["request"];
    assert_eq!(next["command"], "inspect_section", "{result}");
    assert_eq!(session.execute(next.clone())["ok"], true);
    assert!(session.execute(inspect)["result"]["suggestion"].is_null());
}

#[test]
fn help_cue_is_optional_and_does_not_loop() {
    let mut session = editor("help");
    let req = json!({"command":"help","topic":"silhouette-and-finish-pass"});
    let result = session.execute(req.clone());
    let next = result["result"]["suggestion"]["request"].clone();
    assert_eq!(next["topic"], "physical-construction");
    assert_eq!(session.execute(next)["ok"], true);
    assert!(session.execute(req)["result"]["suggestion"].is_null());
}

#[test]
fn construction_hints_skip_previews_and_do_not_repeat() {
    let mut session = editor("construction");
    let boxes: Vec<_> = (0..8).map(|i| {
        let x = 2*i;
        json!({"command":"object_create_box","name":format!("Part {i}"),"min":[x,0,0],"max":[x+1,1,1]})
    }).collect();
    let preview = session.execute(json!({"command":"transaction","commands":boxes,"commit":false}));
    assert_eq!(preview["ok"], true, "{preview}");
    assert!(preview["result"]["suggestion"].is_null());
    let result = session.execute(json!({"command":"transaction","commands":boxes,"commit":true}));
    let hint = &result["result"]["suggestion"]["request"];
    assert_eq!(hint["intent"], "layered contact", "{result}");
    assert_eq!(session.execute(hint.clone())["result"]["techniques"][0]["technique"], "Layered contact");
    let next = session.execute(json!({"command":"object_create_box","name":"next","min":[18,0,0],"max":[19,1,1]}));
    assert_eq!(next["ok"], true);
    assert!(next["result"]["suggestion"].is_null());
}

#[test]
fn regional_help_distinguishes_boundaries_and_components() {
    let mut session = Session::open_workspace(std::env::temp_dir().join(format!("region-help-{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()))).unwrap();
    session.execute(surface(0.));
    session.execute(surface(3.));
    let initial = session.state();
    let open = session.execute(json!({"command":"help","intent":"integrate padded panel","object":1,"faces":[1]}));
    assert_eq!(open["result"]["region"]["open_edges"], 4, "{open}");
    assert_eq!(open["result"]["techniques"][0]["technique"], "Surface-integrated detail");
    let focused = session.execute(json!({"command":"help","intent":"integrate raised padded panel ribbing on curved support","faces":[1]}));
    assert!(focused["result"]["techniques"].as_array().unwrap().iter()
        .all(|card| card["technique"] != "Panel joints and clear covers"));
    let separate = session.execute(json!({"command":"help","intent":"layered contact","faces":[1,2]}));
    assert_eq!(separate["result"]["region"]["components"], 2);
    let wrong = session.execute(json!({"command":"help","intent":"layered contact","object":1,"faces":[2]}));
    assert_eq!(wrong["ok"], false);
    assert_eq!(initial, session.state());
    session.execute(json!({"command":"select","vertices":[1,2]}));
    let selected = session.execute(json!({"command":"help","intent":"fold","region":"selection"}));
    assert_eq!(selected["result"]["region"]["faces"], 1, "{selected}");
}
