use atk_mesh::{Document, base64};
use serde_json::json;
use std::io::Cursor;

#[test]
fn image_patch_reports_visible_objects_and_creases_without_mutation() {
    let mut document = Document::default();
    document.execute(json!({
        "command":"object_create_box","name":"Neighbor","min":[0.20,-0.28,1.22],"max":[0.65,0.32,1.48]
    })).unwrap();
    document.execute(json!({
        "command":"object_create_box","name":"Hidden inside base","min":[-0.10,-0.10,-0.10],"max":[0.10,0.10,0.10]
    })).unwrap();
    let before = document.execute(json!({"command":"inspect"})).unwrap();
    let view = document.execute(json!({
        "command":"capture","mode":"topology","clean":true,"yaw":25,"pitch":16,"width":480,"height":360,"zoom":200
    })).unwrap();
    let rect = json!([100, 70, 380, 295]);
    let request = json!({"command":"inspect_patch","view_id":view["view_id"],"rect":rect});
    let context = document.execute(request.clone()).unwrap();
    assert_eq!(context["rect"], rect);
    assert_eq!(context["object_count"], 2);
    let objects = context["objects"].as_array().unwrap();
    assert_eq!(objects.len(), 2);
    assert!(
        objects
            .iter()
            .any(|object| object["name"] == "Neighbor" && object["label"].is_number())
    );
    assert!(
        objects
            .iter()
            .all(|object| object["visible_face_count"].as_u64().unwrap() > 0)
    );
    assert!(
        context["object_boundaries_in_view"]
            .as_array()
            .unwrap()
            .iter()
            .any(|boundary| boundary["objects"] == json!([1, 2]))
    );
    let folds = context["highlighted_shared_creases"].as_array().unwrap();
    assert!(!folds.is_empty() && folds.len() <= 16);
    for fold in folds {
        assert!(fold["angle_degrees"].as_f64().unwrap() >= 20.0);
        assert_eq!(fold["faces"].as_array().unwrap().len(), 2);
    }

    let bytes = base64::decode(context["png_base64"].as_str().unwrap()).unwrap();
    let mut image = png::Decoder::new(Cursor::new(bytes)).read_info().unwrap();
    let mut pixels = vec![0; image.output_buffer_size()];
    let info = image.next_frame(&mut pixels).unwrap();
    assert_eq!((info.width, info.height), (280, 225));
    assert!(pixels.chunks_exact(3).any(|pixel| pixel == [224, 136, 0]));
    assert!(pixels.chunks_exact(3).any(|pixel| pixel == [0, 113, 156]));
    assert_eq!(
        document.execute(json!({"command":"inspect"})).unwrap(),
        before
    );
    assert!(
        document
            .execute(
                json!({"command":"inspect_patch","view_id":view["view_id"],"rect":[0,0,481,295]})
            )
            .is_err()
    );

    document
        .execute(json!({
            "command":"object_create_box","name":"Revision marker","min":[2,0,0],"max":[3,1,1]
        }))
        .unwrap();
    assert!(
        document
            .execute(request)
            .unwrap_err()
            .contains("stale view")
    );
}

#[test]
fn image_patch_leaves_flat_triangulation_unmarked() {
    let mut document = Document::empty();
    document.execute(json!({
        "command":"loft","name":"Flat sides","contours":[[[-1,-1,-1],[1,-1,-1],[1,1,-1],[-1,1,-1]],[[-1,-1,1],[1,-1,1],[1,1,1],[-1,1,1]]],
        "closed":true,"cap_start":true,"cap_end":true,"side_faces":"triangles"
    })).unwrap();
    let view = document
        .execute(json!({
            "command":"capture","yaw":90,"pitch":0,"width":360,"height":360,"zoom":210
        }))
        .unwrap();
    let context = document
        .execute(json!({
            "command":"inspect_patch","view_id":view["view_id"],"rect":[130,130,230,230]
        }))
        .unwrap();
    assert_eq!(context["object_count"], 1);
    assert!(
        context["visible_shallow_shared_edges_not_drawn"]
            .as_u64()
            .unwrap()
            >= 1
    );
    assert!(
        context["highlighted_shared_creases"]
            .as_array()
            .unwrap()
            .is_empty()
    );
}

