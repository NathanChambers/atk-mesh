use atk_mesh::{Document, command_catalog};
use serde_json::{Value, json};

fn save(d: &mut Document) -> Value {
    d.execute(json!({"command":"save"})).unwrap()
}
fn sheet() -> Document {
    let mut d = Document::empty();
    let rows: Vec<_> = (0..5)
        .map(|y| (0..5).map(|x| [x, y, 0]).collect::<Vec<_>>())
        .collect();
    d.execute(json!({"command":"quad_strip","name":"disk","sections":rows}))
        .unwrap();
    d.execute(json!({"command":"freeze_surface","object":1,"name":"ref"}))
        .unwrap();
    d
}

#[test]
fn preview_and_direct_edits_match_native_history() {
    for (legacy, mut q) in [
        (
            "shape_region",
            json!({"command":"deform","action":"region","object":1,"vertices":[13],"radius":2,"camera":{"yaw":90,"pitch":0,"width":800,"height":600,"zoom":100},"delta_pixels":[20,0]}),
        ),
        (
            "quad_strip",
            json!({"command":"connect","action":"strip","name":"strip","sections":[[[0,0,1],[1,0,1]],[[0,1,1],[1,1,1]]]}),
        ),
        (
            "conform_surface",
            json!({"command":"fit","action":"reference","object":1,"reference":"ref","max_move":0.1}),
        ),
        (
            "subdivision_surface",
            json!({"command":"refine","action":"subdivide","source":1,"name":"sub","levels":1}),
        ),
        (
            "optimize_surface",
            json!({"command":"refine","action":"optimize","object":1,"max_move":0.1}),
        ),
    ] {
        let mut d = sheet();
        let before = save(&mut d);
        let rev = d.revision();
        q["preview"] = json!(true);
        let plan = d.execute(q.clone()).unwrap();
        assert_eq!(d.revision(), rev);
        assert_eq!(save(&mut d), before);
        assert_eq!(
            plan["impact"]["connectivity_changed"],
            matches!(legacy, "quad_strip" | "subdivision_surface")
        );
        assert_eq!(plan["apply"]["command"], q["command"]);
        let outcome = d.execute(plan["apply"].clone()).unwrap();
        assert_eq!(plan["operation"], outcome["operation"]);
        assert!(
            d.execute(plan["apply"].clone())
                .unwrap_err()
                .contains("stale")
        );
        let mut control = sheet();
        q["revision"] = json!(rev);
        q["command"] = json!(legacy);
        q.as_object_mut().unwrap().remove("preview");
        q.as_object_mut().unwrap().remove("action");
        control.execute(q).unwrap();
        assert_eq!(save(&mut d), save(&mut control));
        d.execute(json!({"command":"undo"})).unwrap();
        assert_eq!(save(&mut d)["mesh"], before["mesh"]);
    }
}

#[test]
fn invalid_actions_and_mixed_scopes_never_commit() {
    let mut d = sheet();
    let before = save(&mut d);
    for q in [
        json!({"command":"deform","action":"bogus"}),
        json!({"command":"fit","action":"reference","object":1,"reference":"ref","max_move":0.1,"iterations":2}),
        json!({"command":"refine","action":"optimize","object":1,"charts":["rim"],"max_move":0.1}),
        json!({"command":"retopologize","action":"triangulate","object":1}),
        json!({"command":"transaction","commit":true,"commands":[{"command":"connect","action":"strip","name":"first","sections":[[[0,0,1],[1,0,1]],[[0,1,1],[1,1,1]]]},{"command":"refine","action":"missing"}]}),
    ] {
        assert!(d.execute(q).is_err());
        assert_eq!(before, save(&mut d));
    }
    d.execute(json!({"command":"transaction","commit":true,"commands":[{"command":"refine","action":"subdivide","source":1,"name":"test","levels":1}]})).unwrap();
    assert_ne!(before["mesh"]["faces"], save(&mut d)["mesh"]["faces"]);
}

#[test]
fn guided_preview_returns_public_replay() {
    let mut d = Document::empty();
    d.execute(json!({"command":"surface_add","name":"test","points":[[0,0,0],[1,0,0],[2,0,0],[0,1,0],[1,1,0],[2,1,0],[0,2,0],[1,2,0],[2,2,0]],"polygons":[[0,1,4,3],[1,2,5,4],[3,4,7,6],[4,5,8,7]]})).unwrap();
    d.execute(json!({"command":"form_guide_set","name":"ridge","closed":false,"points":[[0,1,0],[1,1,0.2],[2,1,0]]})).unwrap();
    let faces = json!([1, 2, 3, 4]);
    let before = save(&mut d);
    let plan=d.execute(json!({"command":"retopologize","action":"preview","object":1,"faces":faces,"guide":"ridge","rows":2})).unwrap();
    assert_eq!(before, save(&mut d));
    assert_eq!(plan["apply"]["action"], "reroute");
    assert_eq!(plan["impact"]["faces_removed"], 4);
    let applied = d.execute(plan["apply"].clone()).unwrap();
    assert_eq!(applied["operation"]["created_faces"], plan["created_faces"]);
}

