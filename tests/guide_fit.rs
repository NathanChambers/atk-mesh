use atk_mesh::Document;
use serde_json::json;

fn scene() -> Document {
    let mut d = Document::empty();
    d.execute(json!({"command":"surface_add","name":"part","points":[[0,0,1],[1,0,1],[1,1,1],[0,1,1]],"polygons":[[0,1,2,3]]})).unwrap();
    for (name, y) in [("a", 0), ("b", 1)] {
        d.execute(json!({"command":"form_guide_set","name":name,"points":[[0,y,0],[1,y,0]],"closed":false})).unwrap();
    }
    d
}
#[test]
fn bounded_fit_and_read_only_measurement() {
    let mut d = scene();
    let q = json!({"command":"query_surface_deviation","object":1,"guides":["a","b"],"limit":1});
    let saved = d.execute(json!({"command":"save"})).unwrap();
    let report = d.execute(q.clone()).unwrap();
    assert_eq!(report["worst"][0]["delta"], json!([0., 0., -1.]));
    assert_eq!(d.execute(json!({"command":"save"})).unwrap(), saved);
    let r=d.execute(json!({"command":"fit_form_guides","object":1,"guides":["a","b"],"vertices":[1,2],"strength":0.5,"max_move":0.25})).unwrap();
    assert_eq!(r["operation"]["after"]["mean"], 0.75);
    assert_eq!(d.execute(q.clone()).unwrap()["mean"], 0.875);
    d.execute(json!({"command":"undo"})).unwrap();
    assert_eq!(d.execute(q).unwrap()["mean"], 1.);
}
#[test]
fn reject_bad_selections() {
    let mut d = scene();
    for guides in [json!(["a"]), json!(["b", "b"]), json!(["a", "missing"])] {
        assert!(
            d.execute(json!({"command":"query_surface_deviation","object":1,"guides":guides}))
                .is_err()
        );
    }
    assert!(d.execute(json!({"command":"fit_form_guides","object":1,"guides":["a","b"],"vertices":[999],"max_move":1})).is_err());
}
#[test]
fn seam_stays_on_mirror_plane() {
    let mut d = scene();
    for (name, y) in [("left", 0), ("right", 1)] {
        d.execute(json!({"command":"form_guide_set","name":name,"points":[[1,y,0],[2,y,0]],"closed":false})).unwrap();
    }
    let r=d.execute(json!({"command":"fit_form_guides","object":1,"guides":["left","right"],"vertices":[1],"max_move":2,"seam_x":true})).unwrap();
    assert_eq!(
        r["operation"]["after"]["worst"][0]["delta"],
        json!([1., 0., 0.])
    );
}
