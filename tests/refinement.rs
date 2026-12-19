use atk_mesh::Document;
use serde_json::json;

fn cube() -> Document {
    let mut d = Document::empty();
    d.execute(json!({"command":"object_create_box","name":"core","min":[0,0,0],"max":[1,1,1]}))
        .unwrap();
    d
}

#[test]
fn proxy_blink_agrees_with_a_rigged_row_and_leaves_rest_unchanged() {
    let mut doc = Document::empty();
    doc.execute(json!({"command":"revolve","name":"globe","segments":24,
        "profile":[[0,-1],[0.707,-0.707],[1,0],[0.707,0.707],[0,1]]})).unwrap();
    let lid = doc.execute(json!({"command":"surface_add","name":"lid",
        "points":[[-0.1,0,1.2],[0.1,0,1.2],[0.1,0.3,1.2],[-0.1,0.3,1.2]],"polygons":[[0,1,2,3]]})).unwrap();
    let row = &lid["operation"]["vertices"].as_array().unwrap()[..2];
    let offsets: Vec<_> = row.iter().map(|v| json!({"vertex":v,"delta":[0,0,-0.4]})).collect();
    let query = json!({"command":"inspect_fit","object":2,"against":[1],"clearance":0.01});
    let before = doc.execute(json!({"command":"save"})).unwrap();
    assert_eq!(doc.execute(query.clone()).unwrap()["pose_status"], "untested");
    let mut proxy = query.clone();
    proxy["poses"] = json!([{"proxy":"blink","offsets":offsets}]);
    let check = doc.execute(proxy.clone()).unwrap();
    assert_eq!(check["rest"]["passes"], true);
    assert_eq!(check["first_failed_pose"], 0);
    assert_eq!(check["poses"][0]["fit"]["short_vertex_ids"], json!(row));
    proxy["poses"][0]["offsets"][0]["vertex"] = json!(999999);
    assert!(doc.execute(proxy).is_err());
    assert!(doc.execute(json!({"command":"inspect_fit","object":2,"against":[999]})).unwrap_err().contains("untested"));
    assert_eq!(doc.execute(json!({"command":"save"})).unwrap(), before);

    let mut weights = json!({});
    for vertex in row {
        weights[vertex.to_string()] = json!([{"bone":"margin","weight":1}]);
    }
    doc.execute(json!({"command":"rig_set","rig":{"bones":[{"name":"margin","position":[0,0,0]}],"weights":weights}})).unwrap();
    doc.execute(json!({"command":"animation_set","name":"blink","clip":{"duration":1,
        "tracks":{"margin":[{"time":0},{"time":1,"translation":[0,0,-0.4]}]}}})).unwrap();
    let rigged = doc.execute(json!({"command":"save"})).unwrap();
    let mut clip = query;
    clip["poses"] = json!([{"clip":"blink","time":0},{"clip":"blink","time":1}]);
    let sampled = doc.execute(clip).unwrap();
    assert_eq!(sampled["first_failed_pose"], 1);
    assert_eq!(sampled["poses"][1]["fit"], check["poses"][0]["fit"]);
    assert_eq!(doc.execute(json!({"command":"save"})).unwrap(), rigged);
}

#[test]
fn pose_fit_is_read_only_and_rigid_separation_undoes() {
    let mut d = cube();
    d.execute(
        json!({"command":"object_create_box","name":"bag","min":[0.8,0.2,0.2],"max":[1.4,0.7,0.7]}),
    )
    .unwrap();
    d.execute(json!({"command":"rig_set","rig":{"bones":[{"name":"base","position":[0,0,0]}]}}))
        .unwrap();
    d.execute(json!({"command":"skin_weights_set","object":2,"bone":"base"}))
        .unwrap();
    d.execute(json!({"command":"animation_set","name":"shift","clip":{"duration":1,"tracks":{"base":[{"time":0},{"time":1,"translation":[1,0,0]}]}}})).unwrap();
    let revision = d.revision();
    let query = json!({"command":"inspect_fit","object":2,"against":[1],"poses":[{"clip":"shift","time":1}]});
    let result = d.execute(query.clone()).unwrap();
    assert!(result["rest"]["intersecting_pairs"].as_u64().unwrap() > 0);
    assert_eq!(result["poses"][0]["fit"]["intersecting_pairs"], 0);
    assert_eq!(d.revision(), revision);
    d.execute(json!({"command":"fit_surface","object":2,"against":[1],"axis":[1,0,0],"clearance":0.01,"max_move":0.5})).unwrap();
    assert_eq!(
        d.execute(query.clone()).unwrap()["rest"]["intersecting_pairs"],
        0
    );
    d.execute(json!({"command":"undo"})).unwrap();
    assert_eq!(d.execute(query).unwrap()["rest"], result["rest"]);
}

