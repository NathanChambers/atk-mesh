use atk_mesh::Document;
use serde_json::{Value, json};

fn sheet() -> Document {
    let mut doc = Document::empty();
    doc.execute(json!({"command":"surface_add","name":"Support","points":[[-20,-20,0],[20,-20,0],[20,20,0],[-20,20,0]],"polygons":[[0,1,2,3]]})).unwrap();
    doc
}

fn region() -> Value {
    json!({"command":"surface_region","object":1,"anchor":{"position":[0,0,10],"direction":[0,0,-1]},"up":[0,1,0],"outline":{"type":"rounded_rectangle","size":[24,16],"radii":[3,4,4,3]},"spacing":2})
}

#[test]
fn project_and_profile() {
    let mut doc = sheet();
    let before = doc.execute(json!({"command":"save"})).unwrap();
    let mut query = region();
    let read = doc.execute(query.clone()).unwrap();
    assert!(read["boundary_positions"].as_array().unwrap().len() > 20);
    assert_eq!(before, doc.execute(json!({"command":"save"})).unwrap());
    query["as"] = json!("area");
    let result=doc.execute(json!({"command":"transaction","commit":true,"commands":[query,
{"command":"profile_perimeter","region":{"ref":"area.region"},"profile":[[0.6,0.25],[0,0.45],[0,0.9],[0.4,1.2],[1,1.2],[1.2,1.1],[1.5,1.2]],"as":"layer"},
{"command":"selection_define","kind":"path","vertices":{"ref":"layer.boundary"},"closed":true,"name":"rim"}]})).unwrap();
    assert_eq!(
        result["operations"][1]["rings"].as_array().unwrap().len(),
        7
    );
    doc.execute(json!({"command":"undo"})).unwrap();
    assert_eq!(
        before["mesh"]["faces"],
        doc.execute(json!({"command":"save"})).unwrap()["mesh"]["faces"]
    );
}

#[test]
fn slice_across_seam() {
    let mut doc = sheet();
    let result=doc.execute(json!({"command":"transaction","commit":true,"commands":[
{"command":"extend_boundary","object":1,"boundary":[1,2,3,4],"profile":[[1,0],[3,0]],"as":"rim"},
{"command":"surface_region","object":1,"bands":{"ref":"rim.bands"},"rows":[0,2],"columns":[3,1],"wrap":true,"as":"patch"},
{"command":"extract_surface","region":{"ref":"patch.region"},"offset":1,"thickness":0.5}
]})).unwrap();
    assert_eq!(
        result["operations"][2]["created_faces"]
            .as_array()
            .unwrap()
            .len(),
        16
    );
}

#[test]
fn convex_outline_and_missed_projection() {
    let mut doc = sheet();
    let mut request = region();
    request["command"] = json!("extract_surface");
    request["outline"] = json!({"type":"polygon","points":[[-5,-4],[5,-4],[4,3],[-2,6]]});
    request["thickness"] = json!(1);
    request["offset"] = json!(0.3);
    let mut outside = request.clone();
    outside["anchor"]["position"] = json!([30, 0, 10]);
    assert!(doc.execute(outside).is_err());
    let result = doc.execute(request).unwrap();
    assert_eq!(result["operation"]["object"], 2);
    assert_eq!(result["topology"]["boundary_loops"], 1);
    assert_eq!(result["topology"]["inconsistent_winding_edges"], 0);
}

#[test]
fn shared_projected_edge_has_no_area_but_overlaid_faces_do() {
    let mut doc = Document::empty();
    let points = [
        [-0.22494625288246795, -18.5750317922953, 35.01485513544158],
        [0.4239004447604469, -18.141486289645822, 34.996202235468424],
        [2.038462010170507, -18.969783547574988, 34.802899869744834],
        [1.2598459729990097, -19.49003815075436, 34.88723986987249],
        [0.857445947409925, -17.49263959200291, 34.95270796799703],
        [2.5587166133498815, -18.19116751040349, 34.75070674877917],
    ];
    doc.execute(json!({"command":"surface_add","name":"Adjacent","points":points,"polygons":[[0,1,2,3],[1,4,5,2]]})).unwrap();
    let check = json!({"command":"inspect_defects"});
    assert_eq!(
        doc.execute(check.clone()).unwrap()["geometry"]["coplanar_overlaps"],
        "not_detected"
    );
    for x in [0, 1] {
        doc.execute(json!({"command":"surface_add","name":format!("Overlay {x}"),"points":[[x,0,0],[x+4,0,0],[x,4,0]],"polygons":[[0,1,2]]})).unwrap();
    }
    assert_eq!(
        doc.execute(check).unwrap()["geometry"]["coplanar_overlaps"],
        "detected"
    );
}

#[test]
fn triangular_caps_preserve_perimeter_bands() {
    let mut doc = sheet();
    let mut request = region();
    request["command"] = json!("profile_perimeter");
    request["profile"] = json!([[0,0.05],[0,0.1],[0.1,0.2]]);
    request["triangulate_caps"] = json!(true);
    let result = doc.execute(request).unwrap();
    let operation = &result["operation"];
    let bands = operation["bands"].as_array().unwrap();
    assert_eq!(bands.len(), 2);
    let sides = bands.iter().map(|b| b.as_array().unwrap().len()).sum::<usize>();
    let faces = operation["created_faces"].as_array().unwrap();
    assert!(faces.len() > sides);
    for (i, id) in faces.iter().enumerate() {
        let face = &result["mesh"]["faces"][id.to_string()];
        assert_eq!(face.as_array().unwrap().len(), if i < sides { 4 } else { 3 });
    }
}

#[test]
fn long_welt_uses_area_samples_instead_of_concentric_rings() {
    let mut doc = sheet();
    let mut request = region();
    request["command"] = json!("profile_perimeter");
    request["profile"] = json!([[0,0.02],[0,0.05],[0.01,0.06]]);
    request["outline"] = json!({"type":"rounded_rectangle","size":[0.18,1.55],"radius":0.046});
    request["spacing"] = json!(0.046);
    request["triangulate_caps"] = json!(true);
    let result = doc.execute(request).unwrap();
    assert_eq!(result["validation"]["boundary_edges"], 4);
    assert_eq!(result["validation"]["non_manifold_edges"], 0);
    assert!(result["operation"]["vertices"].as_array().unwrap().len() < 650);
}
