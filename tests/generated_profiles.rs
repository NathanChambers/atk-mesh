use atk_mesh::Document;
use serde_json::json;

#[test]
fn warped_loft_keeps_rows_and_uvs_through_subdivision() {
    let mut document = Document::empty();
    let result = document.execute(json!({
        "command":"loft","name":"Cloth","closed":false,"side_faces":"warped_quads",
        "uv":{"side_region":[0,0,1,1],"cap_region":[0,0,1,1]},
        "contours":[[[-2,1,0],[0,1,-1],[2,1,0]],[[-3,0,0],[0,0,-2.5],[3,0,0]],
                    [[-4,-1,0],[0,-1,-3],[4,-1,0]]]
    })).unwrap();
    assert_eq!(result["operation"]["side_faces"], "warped_quads");
    assert!(result["operation"].get("side_diagonal").is_none());
    assert_eq!(result["mesh"]["faces"]["1"], json!([1,2,5,4]));
    assert_eq!(result["mesh"]["faces"].as_object().unwrap().len(), 4);

    document.execute(json!({"command":"refine","action":"subdivide",
        "source":1,"name":"Smooth cloth","levels":2})).unwrap();
    document.execute(json!({"command":"object_delete","object":1})).unwrap();
    let saved = document.execute(json!({"command":"save"})).unwrap();
    let faces = saved["mesh"]["faces"].as_object().unwrap();
    assert_eq!(faces.len(), 64);
    for (id, face) in faces {
        assert_eq!(face.as_array().unwrap().len(), 4);
        assert_eq!(saved["mesh"]["uvs"][id].as_object().unwrap().len(), 4);
    }
}

#[test]
fn warped_loft_rejects_foldovers_collapses_and_diagonal_options_atomically() {
    let mut document = Document::empty();
    let before = document.execute(json!({"command":"save"})).unwrap();
    let mut request = json!({"command":"loft","name":"Fold","closed":false,
        "side_faces":"warped_quads","contours":[[[0,0,0],[1,0,0]],[[1,1,0],[0,1,0]]]});
    for row in [json!([[1,1,0],[0,1,0]]), json!([[0,1,0],[0,1,0]]),
                json!([[0,1,0],[0.2,0.2,0]])] {
        request["contours"][1] = row;
        let error = document.execute(request.clone()).unwrap_err();
        assert!(error.contains("span 0"), "{error}");
        assert_eq!(document.execute(json!({"command":"save"})).unwrap(), before);
    }
    request["contours"][1] = json!([[0,1,0],[1,1,0.2]]);
    request["side_diagonal"] = json!("forward");
    assert!(document.execute(request).unwrap_err().contains("side_diagonal"));
}

#[test]
fn interpolated_loft_matches_explicit_sections() {
    let start = [
        [-1.0, 0.0, -1.0],
        [1.0, 0.0, -1.0],
        [1.0, 0.0, 1.0],
        [-1.0, 0.0, 1.0],
    ];
    let end = start.map(|[x, _, z]| [x * 0.5, 4.0, z * 0.5]);
    for (kind, first, last) in [("linear", 0.25, 0.75), ("smoothstep", 0.15625, 0.84375)] {
        let mut document = Document::default();
        let generated = document.execute(json!({
            "command":"loft","name":"Loft","contours":[start,end],"cap_start":true,"cap_end":true,
            "interpolation":{"type":kind,"segments":4}
        })).unwrap();
        let section =
            |t: f64| start.map(|[x, _, z]| [x * (1.0 - t / 2.0), 4.0 * t, z * (1.0 - t / 2.0)]);
        let mut explicit = Document::default();
        let sampled = explicit
            .execute(json!({
                "command":"loft","name":"Loft","cap_start":true,"cap_end":true,
                "contours":[start,section(first),section(0.5),section(last),end]
            }))
            .unwrap();
        assert_eq!(generated["validation"]["boundary_edges"], 0);
        assert_eq!(generated["mesh"]["vertices"], sampled["mesh"]["vertices"]);
        assert_eq!(generated["mesh"]["faces"], sampled["mesh"]["faces"]);
    }
}

