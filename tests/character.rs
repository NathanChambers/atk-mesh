use atk_mesh::{Document, base64};
use serde_json::json;
fn bound() -> Document {
    let mut d = Document::default();
    d.execute(json!({"command":"rig_set","rig":{"bones":[
 {"name":"Hip","position":[0,0,0]},{"name":"Arm.L","parent":"Hip","position":[1,1,0]},
 {"name":"Arm.R","parent":"Hip","position":[-1,1,0]}]}}))
        .unwrap();
    d.execute(json!({"command":"skin_weights_set","auto":{"objects":[1],"bones":["Hip","Arm.L","Arm.R"],"radius":1.5}})).unwrap();
    d
}
#[test]
fn pose_reuse_timing_and_strain() {
    let mut d = bound();
    d.execute(json!({"command":"animation_set","name":"Beat","clip":{"duration":1,"motion":{"fps":20,
 "library":{"start":{"rotations":{"Arm.L":[3,20,0]}}},
 "cadence":{"Arm.R":2},"poses":[{"phase":0,"label":"reach","from":"start","mirror":true,"hold":0.2},{"phase":0.5,"label":"pass","base":"reach","from":"start","mix":0.5,"rotations":{"Arm.R":[0,0,0]}}]}}})).unwrap();
    d.execute(json!({"command":"animation_update","name":"Beat","retime":{"pass":0.6}}))
        .unwrap();
    let q = d
        .execute(json!({"command":"query_animation","clip":"Beat","bone":"Arm.R"}))
        .unwrap();
    assert_eq!(q["total"], 11);
    assert_eq!(q["items"][1]["rotation"][1], -20.0);
    assert_eq!(q["items"][6]["rotation"][1], 0.0);
    let q = d
        .execute(json!({"command":"query_animation","clip":"Beat","kind":"strain"}))
        .unwrap();
    assert_eq!(q["edges"], 12);
}
#[test]
fn static_fbx_inspection_has_no_takes() {
    let mut d = bound();
    d.execute(json!({"command":"animation_set","name":"Wave","clip":{"duration":1,"tracks":{"Arm.L":[{"time":0},{"time":1,"rotation":[15,0,0]}]}}})).unwrap();
    let file = std::env::temp_dir().join(format!("atk-animated-{}.fbx", std::process::id()));
    let export = d
        .execute(json!({"command":"export","format":"fbx"}))
        .unwrap();
    std::fs::write(
        &file,
        base64::decode(export["fbx_base64"].as_str().unwrap()).unwrap(),
    )
    .unwrap();
    let mut copy = Document::empty();
    let before = copy.revision();
    let info = copy
        .execute(json!({"command":"import_fbx","mode":"inspect","path":file}))
        .unwrap();
    assert_eq!(copy.revision(), before);
    std::fs::remove_file(file).unwrap();
    assert!(info["takes"].as_array().unwrap().is_empty());
}
#[test]
fn import_skin_and_companion_animation() {
    let ascii = r#"; FBX 7.4.0 project file
FBXHeaderExtension: {
 FBXHeaderVersion: 1003
 FBXVersion: 7400
}
GlobalSettings: {
 Properties70: {
  P: "TimeMode", "enum", "", "",6
  P: "UnitScaleFactor", "double", "Number", "",1
 }
}
Objects: {
 Geometry: 1, "Geometry::Body", "Mesh" {
  Vertices: *9 { a: 0,0,0,1,0,0,0,1,0 }
  PolygonVertexIndex: *3 { a: 0,1,-3 }
 }
 Model: 2, "Model::Body", "Mesh" { }
 Model: 3, "Model::Joint", "LimbNode" {
  Properties70: {
   P: "Lcl Translation", "Lcl Translation", "", "A",0,0,0
  }
 }
 NodeAttribute: 4, "NodeAttribute::Joint", "LimbNode" { }
 Deformer: 5, "Deformer::Skin", "Skin" { }
 Deformer: 6, "SubDeformer::Joint", "Cluster" {
  Indexes: *3 { a: 0,1,2 }
  Weights: *3 { a: 1,1,1 }
  Transform: *16 { a: 1,0,0,0,0,1,0,0,0,0,1,0,0,0,0,1 }
  TransformLink: *16 { a: 1,0,0,0,0,1,0,0,0,0,1,0,0,0,0,1 }
 }
 AnimationStack: 7, "AnimStack::Take", "" {
  Properties70: {
   P: "LocalStart", "KTime", "Time", "",0
   P: "LocalStop", "KTime", "Time", "",46186158000
  }
 }
 AnimationLayer: 8, "AnimLayer::Base", "" { }
 AnimationCurveNode: 9, "AnimCurveNode::T", "" {
  Properties70: {
   P: "d|X", "Number", "", "A",0
  }
 }
 AnimationCurve: 10, "AnimCurve::Translate", "" {
  KeyTime: *2 { a: 0,46186158000 }
  KeyValueFloat: *2 { a: 0,10 }
  KeyAttrFlags: *1 { a: 4 }
  KeyAttrDataFloat: *4 { a: 0,0,0,0 }
  KeyAttrRefCount: *1 { a: 2 }
 }
}
Connections: {
 C: "OO",1,2
 C: "OO",2,0
 C: "OO",3,0
 C: "OO",4,3
 C: "OO",5,1
 C: "OO",6,5
 C: "OO",3,6
 C: "OO",8,7
 C: "OO",9,8
 C: "OP",9,3,"Lcl Translation"
 C: "OP",10,9,"d|X"
}
"#;
    let file = std::env::temp_dir().join(format!("atk-skin-{}.fbx", std::process::id()));
    std::fs::write(&file, ascii).unwrap();
    let mut d = Document::empty();
    let res=d.execute(json!({"command":"import_fbx","path":file,"mode":"character","clips":[{"name":"First"}]})).unwrap();
    assert_eq!(res["operation"]["character"]["weighted"], 3);
    let add = json!({"command":"import_fbx","path":file,"mode":"animation","clips":[{"name":"Second","take":"Take"}]});
    d.execute(add.clone()).unwrap();
    assert!(d.execute(add).is_err());
    std::fs::remove_file(file).unwrap();
    let q = d
        .execute(json!({"command":"query_animation","kind":"fbx","clip":"Second","bone":"Joint"}))
        .unwrap();
    assert_eq!(q["curves"]["0:Lcl Translation:0"][1][1], 10.0);
    let pose = d
        .execute(json!({"command":"animation_sample","clip":"First","bones":["Joint"],"time":0.5}))
        .unwrap();
    assert!((pose["items"][0]["position"][0].as_f64().unwrap() - 5.).abs() < 1e-4);
}

