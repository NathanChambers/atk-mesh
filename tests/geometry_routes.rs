use atk_mesh::Document;
use serde_json::{Value, json};

fn run(doc: &mut Document, request: Value) -> Value {
    doc.execute(request).unwrap()
}

fn ring(n: usize, z: f64) -> Value {
    let points: Vec<_> = (0..n)
        .map(|i| {
            let t = std::f64::consts::TAU * i as f64 / n as f64;
            [t.cos(), t.sin(), z]
        })
        .collect();
    json!(points)
}

#[test]
fn mixed_strip_reuses_boundary_and_guards_revision() {
    let mut doc = Document::empty();
    run(
        &mut doc,
        json!({"command":"connect","action":"strip","name":"tube","closed":true,"sections":[ring(8,0.),ring(8,1.)]}),
    );
    let rim: Vec<_> = (9..=16).collect();
    let preview = run(
        &mut doc,
        json!({"command":"connect","action":"strip","object":1,"mode":"append","closed":true,"preview":true,"sections":[rim,ring(8,2.)]}),
    );
    assert_eq!(preview["impact"]["vertices_added"], 8);
    run(&mut doc, preview["apply"].clone());
    assert!(doc.execute(preview["apply"].clone()).is_err());
    run(&mut doc, json!({"command":"undo"}));
    assert_eq!(
        run(&mut doc, json!({"command":"inspect_topology","object":1}))["faces"],
        8
    );
}

#[test]
fn transition_accepts_rotated_and_reversed_rims() {
    let mut doc = Document::empty();
    run(
        &mut doc,
        json!({"command":"connect","action":"strip","name":"first","closed":true,"sections":[ring(16,-0.8),ring(16,-0.4)]}),
    );
    run(
        &mut doc,
        json!({"command":"connect","action":"strip","object":1,"mode":"append","closed":true,"sections":[ring(8,0.4),ring(8,0.8)]}),
    );
    let mut a: Vec<_> = (17..=32).rev().collect();
    a.rotate_left(5);
    let b: Vec<_> = (33..=40).collect();
    let mut q = json!({"command":"connect","action":"strip","route":"transition","object":1,"mode":"append","loops":[a,b],"face_budget":30,"preview":true});
    assert!(doc.execute(q.clone()).unwrap_err().contains("budget"));
    q["face_budget"] = json!(60);
    let plan = run(&mut doc, q);
    run(&mut doc, plan["apply"].clone());
    let check = run(&mut doc, json!({"command":"inspect_topology","object":1}));
    assert_eq!(check["faces"], 52);
    assert_eq!(check["quads"], 52);
}

#[test]
fn aligned_opening_can_have_vertical_walls() {
    let mut doc = Document::empty();
    run(
        &mut doc,
        json!({"command":"object_create_box","name":"Panel","min":[-3,-2,-1],"max":[3,2,0]}),
    );
    for (name, z) in [("lip", 0.), ("throat", -0.5)] {
        run(
            &mut doc,
            json!({"command":"form_guide_set","name":name,"closed":true,"points":[[-2,-1,z],[2,-1,z],[2,1,z],[-2,1,z]]}),
        );
    }
    let plan = run(
        &mut doc,
        json!({"command":"retopologize","action":"preview","object":1,"faces":[2],"opening_guides":["lip","throat"],"guide_sampling":"landmarks"}),
    );
    run(&mut doc, plan["apply"].clone());
}

#[test]
fn split_preserves_three_open_ends() {
    let mut doc = Document::empty();
    let ellipse = |n, x: f64, z, width: f64, height: f64| {
        (0..n)
            .map(|i| {
                let t = std::f64::consts::TAU * i as f64 / n as f64;
                [x + width * t.cos(), height * t.sin(), z]
            })
            .collect::<Vec<_>>()
    };
    run(
        &mut doc,
        json!({"command":"connect","action":"strip","name":"fork","closed":true,
        "sections":[ellipse(24,0.,-1.,1.15,0.5),ellipse(24,0.,-0.65,1.15,0.5)]}),
    );
    for x in [-0.58, 0.58] {
        run(
            &mut doc,
            json!({"command":"connect","action":"strip","object":1,"mode":"append","closed":true,
            "sections":[ellipse(12,x,0.55,0.43,0.39),ellipse(12,x,0.8,0.43,0.39)]}),
        );
    }
    let loops = [(25, 49), (49, 61), (73, 85)].map(|(a, b)| (a..b).collect::<Vec<_>>());
    run(
        &mut doc,
        json!({"command":"connect","action":"strip","object":1,"mode":"append","route":"branch","loops":loops}),
    );
    let report = run(&mut doc, json!({"command":"inspect_topology","object":1}));
    assert_eq!(report["boundary_vertices"], 48);
    assert_eq!(report["faces"], report["quads"]);
}

