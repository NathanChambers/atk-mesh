use atk_mesh::{Document, command_catalog, discover_techniques};
use serde_json::{Value, json};

fn run(d: &mut Document, q: Value) -> Value {
    d.execute(q.clone())
        .unwrap_or_else(|error| panic!("{q}: {error}"))
}

fn rectangle(rows: usize, cols: usize) -> Value {
    let sections: Vec<_> = (0..=rows)
        .map(|i| {
            (0..=cols)
                .map(|j| [4. * j as f64 / cols as f64, i as f64 / rows as f64, 0.])
                .collect::<Vec<_>>()
        })
        .collect();
    json!({"command":"connect","action":"strip","name":"plate","preview":true,"sections":sections})
}

#[test]
fn preview_hints_follow_spacing_and_preserve_the_edit() {
    let mut d = Document::empty();
    let rev = d.revision();
    for (rows, cols, intent) in [(12, 12, "Density transition"), (6, 24, "Intersecting profiles")] {
        let mut query = rectangle(rows, cols);
        let plan = run(&mut d, query.clone());
        let help = run(&mut d, plan["suggestion"]["request"].clone());
        assert_eq!(help["techniques"][0]["technique"], intent);
        query["suggestions"] = json!(false);
        let quiet = run(&mut d, query);
        assert!(quiet.get("suggestion").is_none());
        assert_eq!(quiet["geometry"], plan["geometry"]);
        assert_eq!(quiet["apply"]["sections"], plan["apply"]["sections"]);
    }
    assert_eq!(rev, d.revision());
}

#[test]
fn guide_advice_uses_current_open_count() {
    let mut d = Document::empty();
    for i in 1..=4 {
        let guide = json!({"command":"form_guide_set","name":format!("line{i}"),"closed":false,"points":[[0,0,i],[1,0,i]]});
        let reply = run(&mut d, guide);
        let intent = reply["suggestion"]["request"]["intent"].as_str();
        match i {
            1 => assert!(intent.is_none()),
            4 => assert_eq!(intent, Some("Intersecting profiles")),
            _ => assert_eq!(intent, Some("Volume first")),
        }
    }
}

#[test]
fn every_public_action_has_matching_online_and_offline_parameters() {
    let mut doc = Document::empty();
    let mut count = 0;
    for tool in command_catalog::cli_tools() {
        let Some(actions) = tool["inputSchema"]["properties"]["action"]["enum"].as_array() else {
            continue;
        };
        let family = tool["name"].as_str().unwrap();
        if !matches!(
            family,
            "connect" | "deform" | "fit" | "refine" | "retopologize"
        ) {
            continue;
        }
        for action in actions {
            let key = action.as_str().unwrap();
            let result = discover_techniques(&json!({"intent":format!("{family} {key}")})).unwrap();
            let online = run(
                &mut doc,
                json!({"command":"help","family":family,"action":key}),
            );
            assert_eq!(result["parameters"], online);
            assert!(online["actions"][key]["required"].is_array());
            count += 1;
        }
    }
    assert_eq!(count, 27);
}

#[test]
fn spacing_suggestion_preserves_budget_and_input() {
    let mut d = Document::empty();
    let q = rectangle(12, 12);
    let plan = run(&mut d, q.clone());
    assert_eq!(plan["apply"]["sections"], q["sections"]);
    let s = &plan["geometry"]["sampling"];
    assert_eq!(s["face_budget"], 144);
    assert_eq!(s["suggested"]["rows"], 6);
    assert_eq!(s["suggested"]["columns"], 24);
    assert_eq!(plan["geometry"]["after"]["faces"], 144);
    assert_eq!(plan["geometry"]["before"]["faces"], 0);
    let balanced = run(&mut d, rectangle(6, 24));
    assert!(
        balanced["geometry"]["after"]["aspect_p95"]
            .as_f64()
            .unwrap()
            < 1.01
    );
    assert!(plan["geometry"]["after"]["aspect_p95"].as_f64().unwrap() > 3.9);
    assert_eq!(d.revision(), 0);
    let applied = run(&mut d, plan["apply"].clone());
    assert_eq!(applied["operation"], plan["operation"]);
}

#[test]
fn measurement_obeys_scope_and_taper_uses_selection() {
    let mut d = Document::empty();
    let proposal = run(&mut d, rectangle(2, 4));
    run(&mut d, proposal["apply"].clone());
    run(&mut d, json!({"command":"select","vertices":[1,2]}));
    run(
        &mut d,
        json!({"command":"freeze_surface","object":1,"name":"original"}),
    );
    let before = run(&mut d, json!({"command":"save"}));
    let q = json!({"command":"help","family":"deform","action":"taper","object":1});
    let result = run(&mut d, q.clone());
    assert_eq!(result["geometry"]["span"], json!([4., 1., 0.]));
    assert_eq!(result["geometry"]["active_in_scope"], 2);
    assert_eq!(result["geometry"]["selection_matches_scope"], false);
    assert_eq!(result["geometry"]["longest_axes"], json!(["X"]));
    assert_eq!(
        result["actions"]["taper"]["inputSchema"]["properties"]["profile"]["items"]["minItems"],
        3
    );
    let refs = run(
        &mut d,
        json!({"command":"help","family":"fit","action":"reference","object":1}),
    );
    assert_eq!(refs["geometry"]["references"], json!(["original"]));
    let mut subset = q.clone();
    subset["faces"] = json!([1]);
    assert_eq!(run(&mut d, subset)["geometry"]["vertices"], 4);
    let mut bad = q;
    bad["vertices"] = json!([9999]);
    assert!(d.execute(bad).is_err());
    assert_eq!(before, run(&mut d, json!({"command":"save"})));
}

#[test]
fn rejected_guesses_explain_actual_inputs_without_editing() {
    let mut d = Document::empty();
    let plan = run(&mut d, rectangle(2, 4));
    run(&mut d, plan["apply"].clone());
    let rev = d.revision();
    for (q, text) in [
        (
            json!({"command":"deform","action":"grab","object":1,"center":[0,0,0]}),
            "dabs",
        ),
        (
            json!({"command":"deform","action":"taper","axis":"x","profile":[[0,1],[1,2]]}),
            "scale1",
        ),
        (
            json!({"command":"deform","action":"taper","radial_scale":0.4}),
            "profile",
        ),
        (
            json!({"command":"fit","action":"reference","vertices":[1]}),
            "pinned",
        ),
    ] {
        let error = d.execute(q).unwrap_err();
        assert!(
            error.contains(text) && error.contains("discover"),
            "{error}"
        );
        assert_eq!(d.revision(), rev);
    }
}