#[test]
fn twist_helper_receives_only_projected_rotation() {
    let mut d = bound();
    d.execute(
        json!({"command":"animation_set","name":"Turn","clip":{"duration":1,"motion":{
        "poses":[{"rotations":{"Arm.L":[60,0,0]}}],
        "twists":{"Arm.R":{"driver":"Arm.L","axis":[1,0,0],"fraction":0.5}}
        }}}),
    )
    .unwrap();
    let q = d
        .execute(json!({"command":"query_animation","clip":"Turn","bone":"Arm.R"}))
        .unwrap();
    assert!((q["items"][0]["rotation"][0].as_f64().unwrap() - 30.).abs() < 1e-6);
}
#[test]
fn toe_contact_and_fk_anchor() {
    let mut d = Document::default();
    d.execute(json!({"command":"rig_set","rig":{"bones":[
 {"name":"Pelvis","position":[0,10,0]},
 {"name":"Thigh.L","parent":"Pelvis","position":[1,9,0]},
 {"name":"Shin.L","parent":"Thigh.L","position":[1,5,0.3]},
 {"name":"Foot.L","parent":"Shin.L","position":[1,1,0]},
 {"name":"Toe.L","parent":"Foot.L","position":[1,0,1]},
 {"name":"Thigh.R","parent":"Pelvis","position":[-1,9,0]},
 {"name":"Shin.R","parent":"Thigh.R","position":[-1,5,0.3]},
 {"name":"Foot.R","parent":"Shin.R","position":[-1,1,0]},
 {"name":"Toe.R","parent":"Foot.R","position":[-1,0,1]}]}}))
        .unwrap();
    d.execute(json!({"command":"animation_set","name":"Stride","clip":{"duration":1,"looping":true,"motion":{"gait":{"stride":6,"stance":0.5,"sink":1.1,"toes":["Toe.L","Toe.R"],"roll":25}}}})).unwrap();
    let q = d
        .execute(json!({"command":"query_animation","clip":"Stride","bone":"Toe.L","offset":30}))
        .unwrap();
    assert_eq!(q["items"][0]["rotation"][0], -25.0);
    d.execute(json!({"command":"animation_set","name":"Plant","clip":{"duration":1,"motion":{"ik":[{"chain":["Thigh.L","Shin.L","Foot.L"],"pole":[1,5,10],"targets":[
 {"phase":0,"position":[1,1,1],"anchor":[0,-1,1],"rotation":[0,0,0]},
 {"phase":1,"position":[1,2,0],"mix":0}]}]}}})).unwrap();
    for (time, y) in [(0, 2.), (1, 1.)] {
        let pose = d
            .execute(
                json!({"command":"animation_sample","clip":"Plant","bones":["Foot.L"],"time":time}),
            )
            .unwrap();
        assert!((pose["items"][0]["position"][1].as_f64().unwrap() - y).abs() < 1e-5);
    }
}