#[test]
fn bending_and_parallel_transport_preserve_start() {
    let mut doc = Document::empty();
    run(
        &mut doc,
        json!({"command":"connect","action":"strip","name":"tube","closed":true,"sections":[ring(8,0.),ring(8,1.),ring(8,2.)]}),
    );
    let ids: Vec<_> = (1..=24).collect();
    let mut q = json!({"command":"deform","action":"section","origin":[0,0,0],"object":1,"normal":[0,0,1],"width_axis":[1,0,0],"vertices":ids,"preview":true});
    let saved = run(&mut doc, json!({"command":"save"}));
    for bend in [
        json!({"length":2,"angle_degrees":-45}),
        json!({"length":2,"path":[[0,0,0],[0,0,1],[0.4,0,2]],"roll_degrees":12}),
    ] {
        q["bend"] = bend;
        let result = run(&mut doc, q.clone());
        assert_eq!(result["impact"]["connectivity_changed"], false);
        run(&mut doc, result["apply"].clone());
        let after = run(&mut doc, json!({"command":"save"}));
        for i in 1..=8 {
            assert_eq!(
                saved["mesh"]["vertices"][i.to_string()],
                after["mesh"]["vertices"][i.to_string()]
            );
        }
        run(&mut doc, json!({"command":"undo"}));
    }
    q["bend"] = json!({"length":2,"path":[[0,0,0],[0,0,0]]});
    assert!(doc.execute(q).is_err());
}

#[test]
fn free_strip_compares_curved_layouts_and_preserves_budget() {
    let mut doc = Document::empty();
    let sections: Vec<_> = (0..=8)
        .map(|i| {
            (0..=8)
                .map(|j| {
                    let u = j as f64 / 8.;
                    [u * 4., i as f64 / 8., u.powi(4)]
                })
                .collect::<Vec<_>>()
        })
        .collect();
    let q = json!({"command":"connect","action":"strip","name":"strip","sections":sections,"compare_layouts":true,"preview":true});
    let report = run(&mut doc, q);
    let options = &report["geometry"]["alternatives"];
    assert_eq!(options.as_array().unwrap().len(), 2);
    assert_ne!(
        options[0]["apply"]["sections"],
        options[1]["apply"]["sections"]
    );
    let plan = &options[1];
    assert_eq!(plan["quality"]["faces"], 64);
    assert!(plan["max_sample_drift"].is_number());
    run(&mut doc, plan["apply"].clone());
    assert!(doc.execute(options[0]["apply"].clone()).is_err());
    let check = run(&mut doc, json!({"command":"inspect_topology","object":1}));
    assert_eq!(check["aspect_p95"], plan["quality"]["aspect_p95"]);
}

#[test]
fn return_constraints_distinguish_flush_missing_and_ambiguous_layers() {
    let mut doc = Document::empty();
    let path = [
        (-2., 0.),
        (-1., 0.),
        (0., 0.),
        (1., 0.),
        (2., 0.),
        (2., 0.5),
        (1., 0.5),
        (0., 0.5),
        (0., 0.7),
        (1., 0.7),
        (1.6, 0.7),
    ];
    let rows = path.map(|(x, z)| [[x, -1., z], [x, 1., z]]);
    run(
        &mut doc,
        json!({"command":"connect","action":"strip","name":"fold","sections":rows}),
    );
    let saved = run(&mut doc, json!({"command":"save"}));
    let mut query = json!({"command":"inspect_topology","object":1,"constraints":{"subdivide":true,"rays":[
        {"kind":"return","start":[1,0,-1],"end":[1,0,2],"min_gap":0.4,"thickness":[0.15,0.25]},
        {"kind":"flush","start":[-1,0,-1],"end":[-1,0,2],"target":[-1,0,0],"tolerance":0.01}
    ]}});
    let report = run(&mut doc, query.clone());
    assert_eq!(report["constraints"]["passed"], true, "{report}");
    assert_eq!(saved, run(&mut doc, json!({"command":"save"})));
    query["constraints"]["rays"][0]["kind"] = json!("flush");
    query["constraints"]["rays"][1]["kind"] = json!("return");
    let bad = run(&mut doc, query);
    let rays = &bad["constraints"]["cage"]["rays"];
    assert_eq!(rays["samples"][0]["reason"], "ambiguous layers");
    assert_eq!(rays["samples"][1]["reason"], "missing layer");
}

#[test]
fn triangle_clearance_and_travel_guard_rolled_edges() {
    let mut doc = Document::empty();
    run(
        &mut doc,
        json!({"command":"connect","action":"strip","name":"base","sections":[[[-2,-2,0],[2,-2,0]],[[-2,0,0],[2,0,0]]]}),
    );
    let mut q = json!({"command":"connect","action":"strip","mode":"append","object":1,
        "sections":[[3,4],[[-2,2,0],[2,2,0]]],"roll":{"axis":[0,0,1],"thickness":[0.2,0.3],"rows":3,"max_move":0.4},
        "preview":true,"constraints":{"sphere":{"center":[0,-1,0],"radius":0.5}}});
    let denied = run(&mut doc, q.clone());
    assert!(denied.get("apply").is_none());
    assert_eq!(denied["constraints"]["cage"]["sphere"]["clearance"], -0.5);
    q["constraints"]["sphere"]["center"] = json!([0, -1, -1]);
    let ok = run(&mut doc, q.clone());
    assert!(ok["apply"].is_object());
    q["roll"]["max_move"] = json!(0.05);
    assert!(doc.execute(q).unwrap_err().contains("travel"));
    run(&mut doc, ok["apply"].clone());
    run(&mut doc, json!({"command":"undo"}));
    assert_eq!(
        run(&mut doc, json!({"command":"inspect_topology","object":1}))["faces"],
        1
    );
}