#[test]
fn remesh_transfers_attributes_and_rejects_open_scopes() {
    let mut d = Document::empty();
    d.execute(json!({"command":"surface_add","name":"solid","points":[[0,0,0],[1,0,0],[1,1,0],[0,1,0],[0,0,1],[1,0,1],[1,1,1],[0,1,1]],"polygons":[[3,2,1,0],[4,5,6,7],[0,1,5,4],[1,2,6,5],[2,3,7,6],[3,0,4,7]]})).unwrap();
    d.execute(json!({"command":"rig_set","rig":{"bones":[{"name":"root","position":[0,0,0]}]}}))
        .unwrap();
    d.execute(json!({"command":"skin_weights_set","object":1,"bone":"root"}))
        .unwrap();
    d.execute(
        json!({"command":"vertex_color_set","vertices":[1,2,3,4,5,6,7,8],"color":[0.2,0.4,0.8]}),
    )
    .unwrap();
    d.execute(json!({"command":"remesh_surface","object":1,"method":"voxel","spacing":0.19}))
        .unwrap();
    let save = d.execute(json!({"command":"save"})).unwrap();
    let m = &save["mesh"];
    for id in m["vertices"].as_object().unwrap().keys() {
        assert_eq!(m["rig"]["weights"][id][0]["weight"], 1.0);
        assert!((m["vertex_colors"][id][1].as_f64().unwrap() - 0.4).abs() < 1e-6);
    }
    let before = m["faces"].as_object().unwrap().len();
    d.execute(json!({"command":"remesh_surface","object":1,"method":"simplify","tolerance":0.15}))
        .unwrap();
    let after = d.execute(json!({"command":"save"})).unwrap();
    assert!(after["mesh"]["faces"].as_object().unwrap().len() < before);
    let mut open = Document::empty();
    open.execute(json!({"command":"surface_add","name":"patch","points":[[0,0,0],[1,0,0],[0,1,0]],"polygons":[[0,1,2]]})).unwrap();
    let rev = open.revision();
    assert!(
        open.execute(json!({"command":"remesh_surface","object":1,"method":"voxel","spacing":0.2}))
            .is_err()
    );
    assert_eq!(open.revision(), rev);
}

#[test]
fn bake_is_atomic_and_lighting_is_capture_only() {
    let mut d = cube();
    d.execute(json!({"command":"vertex_color_set","vertices":[1,2,3],"color":[1,0,0]}))
        .unwrap();
    d.execute(json!({"command":"texture_define","name":"cloth","width":1,"height":1,"rgba_base64":"TWZ//w==","maps":{"normal":"gID//w==","roughness":"v7+//w==","metallic":"AAAA/w=="}})).unwrap();
    let layer = json!({"name":"cloth","objects":[1],"tile":0.5});
    let before = d.execute(json!({"command":"save"})).unwrap();
    assert!(
        d.execute(json!({"command":"material_bind","layers":[layer,layer]}))
            .is_err()
    );
    assert_eq!(d.execute(json!({"command":"save"})).unwrap(), before);
    d.execute(json!({"command":"material_bind","layers":[layer],"clear_tint":true}))
        .unwrap();
    let save = d.execute(json!({"command":"save"})).unwrap();
    assert!(save["mesh"]["vertex_colors"].is_null());
    assert_eq!(
        save["mesh"]["textures"]["cloth"]["maps"]
            .as_object()
            .unwrap()
            .len(),
        3
    );
    assert_eq!(save["mesh"]["face_textures"].as_object().unwrap().len(), 6);
    let rev = d.revision();
    let mut shot = json!({"command":"capture","mode":"material","clean":true,"width":96,"height":96,"center":[0.5,0.5,0.5],"zoom":250});
    let a = d.execute(shot.clone()).unwrap();
    shot["light_yaw"] = json!(180);
    shot["exposure"] = json!(-1.0);
    let b = d.execute(shot).unwrap();
    assert_ne!(a["png_base64"], b["png_base64"]);
    assert_eq!(d.revision(), rev);
    assert!(
        d.execute(
            json!({"command":"remesh_surface","object":1,"method":"simplify","tolerance":0.1})
        )
        .is_err()
    );
}