#[test]
fn patch_plane_measures_out_of_plane_faces_and_preserves_paint_view() {
    let mut doc = Document::empty();
    let part = doc
        .execute(json!({
            "command":"surface_add","name":"Two panels",
            "points":[[-1,-1,0],[0,-1,0],[0,1,0],[-1,1,0],[1,-1,0.18],[1,1,0.18]],
            "polygons":[[0,1,2,3],[1,4,5,2]]
        }))
        .unwrap();
    let obj = part["operation"]["object"].as_u64().unwrap();
    let faces = part["operation"]["created_faces"].as_array().unwrap();
    doc.execute(json!({"command":"vertex_color_set","object":obj,
        "vertices":part["operation"]["created_vertices"],"color":[0.2,0.4,0.6]}))
        .unwrap();
    let view = doc
        .execute(json!({"command":"capture","yaw":0,"pitch":0,"zoom":160,"width":360,"height":360}))
        .unwrap();
    let q = json!({"command":"inspect_patch","view_id":view["view_id"],"rect":[70,70,290,290],
        "plane":{"object":obj,"origin":[0,0,0],"normal":[0,0,2],"tolerance":0.01,"faces":faces}});
    let r = doc.execute(q.clone()).unwrap();
    assert_eq!(r["plane"]["scope"], "explicit_faces");
    assert_eq!(r["plane"]["measured_faces"], faces.len());
    assert!((r["plane"]["max_abs_distance"].as_f64().unwrap() - 0.18).abs() < 1e-9);
    assert!(
        r["plane"]["worst_faces"][0]["signed_distance"]
            .as_f64()
            .unwrap()
            > 0.0
    );
    let mut invalid = q.clone();
    invalid["plane"]["normal"] = json!([0, 0, 0]);
    assert!(doc.execute(invalid).unwrap_err().contains("nonzero"));
    let paint = doc
        .execute(json!({"command":"inspect_patch","view_id":view["view_id"],
        "rect":[70,70,290,290],"patch_base":"vertex_colors"}))
        .unwrap();
    assert_eq!(paint["patch_base"], "vertex_colors");
    assert!(paint["plane"].is_null());
    let bytes = base64::decode(paint["png_base64"].as_str().unwrap()).unwrap();
    let mut image = png::Decoder::new(Cursor::new(bytes)).read_info().unwrap();
    let mut pixels = vec![0; image.output_buffer_size()];
    image.next_frame(&mut pixels).unwrap();
    assert!(pixels.chunks_exact(3).any(|pixel| pixel == [51, 102, 153]));
}

#[test]
fn panel_replace_constructs_two_independent_pockets_and_measures_the_skin() {
    let mut doc = Document::empty();
    let wall = doc
        .execute(json!({"command":"surface_add","name":"Control panel",
        "points":[[-2,-1,0],[0,-1,0],[2,-1,0],[2,1,0],[0,1,0],[-2,1,0]],
        "polygons":[[0,1,4,5],[1,2,3,4]]}))
        .unwrap();
    let op = &wall["operation"];
    let query = doc
        .execute(
            json!({"command":"inspect_patch","object":op["object"],"faces":op["created_faces"]}),
        )
        .unwrap();
    let cmd = json!({"command":"replace_patch","object":op["object"],"faces":op["created_faces"],
        "boundary":query["boundary"],"polygons":[[0,1,4,5],[1,2,3,4]],
        "panel_insets":[{"polygon":0,"margin":0.15,"depth":0.12},{"polygon":1,"margin":0.18,"depth":0.2}]});
    let r = doc.execute(cmd).unwrap();
    let op = &r["operation"];
    assert_eq!(op["panel_skin_faces"].as_array().unwrap().len(), 8);
    let groups = op["panel_recess_faces"].as_array().unwrap();
    assert_eq!(groups.len(), 2);
    let recesses: Vec<_> = groups
        .iter()
        .flat_map(|g| g.as_array().unwrap())
        .cloned()
        .collect();
    let view = doc
        .execute(json!({"command":"capture","yaw":0,"pitch":0,"zoom":130,"width":360,"height":360}))
        .unwrap();
    let result=doc.execute(json!({"command":"inspect_patch","view_id":view["view_id"],"rect":[0,0,360,360],
        "plane":{"object":op["object"],"origin":[0,0,0],"normal":[0,0,1],"tolerance":0.001,
            "faces":op["created_faces"],"exclude_faces":recesses,"sections":[{"axis":0,"coordinate":1.0}]}})).unwrap();
    assert_eq!(result["plane"]["faces_outside_tolerance"], 0);
    assert_eq!(
        result["plane"]["excluded_faces"].as_array().unwrap().len(),
        10
    );
    assert!(result["plane"]["sections"][0]["faces"].as_u64().unwrap() > 0);
}
