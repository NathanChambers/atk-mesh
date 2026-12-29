mod common;
use atk_mesh::mesh_tree::storage;
use std::fs;

fn args(s: &str) -> Vec<String> {
    s.split_whitespace().map(String::from).collect()
}

#[test]
fn modeling_on_native_cube() {
    let dir = std::env::temp_dir().join(format!(
        "mesh-modeling-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let old = dir.join("legacy");
    let root = dir.join("main");
    common::write_cube_project(&old);
    storage::revise(&old, &root, &[]).unwrap();
    let before = storage::tag(&root).unwrap();
    let mut failures = vec![];
    for cmd in [
        "subdivision objects/1 --levels 1 --name Fine",
        "duplicate objects/1 --name Spare -- rotate-object objects/2 --pivot [0,0,0] --value [0,90,0] -- color objects/2 --color [0.1,0.2,0.3]",
        "uv-unwrap objects --resolution 256 --padding 2",
        "extrude-polygon objects --name Plate --axis Z --points [[0,0],[1,0],[1,1],[0,1]] --depth 0.1",
        "revolve objects --name Pin --axis X --segments 16 --profile [[0,0],[0.1,0],[0.1,1],[0,1]]",
        "shade-smooth objects/1 --angle 48",
        "extract-surface objects/1 --faces [2] --offset 0.1 --thickness 0.05",
        "extract-surface objects/1 --faces [2] --offset 0.1 --thickness 0.05 -- delete-object objects/2",
        r#"inspect-surface-region objects/1 --anchor {"position":[0,0,2],"direction":[0,0,-1]} --up [0,1,0] --outline {"type":"rounded_rectangle","size":[1,0.5],"radius":0.1} --spacing 0.1"#,
        r#"profile-perimeter objects/1 --anchor {"position":[0,0,2],"direction":[0,0,-1]} --up [0,1,0] --outline {"type":"rounded_rectangle","size":[1,0.5],"radius":0.1} --spacing 0.1 --profile [[0,0.02],[0,0.03],[0.02,0.05]]"#,
        r#"set-guide guides --name loop --closed --points [[-0.4,-0.3,1],[0.5,-0.3,1],[0.5,0.3,1],[-0.4,0.3,1]] -- cut-panel objects/1 --panel {"guide":"loop","normal":[0,0,1],"name":"insert","gap":0.02}"#,
        "section objects/1 end --axis x --at -1 -- section-resize objects/1/sections/end --width 2.1 --blend 1",
        "select-path objects/1 line --vertices [1,2,3] -- straighten objects/1/selections/line --strength 0.01",
        "select-path objects/1 rim --vertices [1,2,3,4] --closed -- slide-loop objects/1/selections/rim --axis z --factor 0.01",
        "create-opening objects/1 --faces [1] -- select-boundary objects/1 rim",
        "create-opening objects/1 --faces [1] -- fill objects/1 --vertices [1,4,3,2]",
        "split-face objects/1 1 1 3 -- dissolve objects/1 --edges [[1,3]]",
        "bevel objects/1 --edges [[5,6],[7,6],[8,7],[5,8]] --width 0.1 --segments 2 --corner-mode rim",
        "replace-region objects/1 --face 2 --boundary [5,6,7,8] --interior [[0,0,1]] --polygons [[0,1,4],[1,2,4],[2,3,4],[3,0,4]]",
        "create-opening objects/1 --faces [1,3,4,5,6] -- thicken objects/1 --thickness 0.1",
        "grab objects/1 --distance 0.01 --axis y --mirror x --preserve-uv",
        "select-path objects/1 line --vertices [1,2,3] -- distribute objects/1/selections/line --strength 0.01 --pin endpoints",
        "select-ring objects/1 ring --edge [1,2]",
        "select-loop objects/1 line --edge [1,2]",
        "select-edges objects/1 e --edges [[1,2]] -- insert-loop objects/1/selections/e --factor 0.3",
        "select-faces objects/1 top --faces [1] -- extrude-region objects/1/selections/top --distance 0.1",
        "inset-region objects/1 --faces [1] --distance 0.1",
        "create-opening objects/1 --faces [1]",
        "select-vertices objects/1 one --vertices [1] -- select-grow objects/1/selections/one near -- select-shrink objects/1/selections/near back",
        "select-connected objects/1 all --seed 1",
        "select-normal objects/1 up --normal [0,1,0] --min 0",
        "select-curvature objects/1 corners",
        "select-near objects/1 near --point [0,0,0] --radius 5",
        "select-mirror objects/1 opposite",
        "select-combine objects/1 all --other objects/1",
        "grab objects/1 --delta [0,0.01,0]",
        "inflate objects/1 --distance 1mm",
        "smooth objects/1 --strength 0.01",
        "flatten objects/1 --strength 0.01",
        "pinch objects/1 --strength 0.01",
        "crease objects/1 --distance 1mm --strength 0.01",
        "bulge objects/1 --distance 1mm --radius 5",
        "round objects/1 --radius 2 --strength 0.01",
        "slide objects/1 --distance 1mm",
        "fair objects/1 --strength 0.01",
        "section-resize objects/1 --width 1.1",
        "section-shape objects/1 --width 1.1",
        "section-move objects/1 --distance 1mm",
        "fit-profile objects/1 --profile [[-2,2,2],[2,1,1]] --strength 0.01",
        "reshape objects/1 --profile [[-2,2,2],[2,1,1]] --strength 0.01",
        "twist objects/1 --angle 1",
        "bend objects/1 --angle 1",
        "wrap objects/1 --radius 20",
        "stretch objects/1 --factor 1.01",
        "taper objects/1 --factor 1.01",
        "align objects/1 --strength 0.01",
        "inspect-section objects/1 --origin [0,0,0] --normal [1,0,0] --width-axis [0,1,0]",
        "inspect-intersections objects/1",
        "inspect-symmetry objects/1",
        "inspect-silhouette objects/1",
        "inspect-density objects/1",
        "inspect-curvature objects/1 --save bends",
        "inspect-continuity objects/1",
        "inspect-flow objects/1",
        "inspect-clearance objects/1 --target 1",
        "inspect-deviation objects/1 --target 1",
        "loft objects --name Test --contours [[[0,0,0],[1,0,0],[0,1,0]],[[0,0,1],[1,0,1],[0,1,1]]]",
        "sweep objects --name Test --profile [[-0.1,-0.1],[0.1,-0.1],[0.1,0.1],[-0.1,0.1]] --path [[0,0,0],[0,1,0],[0.5,3,0]]",
    ] {
        if let Err(e) = storage::update(&root, &args(&format!("{cmd} --preview"))) {
            failures.push(format!("{cmd} => {e}"))
        }
    }
    assert_eq!(before, storage::tag(&root).unwrap());
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    let before = storage::tag(&root).unwrap();
    let report = storage::update(&root, &args("inspect-density objects/1 --limit 2")).unwrap();
    assert_eq!(report["operations"][0]["count"], 8);
    assert_eq!(report["operations"][0]["min"], 2.0);
    assert_eq!(storage::tag(&root).unwrap(), before);
    assert!(
        storage::update(
            &root,
            &args("grab objects/1 --distance 0.01 -- select-edges objects/1 bad --edges [[1,7]]")
        )
        .is_err()
    );
    assert_eq!(storage::tag(&root).unwrap(), before);
    let local = dir.join("local");
    storage::revise(&root,&local,&args("section objects/1 side --axis x --at 1 -- select-falloff objects/1/sections/side soft --falloff 1.5")).unwrap();
    let reference = dir.join("reference");
    let edit = args("inflate objects/1/selections/soft --distance 1mm");
    storage::revise(&local, &reference, &edit).unwrap();
    let written = storage::update(&local, &edit).unwrap();
    assert!(written["tree_files"]["patches_processed"].is_number());
    assert_eq!(
        storage::compare(&local, &[reference.display().to_string()]).unwrap()[0]["moved"],
        0
    );
    let child = dir.join("trial");
    storage::branch(&root, &child).unwrap();
    storage::update(&child,&args("select-vertices objects/1 one --vertices [1] -- select-falloff objects/1/selections/one soft --falloff 4 -- select-faces objects/1 bottom --faces [1] -- select-ring objects/1 ring --edge [1,2]")).unwrap();
    storage::update(
        &child,
        &args("grab objects/1/selections/soft --delta [0,0.001,0]"),
    )
    .unwrap();
    let diff = storage::compare(&root, &[child.display().to_string()]).unwrap();
    assert_eq!(diff[0]["moved"], 8);
    storage::promote(&child, &root).unwrap();
    assert!(storage::promote(&child, &root).is_err());
    assert_eq!(
        storage::compare(&root, &[child.display().to_string()]).unwrap()[0]["moved"],
        0
    );
    fs::remove_dir_all(dir).unwrap();
}
#[test]
fn repair_and_project() {
    use atk_mesh::{Document, session::Session};
    use serde_json::json;
    let dir = std::env::temp_dir().join(format!(
        "mesh-repair-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let mut d = Document::default();
    d.execute(json!({"command":"split_vertices","faces":[4]}))
        .unwrap();
    let seam = dir.join("seam");
    Session::create_tree(&seam, &d).unwrap();
    storage::update(&seam, &args("weld objects/1 --expected-removed-vertices 4")).unwrap();
    let mut d = Document::default();
    d.execute(json!({"command":"object_add_box","object":1,"mode":"append","min":[-1,-1,3],"max":[1,1,5]})).unwrap();
    let mesh = d.execute(json!({"command":"save"})).unwrap()["mesh"].clone();
    let loops = json!([mesh["faces"]["2"], mesh["faces"]["7"]]);
    let shells = dir.join("shells");
    Session::create_tree(&shells, &d).unwrap();
    for op in ["bridge", "bridge-loops"] {
        storage::update(
            &shells,
            &args(&format!(
                "create-opening objects/1 --faces [2,7] -- {op} objects/1 --loops {loops} --preview"
            )),
        )
        .unwrap();
    }
    let mut d = Document::empty();
    d.execute(json!({"command":"surface_add","name":"test","points":[[0,0,0],[1,0,0],[2,0,0],[0,1,0],[1,1,0],[2,1,0],[0,2,0],[1,2,0],[2,2,0]],"polygons":[[0,1,4,3],[1,2,5,4],[3,4,7,6],[4,5,8,7]]})).unwrap();
    d.execute(json!({"command":"form_guide_set","name":"ridge","closed":false,"points":[[0,1,0],[1,1,0.2],[2,1,0]]})).unwrap();
    d.execute(json!({"command":"surface_add","name":"target","points":[[-1,-1,1],[3,-1,1],[3,3,1],[-1,3,1]],"polygons":[[0,1,2,3]]})).unwrap();
    let grid = dir.join("grid");
    Session::create_tree(&grid, &d).unwrap();
    for cmd in [
        "project objects/1 --axis z --target 2",
        "shrinkwrap objects/1 --target 2",
        "reroute-flow objects/1 --faces [1,2,3,4] --guide ridge",
        "grab objects/1 --distance 0.1 --preserve-boundary -- relax objects/1 --strength 0.2",
    ] {
        storage::update(&grid, &args(&format!("{cmd} --preview")))
            .unwrap_or_else(|e| panic!("{cmd}: {e}"));
    }
    fs::remove_dir_all(dir).unwrap();
}
