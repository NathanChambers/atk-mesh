use atk_mesh::Document;
use serde_json::json;

fn sheet() -> Document {
    let mut d = Document::empty();
    d.execute(json!({"command":"surface_add","name":"Sheet","points":[[0,0,0],[10,0,0],[10,10,0],[0,10,0]],"polygons":[[0,1,2,3]]})).unwrap();
    d
}

#[test]
fn folded_rim_and_layer_compose_and_undo() {
    for ring in [[1, 2, 3, 4], [4, 3, 2, 1]] {
        let mut d = sheet();
        let result = d.execute(json!({"command":"transaction","commit":true,"commands":[
            {"command":"selection_define","kind":"path","name":"rim","closed":true,"vertices":ring},
            {"command":"extend_boundary","object":1,"boundary":{"selection":"rim"},"profile":[[0,0],[3,0],[4,-1],[3,-2]],"as":"lip"},
            {"command":"extract_surface","object":1,"faces":[{"ref":"lip.bands.0.0"}],"offset":0.2,"thickness":0.3}
        ]})).unwrap();
        let ops = &result["operations"];
        assert_eq!(ops[1]["rings"][0], json!(ring));
        assert_eq!(ops[1]["end"], ops[1]["rings"][3]);
        assert_eq!(ops[1]["created_faces"].as_array().unwrap().len(), 12);
        assert_eq!(ops[2]["object"], 2);
        assert_eq!(ops[2]["created_faces"].as_array().unwrap().len(), 6);
        d.execute(json!({"command":"undo"})).unwrap();
        d.execute(
            json!({"command":"extend_boundary","object":1,"boundary":ring,"profile":[[1,0]]}),
        )
        .unwrap();
    }
}

#[test]
fn curved_patch_follows_the_extended_wall() {
    let mut d = Document::empty();
    let mut points = Vec::new();
    let mut polygons = Vec::new();
    for y in [0., 12.] {
        for i in 0..24 {
            let angle = std::f64::consts::TAU * i as f64 / 24.;
            points.push([39. * angle.sin(), y, 34. * angle.cos()]);
        }
    }
    for i in 0..24 {
        let j = (i + 1) % 24;
        polygons.push([i, j, j + 24, i + 24]);
    }
    d.execute(json!({"command":"surface_add","points":points,"polygons":polygons,"name":"Tube"}))
        .unwrap();
    let rim = d
        .execute(json!({
            "command":"extend_boundary","object":1,"boundary":(1..=24).collect::<Vec<_>>(),
            "profile":[[2,0],[22,0],[25,0],[26,-1],[25,-2],[2,-2]]
        }))
        .unwrap();
    let ids = &rim["operation"]["bands"][1].as_array().unwrap()[1..7];
    let layer = d
        .execute(json!({
            "command":"extract_surface","object":1,"faces":ids,"offset":0.6,"thickness":1
        }))
        .unwrap();
    assert_eq!(
        layer["operation"]["created_faces"]
            .as_array()
            .unwrap()
            .len(),
        26
    );
    assert_eq!(layer["topology"]["boundary_loops"], 2);
    assert_eq!(layer["topology"]["inconsistent_winding_edges"], 0);
    let saved = d.execute(json!({"command":"save"})).unwrap();
    assert_eq!(saved["mesh"]["vertices"]["49"][1], -2.);
}

#[test]
fn invalid_inputs_leave_source_intact() {
    let mut d = sheet();
    let save = json!({"command":"save"});
    let before = d.execute(save.clone()).unwrap();
    for request in [
        json!({"command":"extend_boundary","object":1,"boundary":[1,2,4,3],"profile":[[2,0]]}),
        json!({"command":"extend_boundary","object":1,"boundary":[1,2,3,4],"profile":[[2,0],[2,0]]}),
        json!({"command":"extract_surface","object":1,"faces":[1],"thickness":-1}),
    ] {
        assert!(d.execute(request).is_err());
    }
    assert_eq!(d.execute(save).unwrap(), before);
}
