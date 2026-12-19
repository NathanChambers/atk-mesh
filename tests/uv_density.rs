use atk_mesh::Document;
use serde_json::json;

#[test]
fn cylindrical_caps_and_sides_keep_square_pixels() {
    let mut doc = Document::default();
    let mut request =
        json!({"command":"uv_unwrap","cylinder_axis":2,"resolution":512,"texels_per_unit":32});
    doc.execute(request.clone()).unwrap();
    let report = doc
        .execute(json!({"command":"inspect_uv","resolution":[512,512]}))
        .unwrap();
    let density = &report["density"];
    assert_eq!(density["singular_triangles"], 0);
    assert_eq!(density["stretch_over_2_area_fraction"], 0.0);
    assert!(
        (density["texels_per_unit"].as_f64().unwrap() - 32.).abs() < 1.0,
        "{report}"
    );
    let rev = doc.revision();
    request["cylinder_axis"] = json!(3);
    assert!(doc.execute(request.clone()).is_err());
    request["cylinder_axis"] = json!(0);
    request["texels_per_unit"] = json!(0);
    assert!(doc.execute(request).is_err());
    assert_eq!(rev, doc.revision());
}