#[test]
fn default_loft_preserves_twisted_rows_and_rejects_invalid_spans() {
    let mut doc = Document::empty();
    let result = doc.execute(json!({
        "command":"loft","name":"Taper","closed":true,
        "contours":[[[0,1.9,1.9],[0.51,1.47,1.9],[0,0.7,1.9],[-0.51,1.47,1.9]],
                    [[0,2.24,1.1],[0.73,1.49,1.1],[0,0.49,1.1],[-0.73,1.49,1.1]]]
    })).unwrap();
    assert_eq!(result["operation"]["side_faces"], "warped_quads");
    assert_eq!(result["operation"]["created_faces"].as_array().unwrap().len(), 4);
    assert_eq!(result["mesh"]["faces"]["1"], json!([1,2,6,5]));
    let before = doc.execute(json!({"command":"save"})).unwrap();
    for row in [json!([[1,1,0],[0,1,0]]), json!([[0,1,0],[0,1,0]])] {
        let failed = doc.execute(json!({
            "command":"loft","name":"Invalid","closed":false,
            "contours":[[[0,0,0],[1,0,0]],row]
        }));
        assert!(failed.unwrap_err().contains("span 0"));
        assert_eq!(doc.execute(json!({"command":"save"})).unwrap(), before);
    }
}

#[test]
fn strict_loft_and_quad_strip_report_warped_spans_and_roll_back() {
    let start = [[4, 0, 0], [5, 0, 0], [6, 0, 0]];
    let middle = [[4, 1, 0], [5, 1, 0], [6, 1, 0]];
    let warped = [[4, 2, 0], [5, 2, 0], [6, 2, 1]];
    let mut document = Document::default();
    let before = document.execute(json!({"command":"save"})).unwrap();

    for (command, section, contours) in [
        ("loft", 1, vec![start, middle, warped]),
        ("quad_strip", 0, vec![middle, warped]),
    ] {
        let mut request = json!({"command":command,"name":"Warped","closed":false,"contours":contours});
        if command == "loft" {
            request["side_faces"] = json!("quads");
        }
        let error = document.execute(request.clone()).unwrap_err();
        let next_section = section + 1;
        let location = format!(
            "{command} side between sections {section} and {next_section}, span 1 (vertex indices 1 and 2, zero-based)"
        );
        assert!(error.contains(&location), "{error}");
        assert!(
            error.contains("operation requires a planar face"),
            "{error}"
        );
        assert_eq!(document.execute(json!({"command":"save"})).unwrap(), before);

        let transaction = json!({
            "command":"transaction","commit":true,"commands":[
                {"command":"object_create_box","name":"Earlier edit","min":[8,0,0],"max":[9,1,1]},
                request
            ]
        });
        let transaction_error = document.execute(transaction).unwrap_err();
        assert_eq!(
            transaction_error,
            format!("transaction step 1 ({command}): {error}")
        );
        assert_eq!(document.execute(json!({"command":"save"})).unwrap(), before);
    }
}

#[test]
fn loft_reports_the_nonplanar_cap_section_and_rolls_back() {
    let start = [[4, 0, 0], [5, 0, 0], [5, 1, 0], [4, 1, 1]];
    let end = start.map(|[x, y, z]| [x, y, z + 2]);
    let mut document = Document::default();
    let before = document.execute(json!({"command":"save"})).unwrap();

    for (cap, section) in [("start", 0), ("end", 1)] {
        let mut request = json!({"command":"loft","name":"Warped cap","contours":[start,end]});
        request[format!("cap_{cap}")] = json!(true);

        let error = document.execute(request).unwrap_err();
        assert_eq!(
            error,
            format!("loft {cap} cap at section {section} must be planar")
        );
        assert_eq!(document.execute(json!({"command":"save"})).unwrap(), before);
    }
}

#[test]
fn radial_taper_and_ridge_match_explicit_samples() {
    let create = || {
        let mut document = Document::default();
        document
            .execute(json!({
                "command":"sweep","name":"Trunk","path":[[0,0,0],[0,1,0],[0,2,0],[0,3,0]],
                "profile":[[-1,-1],[1,-1],[1,1],[-1,1]]
            }))
            .unwrap();
        document
            .execute(json!({"command":"select_object","object":2}))
            .unwrap();
        document
    };
    let mut document = create();
    let generated = document.execute(json!({
        "command":"radial_profile","object":2,"axis":"Y",
        "profile":{"taper":{"range":[0,2],"offsets":[0.5,0],"ridge":{"amplitude":0.25,"cycles":1}}}
    })).unwrap();
    let mut explicit = create();
    let sampled = explicit
        .execute(json!({
            "command":"radial_profile","object":2,"axis":"Y","profile":[[0,0.5],[1,0.5],[2,0]]
        }))
        .unwrap();
    assert_eq!(generated["mesh"], sampled["mesh"]);

    let before = document.execute(json!({"command":"save"})).unwrap();
    assert!(
        document
            .execute(json!({
                "command":"radial_profile","object":2,"axis":"Y",
                "profile":{"taper":{"range":[0,2],"offsets":[0,-3]}}
            }))
            .is_err()
    );
    assert_eq!(document.execute(json!({"command":"save"})).unwrap(), before);
}
