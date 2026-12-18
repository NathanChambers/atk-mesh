use atk_mesh::Document;
use serde_json::{Value, json};

fn run(doc: &mut Document, q: Value) -> Value {
    doc.execute(q.clone())
        .unwrap_or_else(|err| panic!("{q}: {err}"))
}
fn panel(doc: &mut Document, z: f64, name: &str) {
    let rows: Vec<_> = (-1..=1)
        .map(|y| {
            (-1..=1)
                .map(|x| [x as f64, y as f64, z])
                .collect::<Vec<_>>()
        })
        .collect();
    run(
        doc,
        json!({"command":"connect","action":"strip","name":name,"sections":rows}),
    );
}
fn capture(doc: &mut Document) -> Value {
    run(
        doc,
        json!({"command":"capture","width":320,"height":240,"zoom":100,"yaw":0,"pitch":0,"mode":"topology"}),
    )
}
#[test]
fn alternatives_and_guarded_application() {
    let mut d = Document::empty();
    panel(&mut d, 0., "panel");
    let v = capture(&mut d);
    assert_eq!(v["clean"], true);
    let before = run(&mut d, json!({"command":"save"}));
    let mut q = json!({"command":"pick","view_id":v["view_id"],"at":[180,120],"radius_px":21});
    let a = run(&mut d, q.clone());
    assert_eq!(a["ambiguous"], true);
    assert_eq!(a["hit"]["vertices"], json!([5]));
    assert!(a["views"]["detail"]["png_base64"].is_string());
    q["candidate"] = json!("B");
    let b = run(&mut d, q.clone());
    assert_eq!(b["hit"]["vertices"], json!([6]));
    assert_ne!(a["png_base64"], b["png_base64"]);
    assert_eq!(before, run(&mut d, json!({"command":"save"})));
    run(&mut d, b["apply"].clone());
    assert_eq!(
        run(&mut d, json!({"command":"save"}))["mesh"]["selection"],
        json!([6])
    );
    assert!(d.execute(q).is_err());
    assert!(d.execute(a["apply"].clone()).is_err());
}
#[test]
fn foreground_occludes_filtered_background_even_in_perspective() {
    let mut d = Document::empty();
    panel(&mut d, 0., "back");
    panel(&mut d, 1., "front");
    for projection in ["perspective", "orthographic"] {
        let v = run(
            &mut d,
            json!({"command":"capture","projection":projection,"position":[0,0,5],"yaw":0,"pitch":0,"width":320,"height":240}),
        );
        for target in ["vertex", "edge", "face", "surface"] {
            let mut q =
                json!({"command":"pick","target":target,"at":[160,120],"view_id":v["view_id"]});
            let r = run(&mut d, q.clone());
            assert_eq!(r["hit"]["position"], json!([0., 0., 1.]));
            assert!(
                r["vertices"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .all(|v| v.as_u64().unwrap() > 9)
            );
            q["object"] = json!(1);
            assert!(d.execute(q).is_err());
        }
    }
    let solo = run(
        &mut d,
        json!({"command":"capture","solo_objects":[1],"yaw":0,"pitch":0}),
    );
    let q = json!({"command":"pick","view_id":solo["view_id"],"at":[400,300]});
    assert_eq!(run(&mut d, q)["vertices"], json!([5]));
}
#[test]
fn expand_and_reuse_typed_selection() {
    let mut d = Document::empty();
    panel(&mut d, 0., "panel");
    run(
        &mut d,
        json!({"command":"landmark_set","name":"center","vertices":[5]}),
    );
    let id = capture(&mut d)["view_id"].clone();
    for (mut q, count) in [
        (json!({"landmark":"center","expand":"rings"}), 5),
        (json!({"at":[120,120],"expand":"mirror"}), 2),
        (json!({"at":[120,120],"expand":"path","to":[200,120]}), 3),
        (json!({"at":[145,105],"target":"face","expand":"angle"}), 9),
        (
            json!({"at":[120,100],"target":"edge","expand":"boundary"}),
            8,
        ),
    ] {
        q["view_id"] = id.clone();
        q["command"] = json!("pick");
        let result = run(&mut d, q);
        assert_eq!(result["vertices"].as_array().unwrap().len(), count);
    }
    let rim = run(
        &mut d,
        json!({"command":"pick","view_id":id,"vertices":[1],"expand":"boundary","name":"rim"}),
    );
    assert_eq!(rim["selection"]["closed"], true);
    run(&mut d, rim["apply"].clone());
    let next = capture(&mut d);
    let saved = run(
        &mut d,
        json!({"command":"pick","view_id":next["view_id"],"vertices":{"selection":"rim"}}),
    );
    assert_eq!(saved["vertices"], rim["vertices"]);
}
#[test]
fn invalid_picks_are_read_only() {
    let mut d = Document::empty();
    panel(&mut d, 0., "panel");
    let id = capture(&mut d)["view_id"].clone();
    let rev = d.revision();
    for mut q in [
        json!({"at":[160,120],"candidate":"F"}),
        json!({"at":[-1,0]}),
        json!({"at":[2,2]}),
        json!({"vertices":[5],"expand":"boundary"}),
        json!({"at":[160,120],"expand":"feature"}),
        json!({"vertices":[999]}),
        json!({"faces":[1],"vertices":[1]}),
    ] {
        q["command"] = json!("pick");
        q["view_id"] = id.clone();
        assert!(d.execute(q).is_err());
        assert_eq!(d.revision(), rev);
    }
}

#[test]
fn guide_band_drives_a_guarded_family_edit() {
    let mut d = Document::empty();
    panel(&mut d, 0., "panel");
    run(
        &mut d,
        json!({"command":"form_guide_set","name":"line","closed":false,"points":[[-1,0,0],[1,0,0]]}),
    );
    let id = capture(&mut d)["view_id"].clone();
    let band = run(
        &mut d,
        json!({"command":"pick","view_id":id,"object":1,"name":"row","guide":"line","radius":0.1}),
    );
    assert_eq!(band["vertices"], json!([4, 5, 6]));
    run(&mut d, band["apply"].clone());
    let plan = run(
        &mut d,
        json!({"command":"deform","action":"region","object":1,"vertices":{"selection":"row"},"radius":0.5,"camera":{"yaw":0,"pitch":0,"width":800,"height":600,"zoom":100},"delta_pixels":[0,10],"preview":true}),
    );
    assert_eq!(plan["impact"]["vertices_moved"], 3);
    run(&mut d, plan["apply"].clone());
}
#[test]
fn crease_and_face_growth_stop_at_the_fold() {
    let mut d = Document::empty();
    run(
        &mut d,
        json!({"command":"connect","action":"strip","name":"fold","sections":[[[-1,0,0],[0,0,0],[0,0,1]],[[-1,1,0],[0,1,0],[0,1,1]]]}),
    );
    let id = capture(&mut d)["view_id"].clone();
    let edges = run(
        &mut d,
        json!({"command":"pick","view_id":id,"vertices":[2],"expand":"feature","angle":45}),
    );
    assert_eq!(edges["vertices"], json!([2, 5]));
    let small = run(
        &mut d,
        json!({"command":"pick","view_id":id,"faces":[1],"expand":"angle","angle":45}),
    );
    assert_eq!(small["faces"], json!([1]));
    let big = run(
        &mut d,
        json!({"command":"pick","view_id":id,"faces":[1],"expand":"angle","angle":95}),
    );
    assert_eq!(big["faces"], json!([1, 2]));
}
#[test]
fn sloped_ring_markers_match_membership() {
    let mut d = Document::empty();
    let rows: Vec<_> = (-4..=4)
        .map(|j| {
            (-4..=4)
                .map(|i| [i as f64, j as f64, (i * i - j * j) as f64 / 40.])
                .collect::<Vec<_>>()
        })
        .collect();
    run(
        &mut d,
        json!({"command":"connect","action":"strip","name":"grid","sections":rows}),
    );
    let v = run(
        &mut d,
        json!({"command":"capture","width":480,"height":400,"yaw":25,"pitch":27,"mode":"topology","zoom":40}),
    );
    let r = run(
        &mut d,
        json!({"command":"pick","view_id":v["view_id"],"at":[246,198],"radius_px":30,"expand":"rings","rings":3}),
    );
    assert_eq!(r["vertex_count"], 25);
    let bytes = atk_mesh::base64::decode(r["png_base64"].as_str().unwrap()).unwrap();
    let mut reader = png::Decoder::new(std::io::Cursor::new(bytes))
        .read_info()
        .unwrap();
    let mut pixels = vec![0; 480 * 400 * 3];
    reader.next_frame(&mut pixels).unwrap();
    let orange = pixels
        .chunks_exact(3)
        .filter(|p| *p == [242, 104, 14])
        .count();
    assert_eq!(orange, 25 * 29);
}

#[test]
fn area_pick_matches_lasso_and_drives_guided_patch() {
    let mut d = Document::empty();
    let rows: Vec<_> = (-4..=4)
        .map(|y| {
            (-4..=4)
                .map(|x| [x as f64, y as f64, 0.])
                .collect::<Vec<_>>()
        })
        .collect();
    run(
        &mut d,
        json!({"command":"connect","action":"strip","name":"sheet","sections":rows}),
    );
    run(
        &mut d,
        json!({"command":"form_guide_set","name":"ridge","closed":false,"points":[[-2,0,0],[0,0,0.3],[2,0,0]]}),
    );
    // Scramble numbering without changing a single polygon or its winding.
    let mut project = run(&mut d, json!({"command":"save"}));
    let faces = project["mesh"]["faces"].clone();
    let mut expected = Vec::new();
    for cell in 0..64 {
        let id = 1 + (cell * 23) % 64;
        project["mesh"]["faces"][id.to_string()] = faces[(cell + 1).to_string()].clone();
        if (2..6).contains(&(cell / 8)) && (2..6).contains(&(cell % 8)) {
            expected.push(id);
        }
    }
    expected.sort_unstable();
    run(&mut d, json!({"command":"load","project":project}));
    run(&mut d, json!({"command":"query_mesh","kind":"objects"}));
    let v = run(
        &mut d,
        json!({"command":"capture","width":320,"height":240,"zoom":50,"yaw":0,"pitch":0,"mode":"topology"}),
    );
    let id = &v["view_id"];
    let before = run(&mut d, json!({"command":"save"}));
    let polygon = json!([[120, 80], [200, 80], [200, 160], [120, 160]]);
    let old = run(
        &mut d,
        json!({"command":"inspect_lasso","view_id":id,"polygon":polygon}),
    );
    let lasso = run(
        &mut d,
        json!({"command":"pick","view_id":id,"polygon":polygon}),
    );
    let proposal = run(
        &mut d,
        json!({"command":"pick","view_id":id,"name":"patch","rect":[120,80,200,160],"anchor_pixels":[[120,120],[200,120]]}),
    );
    assert_eq!(before, run(&mut d, json!({"command":"save"})));
    assert_eq!(proposal["face_count"], 16);
    assert_eq!(proposal["faces"], json!(expected));
    assert_eq!(proposal["vertex_count"], 25);
    assert_eq!(proposal["faces"], old["lasso"]["faces"]);
    assert_eq!(proposal["faces"], lasso["faces"]);
    assert_eq!(
        proposal["reroute_inputs"],
        json!({"anchors":[39,43],"rows":4})
    );
    run(&mut d, proposal["apply"].clone());
    let mut edit = proposal["reroute_inputs"].clone();
    edit["command"] = json!("retopologize");
    edit["action"] = json!("preview");
    edit["object"] = json!(1);
    edit["guide"] = json!("ridge");
    edit["faces"] = json!({"selection":"patch"});
    let plan = run(&mut d, edit);
    assert_eq!(plan["impact"]["faces_removed"], 16);
    run(&mut d, plan["apply"].clone());
    assert!(d.execute(proposal["apply"].clone()).is_err());
}
#[test]
fn area_seeds_respect_occlusion_and_match_vertex_boxes() {
    let mut d = Document::empty();
    panel(&mut d, 0., "back");
    panel(&mut d, 1., "front");
    let id = capture(&mut d)["view_id"].clone();
    let rect = json!([115, 75, 205, 165]);
    let area = run(&mut d, json!({"command":"pick","view_id":id,"rect":rect}));
    assert_eq!(area["faces"], json!([5, 6, 7, 8]));
    assert!(
        d.execute(json!({"command":"pick","view_id":id,"rect":rect,"object":1}))
            .is_err()
    );
    let all = run(
        &mut d,
        json!({"command":"pick","view_id":id,"target":"vertex","through":true,"rect":rect}),
    );
    assert_eq!(all["vertex_count"], 18);
    let front = run(
        &mut d,
        json!({"command":"pick","view_id":id,"target":"vertex","rect":rect}),
    );
    let legacy = run(
        &mut d,
        json!({"command":"select_image","view_id":id,"rect":rect}),
    );
    assert_eq!(front["vertices"], legacy["mesh"]["selection"]);
    assert_eq!(front["vertex_count"], 9);
}
#[test]
fn reject_mixed_area_inputs_and_uncertain_anchors() {
    let mut d = Document::empty();
    panel(&mut d, 0., "panel");
    let id = capture(&mut d)["view_id"].clone();
    let rev = d.revision();
    for mut extra in [
        json!({"at":[160,120]}),
        json!({"polygon":[[0,0],[1,0],[0,1]]}),
        json!({"anchor_pixels":[[120,100],[200,120]]}),
        json!({"anchor_pixels":[[120,120],[160,80]]}),
        json!({"through":true}),
        json!({"min_coverage":1.1}),
        json!({"candidate":"B"}),
    ] {
        extra["command"] = json!("pick");
        extra["view_id"] = id.clone();
        extra["rect"] = json!([119, 79, 201, 161]);
        assert!(d.execute(extra).is_err());
    }
    assert_eq!(d.revision(), rev);
}
#[test]
fn boundary_intent_skips_interior_edges_and_help_routes_to_pick() {
    let mut d = Document::empty();
    panel(&mut d, 0., "panel");
    let id = capture(&mut d)["view_id"].clone();
    let r = run(
        &mut d,
        json!({"command":"pick","view_id":id,"at":[124,120],"target":"edge","expand":"boundary"}),
    );
    assert_eq!(r["vertex_count"], 8);
    let help = run(&mut d, json!({"command":"help","topic":"selection"}));
    assert!(help["text"].as_str().unwrap().contains("anchor_pixels"));
    for intent in [
        "select an area of faces",
        "lasso patch",
        "pick rim boundary",
    ] {
        let h = run(&mut d, json!({"command":"help","intent":intent}));
        assert_eq!(h["techniques"][0]["read"]["topic"], "visual-picking");
    }
}
