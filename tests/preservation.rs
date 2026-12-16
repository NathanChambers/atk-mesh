use atk_mesh::Document;
use serde_json::{Value, json};

fn save(d: &mut Document) -> Value {
    d.execute(json!({"command":"save"})).unwrap()["mesh"].clone()
}

#[test]
fn bent_sheet_preserves_identity_and_pins_across_history() {
    let mut doc = Document::empty();
    let sections: Vec<_> = (0..5)
        .map(|y| (0..5).map(|x| [x, y, 0]).collect::<Vec<_>>())
        .collect();
    let added = doc
        .execute(json!({"command":"quad_strip","name":"sheet","sections":sections}))
        .unwrap();
    let rings = &added["operation"]["rings"];
    let before = save(&mut doc);
    let pins: Vec<_> = rings
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|r| [r[0].clone(), r[4].clone()])
        .collect();
    doc.execute(json!({"command":"shape_region","object":1,"vertices":[rings[2][2]],"pinned":pins,"radius":3,"camera":{"yaw":90,"pitch":0,"width":800,"height":600,"zoom":100},"delta_pixels":[20,0]})).unwrap();
    let after = save(&mut doc);
    assert_eq!(before["faces"], after["faces"]);
    assert_eq!(
        before["vertices"].as_object().unwrap().len(),
        after["vertices"].as_object().unwrap().len()
    );
    for v in pins {
        let k = v.to_string();
        assert_eq!(before["vertices"][&k], after["vertices"][&k]);
    }
    assert!(
        after["vertices"][rings[2][2].to_string()][2]
            .as_f64()
            .unwrap()
            .abs()
            > 0.19
    );
    doc.execute(json!({"command":"undo"})).unwrap();
    assert_eq!(save(&mut doc), before);
    doc.execute(json!({"command":"redo"})).unwrap();
    assert_eq!(save(&mut doc), after);
}

#[test]
fn planar_rows_agree_across_generators() {
    let mut control = None;
    for command in ["loft", "quad_strip"] {
        for closed in [false, true] {
            let mut d = Document::empty();
            let rows = json!([
                [[0, 0, 0], [1, 0, 0], [1, 1, 0], [0, 1, 0]],
                [[0, 0, 1], [1, 0, 1], [1, 1, 1], [0, 1, 1]]
            ]);
            d.execute(json!({"command":command,"name":"rim","contours":rows,"closed":closed}))
                .unwrap();
            let mesh = save(&mut d);
            let mut other = Document::empty();
            other
                .execute(
                    json!({"command":"quad_strip","name":"rim","sections":rows,"closed":closed}),
                )
                .unwrap();
            let sections = save(&mut other);
            for k in ["vertices", "faces"] {
                assert_eq!(mesh[k], sections[k]);
            }
            assert_eq!(
                mesh["faces"].as_object().unwrap().len(),
                if closed { 4 } else { 3 }
            );
            if closed {
                if let Some(prev) = control.take() {
                    assert_eq!(mesh["faces"], prev);
                }
                control = Some(mesh["faces"].clone());
            }
        }
    }
}

#[test]
fn square_port_keeps_the_host_and_no_face_spans_the_hole() {
    let mut d = Document::empty();
    d.execute(json!({"command":"surface_add","name":"panel","points":[[-3,-3,0],[3,-3,0],[3,3,0],[-3,3,0]],"polygons":[[0,1,2,3]]})).unwrap();
    let before = save(&mut d);
    d.execute(json!({"command":"form_guide_set","closed":true,"name":"hole","points":[[-1,-1,0],[-1,1,0],[1,1,0],[1,-1,0]]})).unwrap();
    d.execute(json!({"command":"replace_patch","object":1,"faces":[1],"boundary":[1,2,3,4],"opening_guides":["hole"]})).unwrap();
    let after = save(&mut d);
    for (id, p) in before["vertices"].as_object().unwrap() {
        assert_eq!(p, &after["vertices"][id]);
    }
    for (x, status) in [(0., "miss"), (2., "hit")] {
        let probe = d
            .execute(
                json!({"command":"probe_surface","object":1,"point":[x,0.2,1],"end":[x,0.2,-1]}),
            )
            .unwrap();
        assert_eq!(probe["status"], status);
    }
}