#[test]
fn middle_row_follows_the_guide_across_a_four_cell_disk() {
    let mut d = sheet();
    d.execute(
        json!({"command":"form_guide_set","name":"ridge","points":[[0,2,0],[2,2,0.2],[4,2,0]]}),
    )
    .unwrap();
    let faces: Vec<_> = (1..=16).collect();
    let q = json!({"command":"retopologize","action":"preview","object":1,"faces":faces,"guide":"ridge","rows":4});
    let plan = d.execute(q.clone()).unwrap();
    assert_eq!(plan["grid_corners"], json!([1, 5, 25, 21]));
    assert_eq!(plan["anchors"], json!([11, 15]));
    assert_eq!(plan["interior"][4], json!([2.0, 2.0, 0.2]));
    let mut old = q;
    old.as_object_mut().unwrap().remove("action");
    old["command"] = json!("preview_patch");
    assert_eq!(d.execute(old).unwrap()["polygons"], plan["polygons"]);
    d.execute(plan["apply"].clone()).unwrap();
}

#[test]
fn explicit_false_fit_is_preview_only() {
    let mut d = Document::empty();
    d.execute(json!({"command":"surface_add","name":"panel","points":[[-3,-3,0],[3,-3,0],[3,3,0],[-3,3,0]],"polygons":[[0,1,2,3]]})).unwrap();
    d.execute(json!({"command":"form_guide_set","closed":true,"name":"hole","points":[[-1,-1,0],[-1,1,0],[1,1,0],[1,-1,0]]})).unwrap();
    let before = save(&mut d);
    let mut q = json!({"command":"retopologize","action":"preview","object":1,"faces":[1],"opening_guides":["hole"]});
    let expected = d.execute(q.clone()).unwrap();
    q["fit_sheet"] = json!(false);
    let plan = d.execute(q).unwrap();
    assert_eq!(plan, expected);
    assert_eq!(save(&mut d), before);
    assert_eq!(plan["apply"]["action"], "patch");
    assert!(plan["apply"].get("fit_sheet").is_none());
    d.execute(plan["apply"].clone()).unwrap();
}

#[test]
fn help_accepts_standalone_commands_without_inventing_actions() {
    let mut doc = Document::empty();
    let help = doc.execute(json!({"command":"help","family":"sweep"})).unwrap();
    assert_eq!(help["name"], "sweep");
    assert!(help["inputSchema"]["properties"]["path"].is_object());
    assert!(doc.execute(json!({"command":"help","family":"sweep","action":"unknown"})).is_err());
    assert!(doc.execute(json!({"command":"help","family":"unknown"})).is_err());
}

#[test]
fn family_help_and_selection_guards() {
    let mut d = sheet();
    let before = save(&mut d);
    let help = d
        .execute(json!({"command":"help","family":"deform","action":"radial"}))
        .unwrap();
    assert_eq!(help["actions"].as_object().unwrap().len(), 1);
    assert!(help["actions"]["radial"]["inputSchema"]["properties"]["profile"]["anyOf"].is_array());
    assert!(
        d.execute(
            json!({"command":"deform","action":"radial","object":999,"profile":[[0,0],[4,1]]})
        )
        .is_err()
    );
    assert_eq!(save(&mut d), before);
    let p=d.execute(json!({"command":"deform","action":"radial","object":1,"center":[-1,0,0],"profile":[[0,0],[4,1]],"preview":true})).unwrap();
    assert!(p["impact"]["vertices_moved"].as_u64().unwrap() > 0);
    assert_eq!(save(&mut d), before);
}

#[allow(dead_code)]
#[path = "../src/mcp.rs"]
mod protocol;

#[test]
fn mcp_dispatch_keeps_legacy_callers_without_accepting_unknown_names() {
    let mut doc = Document::empty();
    let mut call = |name: &str, arguments: Value| {
        protocol::dispatch_request(&json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":name,"arguments":arguments}}),"atk-mesh",command_catalog::editor_tools(),true,&mut |name,args|{
       let data=doc.execute(protocol::native_command(name,args)?)?;
       Ok(json!({"ok":true,"result":data}))
    }).unwrap()
    };
    let r = call(
        "quad_strip",
        json!({"name":"strip","sections":[[[0,0,0],[1,0,0]],[[0,1,0],[1,1,0]]]}),
    );
    assert_eq!(r["result"]["isError"], false);
    let r = call(
        "refine",
        json!({"action":"subdivide","name":"check","source":1,"levels":1,"preview":true}),
    );
    assert_eq!(
        r["result"]["structuredContent"]["result"]["impact"]["faces_added"],
        4
    );
    assert_eq!(call("unregistered", json!({}))["error"]["code"], -32602);
}

#[test]
fn both_catalogs_expose_families_and_hide_legacy_commands() {
    for catalog in [
        command_catalog::cli_tools(),
        command_catalog::editor_tools(),
    ] {
        let mut count = 0;
        for name in ["deform", "connect", "fit", "retopologize", "refine"] {
            let tool = catalog.iter().find(|t| t["name"] == name).unwrap();
            let schema = &tool["inputSchema"];
            let actions = schema["properties"]["action"]["enum"].as_array().unwrap();
            count += actions.len();
            assert_eq!(actions.len(), schema["allOf"].as_array().unwrap().len());
        }
        assert_eq!(count, 28);
        let refine = catalog.iter().find(|t| t["name"] == "refine").unwrap();
        let actions = &refine["inputSchema"]["properties"]["action"]["enum"];
        assert!(actions.as_array().unwrap().contains(&json!("fair")));
        assert!(catalog.iter().any(|t| t["name"] == "inspect_surface_bends"));
        assert!(
            catalog
                .iter()
                .all(|t| !command_catalog::is_legacy_modeling_command(t["name"].as_str().unwrap()))
        );
    }
}
