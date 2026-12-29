mod common;

use atk_mesh::mesh_tree;
use serde_json::{Value, json};
use std::fs;
use std::path::Path;

fn read(path: &Path) -> Value {
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

#[test]
fn apply_legacy_json_edits_and_refresh_as_patches_without_overwriting_source() {
    let root = std::env::temp_dir().join(format!("atk-tree-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let source = root.join("source");
    let tree = root.join("tree");
    let output = root.join("output");
    common::write_cube_project(&source);
    let project = source.join("project.json");
    let original = fs::read(&project).unwrap();
    mesh_tree::export_json(&source, &tree).unwrap();
    assert!(mesh_tree::run(&source, &tree, None).is_err());

    let index = read(&tree.join("objects/index.json"));
    let id = index[0]["id"].as_u64().unwrap();
    let object = tree.join(format!("objects/{id}"));
    let vertices = object.join("vertices/000000.json");
    let mut rows = read(&vertices);
    let key = rows[0][0].to_string();
    let x = rows[0][1][0].as_f64().unwrap() + 0.125;
    rows[0][1][0] = json!(x);
    fs::write(&vertices, rows.to_string()).unwrap();
    fs::write(object.join("name.json"), r#""Panel""#).unwrap();

    let faces = object.join("faces/000000.json");
    let topology = fs::read(&faces).unwrap();
    fs::write(&faces, "[]").unwrap();
    assert!(mesh_tree::run(&source, &tree, Some(&output)).is_err());
    assert!(!output.exists());
    fs::write(&faces, topology).unwrap();

    let result = mesh_tree::run(&source, &tree, Some(&output)).unwrap();
    assert_eq!(result["operations"], 2);
    assert_eq!(fs::read(&project).unwrap(), original);
    let saved = read(&output.join("project.json"));
    assert_eq!(saved["mesh"]["objects"][id.to_string()]["name"], "Panel");
    assert_eq!(saved["mesh"]["vertices"][&key][0], x);
    assert_eq!(saved["mesh"]["faces"], read(&project)["mesh"]["faces"]);
    assert!(mesh_tree::run(&source, &tree, Some(&output)).is_err());
    let next = root.join("next");
    assert!(mesh_tree::run(&output, &tree, Some(&next)).is_err());
    assert!(!next.exists());
    mesh_tree::run(&output, &next, None).unwrap();
    let manifest = fs::read_to_string(next.join("manifest.toml")).unwrap();
    let snapshot: toml::Table = toml::from_str(&manifest).unwrap();
    assert_eq!(snapshot["schema"].as_integer(), Some(3));
    let index = fs::read_to_string(next.join("objects/index.tsv")).unwrap();
    let row = format!("{id}\tPanel\t");
    assert!(index.lines().any(|line| line.starts_with(&row)));

    let reopened = root.join("reopened");
    mesh_tree::run(&output, &next, Some(&reopened)).unwrap();
    assert_eq!(read(&reopened.join("project.json"))["mesh"], saved["mesh"]);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn cli_pages_a_version_one_grid_and_preserves_the_selection() {
    let root = std::env::temp_dir().join(format!("atk-tree-grid-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let source = root.join("legacy");
    fs::create_dir(&source).unwrap();
    let mut project = json!({"version":1,"mesh":{"vertices":{},"faces":{},"selection":[1]}});
    for y in 0..19 {
        for x in 0..19 {
            let id = 1 + x + 19 * y;
            project["mesh"]["vertices"][id.to_string()] = json!([x, y, 0]);
            if x < 18 && y < 18 {
                project["mesh"]["faces"][id.to_string()] = json!([id, id + 1, id + 20, id + 19]);
            }
        }
    }
    fs::write(source.join("project.json"), project.to_string()).unwrap();
    let invoke = |args: &[&str]| {
        let reply = std::process::Command::new(env!("CARGO_BIN_EXE_atk-mesh-cli"))
            .current_dir(&root)
            .args(args)
            .output()
            .unwrap();
        assert!(
            reply.status.success(),
            "{}",
            String::from_utf8_lossy(&reply.stderr)
        );
    };
    invoke(&["tree", "export-pages", "legacy", "tree"]);
    let object = root.join("tree/objects/1");
    let faces = fs::read_to_string(object.join("faces/000001.tsv")).unwrap();
    assert_eq!(faces.lines().count(), 69);
    assert!(faces.starts_with("id\tvertices\n"));
    let page = object.join("vertices/000001.tsv");
    let rows = fs::read_to_string(&page).unwrap();
    assert_eq!(rows.lines().count(), 106);
    assert!(rows.ends_with("361\t18\t18\t0\n"));
    let output = root.join("edited");
    for bad in [
        "361\tNaN\t18\t0",
        "362\t18\t18\t0",
        "361\t18\t18",
        "361\t18\t18\t0\t0",
    ] {
        fs::write(&page, rows.replace("361\t18\t18\t0", bad)).unwrap();
        assert!(mesh_tree::run(&source, &root.join("tree"), Some(&output)).is_err());
        assert!(!output.exists());
    }
    fs::write(
        &page,
        rows.replace("361\t18\t18\t0", "361\t18.25\t18\t0")
            .replace('\n', "\r\n"),
    )
    .unwrap();
    let properties = object.join("object.toml");
    let text = fs::read_to_string(&properties).unwrap();
    fs::write(&properties, text.replace("361", "362")).unwrap();
    assert!(mesh_tree::run(&source, &root.join("tree"), Some(&output)).is_err());
    fs::write(&properties, text.replace("\"Mesh\"", "\"Panel\"")).unwrap();
    invoke(&["tree", "apply", "legacy", "tree", "edited"]);
    let edited = read(&root.join("edited/project.json"));
    assert_eq!(edited["mesh"]["vertices"]["361"][0], 18.25);
    assert_eq!(edited["mesh"]["objects"]["1"]["name"], "Panel");
    invoke(&["tree", "export-json", "legacy", "old"]);
    let old = root.join("old/objects/1");
    let old_page = old.join("vertices/000001.json");
    let mut values = read(&old_page);
    values[104][1][0] = json!(18.25);
    fs::write(old_page, values.to_string()).unwrap();
    fs::write(old.join("name.json"), "\"Panel\"").unwrap();
    invoke(&["tree", "apply", "legacy", "old", "old_result"]);
    assert_eq!(edited, read(&root.join("old_result/project.json")));
    invoke(&["tree", "export", "legacy", "connected"]);
    let patches = root.join("connected/objects/1/patches");
    let mut seen = std::collections::BTreeSet::new();
    for entry in fs::read_dir(&patches).unwrap() {
        let dir = entry.unwrap().path();
        let page = dir.join("vertices.tsv");
        let text = fs::read_to_string(&page).unwrap();
        for row in text.lines().skip(1) {
            let key: u64 = row.split('\t').next().unwrap().parse().unwrap();
            assert!(seen.insert(key));
        }
        fs::write(page, text.replace("361\t18\t18\t0", "361\t18.25\t18\t0")).unwrap();
        let boundary = fs::read_to_string(dir.join("boundary.tsv")).unwrap();
        for line in boundary.lines().skip(1) {
            let row: Vec<_> = line.split('\t').collect();
            let other = patches.join(row[3]).join("boundary.tsv");
            let reverse = format!(
                "{}\t{}\t{}\t{}\t{}",
                row[0],
                row[1],
                row[4],
                dir.file_name().unwrap().to_str().unwrap(),
                row[2]
            );
            assert!(
                fs::read_to_string(other)
                    .unwrap()
                    .lines()
                    .any(|line| line == reverse)
            );
        }
    }
    assert_eq!(seen.len(), 361);
    let shared = patches.join("000001/shared.tsv");
    let snapshot = fs::read_to_string(&shared).unwrap();
    assert!(snapshot.lines().count() > 1);
    fs::write(&shared, "").unwrap();
    assert!(
        mesh_tree::run(
            &source,
            &root.join("connected"),
            Some(&root.join("invalid"))
        )
        .is_err()
    );
    fs::write(&shared, snapshot).unwrap();
    fs::copy(properties, root.join("connected/objects/1/object.toml")).unwrap();
    invoke(&["tree", "apply", "legacy", "connected", "patch_result"]);
    assert_eq!(edited, read(&root.join("patch_result/project.json")));
    assert_eq!(edited["mesh"]["selection"], json!([1]));
    assert_eq!(edited["mesh"]["faces"], project["mesh"]["faces"]);
    let native = root.join("native");
    let args = |text: &str| {
        text.split_whitespace()
            .map(String::from)
            .collect::<Vec<_>>()
    };
    let select =
        args("select-box objects/1 corner 0 0 0 1 1 0 -- select-box objects/1 grid 0 0 0 18 18 0");
    mesh_tree::storage::revise(&source, &native, &select).unwrap();
    let movement = args("move objects/1/selections/corner 0 0 0.01");
    let reply = mesh_tree::storage::update(&native, &movement).unwrap();
    assert_eq!(reply["tree_files"]["patches_processed"], 1);
    let original = fs::read(native.join("mesh.toml")).unwrap();
    let invalid =
        args("move objects/1/selections/grid 0 0 1 -- resize objects/1/selections/grid xy -1 1");
    assert!(mesh_tree::storage::update(&native, &invalid).is_err());
    assert_eq!(fs::read(native.join("mesh.toml")).unwrap(), original);

    let managed = root.join("managed");
    mesh_tree::storage::create_sparse(&native, &managed).unwrap();
    let reference = root.join("reference");
    let movement = args("move objects/1/selections/grid 0 0 0.01");
    mesh_tree::storage::revise(&native, &reference, &movement).unwrap();
    let reply = mesh_tree::storage::update(&native, &movement).unwrap();
    assert_eq!(reply["tree_files"]["patches_processed"], 2);
    let managed_reply = mesh_tree::storage::update(&managed, &movement).unwrap();
    assert_eq!(managed_reply["tree_files"]["patches_processed"], 2);
    assert_eq!(managed_reply["tree_files"]["written"], 1);
    let saved_mesh = |path: &Path| {
        let source = mesh_tree::storage::source(path).unwrap();
        let project: Value = serde_json::from_str(&source).unwrap();
        project["mesh"].clone()
    };
    let baseline = saved_mesh(&reference);
    assert_eq!(saved_mesh(&managed), baseline);

    let mut editor = atk_mesh::session::Session::open_editor(managed.clone(), false, false).unwrap();
    assert!(mesh_tree::storage::update(&managed, &movement).is_err());
    let moved = editor.execute(json!({
        "command":"move_vertices", "object":1,
        "offsets":[{"vertex":1,"delta":[0,0,0.01]}]
    }));
    assert_eq!(moved["ok"], true, "{moved}");
    let changed = saved_mesh(&managed);
    assert_eq!(changed["vertices"]["1"][2], json!(0.03));
    assert_eq!(changed["vertices"]["361"], baseline["vertices"]["361"]);
    let undo = editor.execute(json!({"command":"undo"}));
    assert_eq!(undo["ok"], true, "{undo}");
    assert_eq!(saved_mesh(&managed), baseline);
    drop(editor);

    let active = |path: &Path| {
        let manifest: toml::Table =
            toml::from_str(&fs::read_to_string(path.join("mesh.toml")).unwrap()).unwrap();
        path.join(format!("tree-{}", manifest["generation"].as_str().unwrap()))
            .join("objects/1")
    };
    for file in [
        "patches.tsv",
        "patches/000001/shared.tsv",
        "selections/corner/vertices.tsv",
        "selections/grid/bounds.toml",
    ] {
        assert_eq!(
            fs::read(active(&native).join(file)).unwrap(),
            fs::read(active(&reference).join(file)).unwrap()
        );
    }
    let mut session = atk_mesh::session::Session::open_workspace(native.clone()).unwrap();
    let reply = session.execute(
        json!({"command":"move_vertices","object":1,"offsets":[{"vertex":1,"delta":[0,0,0.01]}]}),
    );
    assert_eq!(reply["ok"], true, "{reply}");
    drop(session);
    let saved = mesh_tree::storage::source(&native).unwrap();
    let project: Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(project["mesh"]["vertices"]["1"][2], json!(0.03));

    fs::remove_dir_all(root).unwrap();
}

#[test]
fn wall_selection_survives_reopen_and_invalid_batches_leave_no_destination() {
    let root = std::env::temp_dir().join(format!("atk-wall-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let source = root.join("source");
    let tree = root.join("tree");
    let selected = root.join("selected");
    let result = root.join("edited");
    let mut doc = atk_mesh::Document::empty();
    doc.execute(json!({"command":"object_create_box","min":[0,0,0],"max":[4,2,1],"name":"test"}))
        .unwrap();
    atk_mesh::session::Session::create_from_document(&source, &doc).unwrap();
    mesh_tree::run(&source, &tree, None).unwrap();
    let mesh = read(&source.join("project.json"));
    let faces = mesh["mesh"]["faces"].as_object().unwrap();
    let seed = faces
        .iter()
        .find(|(_, v)| {
            let points = v.as_array().unwrap();
            let height = |id: &Value| {
                mesh["mesh"]["vertices"][id.to_string()][2]
                    .as_f64()
                    .unwrap()
            };
            points.iter().any(|k| height(k) != height(&points[0]))
        })
        .unwrap()
        .0;
    let args = |s: &str| s.split_whitespace().map(str::to_owned).collect::<Vec<_>>();
    let select = format!("select-wall objects/1 slot z {seed}");
    let failed = args(&format!(
        "{select} -- move objects/1/selections/missing 1 0 0"
    ));
    assert!(mesh_tree::edit(&source, &tree, &selected, &failed).is_err());
    assert!(!selected.exists());
    mesh_tree::edit(&source, &tree, &selected, &args(&select)).unwrap();
    let path = "objects/1/selections/slot";
    let next = selected.join("tree");
    let rows = next.join(path).join("vertices.tsv");
    let original = fs::read_to_string(&rows).unwrap();
    assert_eq!(original.lines().count(), 9);
    let edit = args(&format!(
        "resize {path} xy 6 3 -- select-box objects/1 top -2 -2 0.9 6 4 1.1 -- move objects/1/selections/top 0 0 1"
    ));
    fs::write(&rows, "").unwrap();
    assert!(mesh_tree::edit(&selected, &next, &result, &edit).is_err());
    assert!(!result.exists());
    fs::write(rows, original).unwrap();
    let receipt = mesh_tree::edit(&selected, &next, &result, &edit).unwrap();
    assert_eq!(receipt["operations"][0]["moved"], 8);
    assert_eq!(receipt["operations"][2]["moved"], 4);
    let bounds = fs::read_to_string(result.join("tree").join(path).join("bounds.toml")).unwrap();
    let info: Value = toml::from_str(&bounds).unwrap();
    assert_eq!(info["size"], json!([6.0, 3.0, 2.0]));

    let native = root.join("native");
    let revised = root.join("revised");
    assert!(mesh_tree::storage::revise(&source, &native, &failed).is_err());
    assert!(!native.exists());
    mesh_tree::storage::revise(&source, &native, &args(&select)).unwrap();
    mesh_tree::storage::revise(&native, &revised, &edit).unwrap();

    let reopened = mesh_tree::storage::open(&revised).unwrap();
    let portable = root.join("portable");
    atk_mesh::session::Session::create_from_document(&portable, &reopened).unwrap();
    let actual = read(&portable.join("project.json"));
    let expected = read(&result.join("project.json"));
    assert_eq!(actual["mesh"], expected["mesh"]);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn native_fabric_revision_preserves_the_cage() {
    use mesh_tree::storage;

    let root = std::env::temp_dir().join(format!("atk-fabric-{}", std::process::id()));
    let source = root.join("source");
    let output = root.join("output");
    common::write_cube_project(&source);
    let original = fs::read(source.join("project.json")).unwrap();
    let args = |s: &str| s.split_whitespace().map(str::to_owned).collect::<Vec<_>>();
    let start = "refine objects/1 1 -- select-box objects/2 layer -10 -10 -10 10 10 10";
    let path = "objects/2/selections/layer";
    for bad in [
        "fold @ z -2 0 2 0 0 1",
        "conform @ objects/2 z 0 0",
        "tension @ z 1 65",
    ] {
        let steps = args(&format!("{start} -- {}", bad.replace('@', path)));
        assert!(storage::revise(&source, &output, &steps).is_err());
        assert!(!output.exists());
    }
    let steps = args(&format!(
        "{start} -- fold {path} z -2 0 2 0 0.6 0.05 -- tension {path} z 0.25 2 -- conform {path} objects/1 z 0 1"
    ));
    let result = storage::revise(&source, &output, &steps).unwrap();
    assert_eq!(result["operations"][0]["quads"], 24);
    assert_eq!(fs::read(source.join("project.json")).unwrap(), original);
    assert!(!output.join("tree").exists());
    let old: Value = serde_json::from_slice(&original).unwrap();
    let reopened = storage::source(&output).unwrap();
    let new: Value = serde_json::from_str(&reopened).unwrap();
    for (id, vertex) in old["mesh"]["vertices"].as_object().unwrap() {
        assert_eq!(new["mesh"]["vertices"][id], *vertex);
    }
    let manifest = fs::read_to_string(output.join("mesh.toml")).unwrap();
    let fields: toml::Table = toml::from_str(&manifest).unwrap();
    let generation = fields["generation"].as_str().unwrap();
    let active = output.join(format!("tree-{generation}"));
    let bounds = fs::read_to_string(active.join(path).join("bounds.toml")).unwrap();
    let info: Value = toml::from_str(&bounds).unwrap();
    assert!(info["min"][2].as_f64().unwrap() > 0.9);
    fs::remove_dir_all(root).unwrap();
}
#[test]
fn streamed_updates_commit_independently_and_stop_on_error() {
    use atk_mesh::{mesh_tree::storage, session::Session};
    use std::io::{BufRead, BufReader, Write};
    use std::process::{Command, Stdio};

    let dir = std::env::temp_dir().join(format!("atk-stream-{}", std::process::id()));
    Session::create_tree(&dir, &atk_mesh::Document::default()).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_atk-mesh-cli"))
        .args(["tree", "update"])
        .arg(&dir)
        .arg("--stream")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    let mut replies = BufReader::new(child.stdout.take().unwrap()).lines();
    let mut reply = || {
        let line = replies.next().unwrap().unwrap();
        serde_json::from_str::<Value>(&line).unwrap()
    };
    let select = json!(["select-box", "objects/1", "all", "-20", "-20", "-20", "20", "20", "20"]);
    writeln!(input, "{select}").unwrap();
    assert_eq!(reply()["ok"], true);
    let saved = storage::tag(&dir).unwrap();
    let lock = Session::lock_workspace(&dir).unwrap();
    writeln!(input, "{select}").unwrap();
    assert_eq!(reply()["ok"], false);
    drop(input);
    assert!(!child.wait().unwrap().success());
    assert_eq!(storage::tag(&dir).unwrap(), saved);
    drop(lock);
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn incremental_updates_reuse_topology_and_respect_the_editor_lock() {
    use atk_mesh::{mesh_tree::storage, session::Session};
    let dir = std::env::temp_dir().join(format!("atk-save-{}", std::process::id()));
    Session::create_tree(&dir, &atk_mesh::Document::default()).unwrap();
    let generation = || {
        let manifest: toml::Table =
            toml::from_str(&fs::read_to_string(dir.join("mesh.toml")).unwrap()).unwrap();
        dir.join(format!("tree-{}", manifest["generation"].as_str().unwrap()))
    };
    let update = |text: &str| {
        storage::update(
            &dir,
            &text
                .split_whitespace()
                .map(String::from)
                .collect::<Vec<_>>(),
        )
    };
    let select = "select-box objects/1 all -20 -20 -20 20 20 20";
    let old = generation();
    let lock = Session::lock_workspace(&dir).unwrap();
    assert!(update(select).is_err());
    drop(lock);
    assert!(
        update(&format!(
            "{select} -- move objects/1/selections/missing 0 1 0"
        ))
        .is_err()
    );
    assert_eq!(old, generation());
    update(select).unwrap();
    let previous = generation();
    let patch = Path::new("objects/1/patches/000000");
    let faces = patch.join("faces.tsv");
    let vertices = patch.join("vertices.tsv");
    let old_points = fs::read(previous.join(&vertices)).unwrap();
    let old_faces = fs::read(previous.join(&faces)).unwrap();
    let file = fs::File::options()
        .write(true)
        .open(previous.join(&faces))
        .unwrap();
    file.set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000))
        .unwrap();
    let stamp = file.metadata().unwrap().modified().unwrap();
    drop(file);
    let reply = update("move objects/1/selections/all 0 1 0").unwrap();
    let current = generation();
    assert_ne!(previous, current);
    assert!(!previous.exists());
    assert_eq!(old_faces, fs::read(current.join(&faces)).unwrap());
    assert_ne!(old_points, fs::read(current.join(&vertices)).unwrap());
    let stats = &reply["tree_files"];
    assert!(stats["written"].as_u64().unwrap() > 0);
    if stats["copied"] == 0 {
        assert!(stats["reused"].as_u64().unwrap() > 0);
        assert_eq!(
            stamp,
            fs::metadata(current.join(&faces))
                .unwrap()
                .modified()
                .unwrap()
        );
    }
    assert!(!dir.join("project.json").exists());
    storage::open(&dir).unwrap();
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn assembly_updates_preserve_untouched_objects_and_count_every_file() {
    use atk_mesh::{Document, mesh_tree::storage, session::Session};

    let root = std::env::temp_dir().join(format!("atk-assembly-{}", std::process::id()));
    let source = root.join("source");
    let active = root.join("active");
    let expected = root.join("expected");
    let mut doc = Document::empty();
    for i in 0..9 {
        let x = i * 2;
        doc.execute(json!({
            "command": "object_create_box", "name": format!("Part {i}"),
            "min": [x, 0, 0], "max": [x + 1, 1, 1]
        }))
        .unwrap();
    }
    Session::create_tree(&source, &doc).unwrap();

    let args = |s: &str| s.split_whitespace().map(str::to_owned).collect::<Vec<_>>();
    let select = args("select-box objects/1 top 0 0 1 1 1 1");
    let movement = args("move objects/1/selections/top 0 0 0.25");
    storage::revise(&source, &active, &select).unwrap();
    storage::revise(&active, &expected, &movement).unwrap();
    let reply = storage::update(&active, &movement).unwrap();
    let stats = &reply["tree_files"];
    assert_eq!(stats["patches_processed"], 1);

    let manifest = fs::read_to_string(active.join("mesh.toml")).unwrap();
    let fields: toml::Table = toml::from_str(&manifest).unwrap();
    let generation = fields["generation"].as_str().unwrap();
    let mut pending = vec![active.join(format!("tree-{generation}"))];
    let mut count = 0;
    while let Some(dir) = pending.pop() {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                pending.push(path);
            } else {
                count += 1;
            }
        }
    }
    let written = stats["written"].as_u64().unwrap();
    let reused = stats["reused"].as_u64().unwrap();
    assert!(count > 32);
    assert_eq!(written + reused, count);
    assert_eq!(storage::source(&active).unwrap(), storage::source(&expected).unwrap());
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn incremental_topology_preserves_distant_patches_and_updates_seams() {
    use atk_mesh::mesh_tree::storage;
    let root = std::env::temp_dir().join(format!("atk-seams-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let source = root.join("original");
    fs::create_dir(&source).unwrap();
    let mut project = json!({"version":1,"mesh":{"vertices":{},"faces":{},"selection":[]}});
    for y in 0..50 {
        for x in 0..50 {
            let id = 1 + x + 50 * y;
            project["mesh"]["vertices"][id.to_string()] = json!([x, y, 0]);
            if x < 49 && y < 49 {
                project["mesh"]["faces"][id.to_string()] = json!([id, id + 1, id + 51, id + 50]);
            }
        }
    }
    fs::write(source.join("project.json"), project.to_string()).unwrap();
    let native = root.join("native");
    storage::revise(&source, &native, &[]).unwrap();
    let active = || {
        let manifest: toml::Table =
            toml::from_str(&fs::read_to_string(native.join("mesh.toml")).unwrap()).unwrap();
        native
            .join(format!("tree-{}", manifest["generation"].as_str().unwrap()))
            .join("objects/1")
    };
    let seam = fs::read_to_string(active().join("patches/000000/boundary.tsv")).unwrap();
    let row: Vec<_> = seam.lines().nth(1).unwrap().split('\t').collect();
    let args = |text: &str| {
        text.split_whitespace()
            .map(String::from)
            .collect::<Vec<_>>()
    };
    let split = args(&format!("split-edge objects/1 {} {} 0.5", row[0], row[1]));
    let reference = root.join("reference");
    storage::revise(&native, &reference, &split).unwrap();
    let managed = root.join("sparse");
    storage::create_sparse(&native, &managed).unwrap();
    let generation = || {
        let text = fs::read_to_string(managed.join("mesh.toml")).unwrap();
        let manifest: toml::Table = toml::from_str(&text).unwrap();
        manifest["generation"].as_str().unwrap().to_owned()
    };
    let start = generation();
    let managed_split = storage::update(&managed, &split).unwrap();
    assert_eq!(managed_split["tree_files"]["written"], 1);
    assert_eq!(managed_split["tree_files"]["reused"], 0);
    assert!(managed_split["tree_files"]["patches_processed"].as_u64().unwrap() >= 2);
    assert_eq!(storage::source(&managed).unwrap(), storage::source(&reference).unwrap());
    let tag = storage::tag(&managed).unwrap();
    assert!(storage::update(&managed, &split).is_err());
    assert_eq!(storage::tag(&managed).unwrap(), tag);
    let reply = storage::update(&native, &split).unwrap();
    assert_eq!(reply["tree_files"]["patches_repartitioned"], 2);
    let count = fs::read_dir(active().join("patches")).unwrap().count();
    assert!(reply["tree_files"]["patches_processed"].as_u64().unwrap() < count as u64);
    assert_eq!(
        storage::source(&native).unwrap(),
        storage::source(&reference).unwrap()
    );
    let vertex = reply["operations"][0]["created_vertices"][0]
        .as_u64()
        .unwrap();
    let routes = fs::read_to_string(active().join("routes.tsv")).unwrap();
    assert!(routes.lines().skip(1).any(|line| {
        let values: Vec<_> = line
            .split_whitespace()
            .map(|s| s.parse::<u64>().unwrap())
            .collect();
        (values[0]..=values[1]).contains(&vertex)
    }));
    for patch in fs::read_dir(active().join("patches")).unwrap() {
        let path = patch.unwrap().path();
        let id = path.file_name().unwrap().to_str().unwrap();
        let boundary = path.join("boundary.tsv");
        if !boundary.exists() {
            continue;
        }
        for line in fs::read_to_string(boundary).unwrap().lines().skip(1) {
            let fields: Vec<_> = line.split('\t').collect();
            let other = active()
                .join("patches")
                .join(fields[3])
                .join("boundary.tsv");
            let reverse = format!(
                "{}\t{}\t{}\t{id}\t{}",
                fields[0], fields[1], fields[4], fields[2]
            );
            assert!(
                fs::read_to_string(other)
                    .unwrap()
                    .lines()
                    .any(|row| row == reverse)
            );
        }
    }
    let before = active();
    assert!(storage::update(&native, &split).is_err());
    assert_eq!(active(), before);
    let inset = storage::update(&native, &args("inset objects/1 1 0.1")).unwrap();
    assert_eq!(inset["tree_files"]["patches_repartitioned"], 1);
    let batch = args("extrude objects/1 1 0.1 -- split-face objects/1 2 2 53");
    let reference = root.join("batch");
    storage::revise(&native, &reference, &batch).unwrap();
    storage::update(&managed, &args("inset objects/1 1 0.1")).unwrap();
    let managed_batch = storage::update(&managed, &batch).unwrap();
    assert_eq!(managed_batch["tree_files"]["written"], 1);
    assert_eq!(generation(), start);
    assert_eq!(storage::source(&managed).unwrap(), storage::source(&reference).unwrap());
    let reply = storage::update(&native, &batch).unwrap();
    assert_eq!(reply["tree_files"]["patches_repartitioned"], 1);
    assert_eq!(
        storage::source(&native).unwrap(),
        storage::source(&reference).unwrap()
    );
    let mut session = atk_mesh::session::Session::open_workspace(native.clone()).unwrap();
    let result =
        session.execute(json!({"command":"split_edge","object":1,"edge":[3,4],"fraction":0.5}));
    assert_eq!(result["ok"], true, "{result}");
    drop(session);
    let mut editor = atk_mesh::session::Session::open_editor(managed.clone(), false, false).unwrap();
    let result = editor.execute(json!({"command":"split_edge","object":1,"edge":[3,4],"fraction":0.5}));
    assert_eq!(result["ok"], true, "{result}");
    assert_eq!(generation(), start);
    assert_eq!(storage::source(&managed).unwrap(), storage::source(&native).unwrap());
    let undo = editor.execute(json!({"command":"undo"}));
    assert_eq!(undo["ok"], true, "{undo}");
    let saved: Value = serde_json::from_str(&storage::source(&managed).unwrap()).unwrap();
    let original: Value = serde_json::from_str(&storage::source(&reference).unwrap()).unwrap();
    assert_eq!(saved["mesh"], original["mesh"]);
    drop(editor);
    storage::open(&native).unwrap();
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn sparse_rotation_reopens_across_both_logs_and_ignores_unpublished_pages() {
    use atk_mesh::mesh_tree::storage;

    let root = std::env::temp_dir().join(format!("atk-rotate-{}", std::process::id()));
    let source = root.join("original");
    let managed = root.join("managed");
    let reference = root.join("reference");
    fs::create_dir_all(&source).unwrap();
    let size = 61;
    let mut mesh = json!({"vertices": {}, "faces": {}, "selection": []});
    for y in 0..size {
        for x in 0..size {
            let id = 1 + x + y * size;
            mesh["vertices"][id.to_string()] = json!([x, y, 0]);
            if x + 1 < size && y + 1 < size {
                mesh["faces"][id.to_string()] = json!([id, id + 1, id + size + 1, id + size]);
            }
        }
    }
    let project = json!({"version":1,"mesh":mesh});
    fs::write(source.join("project.json"), project.to_string()).unwrap();
    storage::create_sparse(&source, &managed).unwrap();
    let path = managed.join("mesh.toml");
    let manifest = || {
        let text = fs::read_to_string(&path).unwrap();
        toml::from_str::<toml::Table>(&text).unwrap()
    };
    let initial = manifest();
    let generation = initial["generation"].as_str().unwrap();
    let folder = managed.join(format!("tree-{generation}"));
    let slots = [folder.join("positions.log"), folder.join("positions.spare")];
    let args = |s: &str| s.split_whitespace().map(str::to_owned).collect::<Vec<_>>();
    let inset = args("inset objects/1 1 0.002");
    let mut all = Vec::new();

    for (i, old) in slots.iter().enumerate() {
        let limit = manifest()["rotation"]["limit"].as_integer().unwrap() as u64;
        let tail = fs::OpenOptions::new().write(true).open(old).unwrap();
        tail.set_len(limit + 11).unwrap();
        drop(tail);
        let before = fs::read(&path).unwrap();
        let saved = storage::source(&managed).unwrap();
        for step in 0..16 {
            let receipt = storage::update(&managed, &inset).unwrap();
            assert!(receipt["tree_files"]["maintenance_bytes"].is_number());
            let state = manifest();
            assert_eq!(state["generation"].as_str().unwrap(), generation);
            assert_eq!(state["rotation"]["secondary"].as_bool(), Some(i == 0));
            let copying = state["rotation"]["copying"].as_bool().unwrap();
            if step == 0 {
                assert!(copying);
                // Simulate an interruption after log writes but before publication.
                fs::write(&path, &before).unwrap();
                assert_eq!(storage::source(&managed).unwrap(), saved);
                continue;
            }
            if !all.is_empty() {
                all.push("--".to_owned());
            }
            all.extend(inset.clone());
            storage::open(&managed).unwrap();
            if !copying {
                break;
            }
        }
        assert_eq!(fs::metadata(old).unwrap().len(), 0);
    }

    storage::revise(&source, &reference, &all).unwrap();
    assert_eq!(storage::source(&managed).unwrap(), storage::source(&reference).unwrap());
    fs::remove_dir_all(root).unwrap();
}
