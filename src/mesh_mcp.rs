use super::{Duration, Value, command_catalog, execute_mcp_tool, json, mcp};

pub(super) fn catalog(compact: bool) -> Vec<Value> {
    let mut tools: Vec<_> = command_catalog::cli_tools()
        .iter()
        .filter(|tool| {
            !compact
                || matches!(
                    tool["name"].as_str(),
                    Some("intent" | "material_source" | "material_import" | "help" | "batch" | "capture" | "pick" | "query_mesh" | "inspect_defects" | "review_feedback")
                )
        })
        .cloned()
        .collect();
    if compact {
        for tool in &mut tools {
            if tool["name"] == "inspect_defects" {
                tool["description"] = json!("Check defects. Use group_by:object_pair to rank problem joins. Default gives counts and samples. Set offset:0 for all findings on the first page, then follow next_offset. Use response:full for scope IDs.");
            }
            if tool["name"] == "query_mesh" {
                tool["description"] = json!("Page geometry. Objects default to id, name and vertex_count. Use fields for bounds and counts, ids to filter, response:full for links and context.");
            }
        }
    }
    let mut edit = mcp::batch_tool("mesh_edit");
    edit["description"] = json!(
        "Use at shape milestones. Submit batch commands with summary:true, save_once:true and view.solo_collections to inspect an assembly before dependent work. Returns PNG and spatial.status. Resolve needs_repair before finishing. For unchecked run inspect_defects. Use view.response full for individual replies. Stops at first error, retaining earlier steps."
    );
    let schema = &mut edit["inputSchema"];
    schema["additionalProperties"] = json!(false);
    schema["properties"]["commands"]["maxItems"] = json!(1022);
    schema["properties"]["summary"] = json!({"type":"boolean","description":"Summarize compatible edits including as/ref bindings with one inline preview. Queries and full responses keep individual replies."});
    schema["properties"]["save_once"] = json!({"type":"boolean","description":"Save the completed prefix once at batch end, including on command failure. Intermediate states are not durable until then."});
    schema["properties"]["view"] = json!({"type":"object","description":"Capture parameters including solo_collections, mode, yaw, pitch and width. A collection created as group can be framed with solo_collections:[{ref:'group.collection'}]. Y up. Auto-fit visible geometry unless center, zoom or fit:false supplied. Painting shows vertex_colors. Omit command."});
    tools.push(edit);
    tools.push(json!({"name":"mesh_schema","description":"Use search for shapes or keywords (rounded box, cylinder, tube), names for short signatures, name with optional action for a full schema, or omit all for the index.","inputSchema":{"type":"object","properties":{"search":{"type":"string"},"name":{"type":"string"},"command":{"type":"string"},"action":{"type":"string"},"names":{"type":"array","items":{"type":"string"},"minItems":1,"maxItems":16}},"additionalProperties":false}}));
    tools
}

fn matching_commands(tools: &[Value], query: &str) -> Vec<Value> {
    let lower = query.to_ascii_lowercase();
    let words: Vec<_> = lower.split(|c: char| !c.is_alphanumeric()).filter(|s| !s.is_empty()).collect();
    let exact = words.join("_");
    if tools.iter().any(|tool| tool["name"] == exact) {
        return vec![json!(exact)];
    }
    let primitives = command_catalog::primitive_commands(query);
    if !primitives.is_empty() && !lower.contains('_') && !words.iter().any(|word| matches!(*word, "select" | "pick" | "add" | "move" | "inspect")) {
        return primitives.into_iter().map(Value::from).collect();
    }
    let mut matches = Vec::new();
    for tool in tools {
        let name = tool["name"].as_str().unwrap();
        let description = tool["description"].as_str().unwrap_or_default().to_ascii_lowercase();
        let mut score = 0;
        for word in &words {
            if name.contains(word) {
                score += 4;
            } else if description.contains(word) {
                score += 1;
            }
        }
        if score > 0 {
            matches.push((std::cmp::Reverse(score), name));
        }
    }
    matches.sort_unstable();
    matches.into_iter().take(6).map(|(_, name)| json!(name)).collect()
}

pub(super) fn schema(arguments: &Value) -> Result<Value, String> {
    let tools = command_catalog::editor_tools();
    if let Some(search) = arguments.get("search") {
        let term = search.as_str().filter(|s| !s.trim().is_empty()).ok_or("search requires keywords")?;
        if arguments.as_object().unwrap().len() != 1 {
            return Err("use search alone".into());
        }
        let names = matching_commands(tools, term);
        if names.is_empty() {
            return Err("no matching commands; try help with intent".into());
        }
        return schema(&json!({"names":names}));
    }
    if let Some(fields) = arguments.as_object() {
        if fields.keys().any(|key| !matches!(key.as_str(), "name" | "names" | "action" | "command")) {
            return Err("mesh_schema expects name or names. Use name for a single command.".into());
        }
    }
    if arguments.get("command").is_some() && arguments.get("name").is_some() {
        return Err("use name or its alias command, not both".into());
    }
    let single = arguments.get("name").or_else(|| arguments.get("command"));
    if let Some(action) = arguments.get("action") {
        let name = single.ok_or("action requires a family name")?;
        let family = tools.iter().find(|tool| tool["name"] == *name).ok_or("unknown family")?;
        let cases = family["inputSchema"]["allOf"].as_array().ok_or("this command has no family actions")?;
        let branch = cases.iter().map(|case| &case["then"]).find(|case| case["properties"]["action"]["const"] == *action);
        let spec = branch.ok_or_else(|| format!("choose action from {}", family["inputSchema"]["properties"]["action"]["enum"]))?;
        if arguments.get("names").is_some() {
            return Err("use a single name with action".into());
        }
        return Ok(json!({"ok":true,"result":{"name":name,"action":action,"inputSchema":spec}}));
    }
    if let Some(names) = arguments.get("names") {
        let names = names.as_array().ok_or("names must be an array")?;
        if single.is_some() || !(1..=16).contains(&names.len()) {
            return Err("use name alone or names with 1..16 commands".into());
        }
        let mut index = json!({});
        for name in names {
            let key = name.as_str().ok_or("command names must be strings")?;
            let Some(tool) = tools.iter().find(|t| t["name"] == key) else {
                index[key] = json!({"error":"unknown command","suggestions":matching_commands(tools,key)});
                continue;
            };
            index[key] = command_catalog::signature(tool);
        }
        if index.as_object().unwrap().values().all(|entry| entry.get("error").is_some()) {
            return Err(format!("unknown commands: {index}"));
        }
        return Ok(json!({"ok":true,"result":index}));
    }
    if let Some(name) = single {
        let tool = tools
            .iter()
            .find(|t| &t["name"] == name)
            .ok_or_else(|| format!("unknown editor command; try {:?}", matching_commands(tools, name.as_str().unwrap_or_default())))?;
        Ok(json!({"ok":true,"result":tool}))
    } else {
        Ok(json!({"ok":true,"result":tools.iter().map(|t|&t["name"]).collect::<Vec<_>>()}))
    }
}

pub(super) fn call(
    name: &str,
    args: &Value,
    port: u16,
    timeout: Option<Duration>,
    compact: bool,
) -> Result<Value, String> {
    let run = |name: &str, args: &Value| {
        execute_mcp_tool(name, args, port, timeout).map_err(|e| e.to_string())
    };
    if name != "mesh_edit" {
        return run(name, args);
    }
    if args
        .as_object()
        .unwrap()
        .keys()
        .any(|key| !matches!(key.as_str(), "commands" | "view" | "save_once" | "summary"))
    {
        return Err(r#"Use mesh_edit with {"commands":[{"command":"..."}]} and optional view, save_once, summary."#.into());
    }
    let mut commands = mcp::batch_commands(args)?.to_vec();
    let count = commands.len();
    if count > 1022 {
        return Err("mesh_edit allows up to 1022 commands plus feedback".into());
    }
    let mut view = json!({"command":"capture","width":640,"height":640});
    if let Some(options) = args.get("view") {
        view = mcp::native_command("capture", options)?;
        let fields = view.as_object_mut().unwrap();
        fields.entry("width").or_insert(json!(640));
        fields.entry("height").or_insert(json!(640));
    }
    if compact && view.get("center").is_none() && view.get("zoom").is_none() {
        view.as_object_mut().unwrap().entry("fit").or_insert(json!(true));
    }
    if view.get("mode").is_none() && commands.iter().any(|step| step["command"] == "vertex_color_set") {
        view["mode"] = json!("vertex_colors");
    }
    view["response"] = json!("full");
    commands.push(json!({"command":"query_mesh","kind":"objects"}));
    commands.push(view);
    // A single editor batch keeps the summary and capture on the same revision.
    let mut batch = json!({"commands":commands,"preview_spatial":true});
    if let Some(save_once) = args.get("save_once") {
        batch["save_once"] = json!(save_once.as_bool().ok_or("save_once must be boolean")?);
    }
    let summarize = match args.get("summary") {
        Some(Value::Bool(value)) => *value,
        Some(_) => return Err("summary must be boolean".into()),
        None => compact && count > 1,
    };
    if summarize && args["view"]["response"] != "full" {
        batch["preview_summary"] = json!(true);
        if args["summary"] == true {
            batch["preview_bindings"] = json!(true);
        }
    }
    let mut result = run("batch", &batch)?;
    if let Some(failed) = result["failed_command"].as_u64() {
        result["failed_stage"] = json!(if failed <= count as u64 {
            "commands"
        } else if failed == count as u64 + 1 {
            "summary"
        } else {
            "capture"
        });
        if failed > count as u64 {
            result["edits_applied"] = json!(true);
            result["advice"] = json!("Commands completed. Retry only the failed feedback request.");
        }
    }
    Ok(result)
}

// Project the compact client reply only after binding, recording and persistence.
fn compact_pick(args: &Value, result: &mut Value) {
    let mut apply = result["apply"].clone();
    let key = if apply.get("faces").is_some() { "faces" } else { "vertices" };
    if !apply[key].as_array().is_some_and(|ids| ids.len() > 8) && apply[key]["truncated"] != true {
        return;
    }
    if let Some(token) = result.as_object_mut().and_then(|fields| fields.remove("pick_ref")) {
        apply[key] = json!({"pick":token});
        result["apply"] = apply;
    } else {
        // Older editors can still resolve a pick within a batch.
        let mut pick = args.clone();
        pick["command"] = json!("pick");
        pick["revision"] = result["revision"].clone();
        pick["as"] = json!("picked");
        apply[key] = json!({"ref":format!("picked.apply.{key}")});
        result["apply"] = json!({"command":"batch","commands":[pick,apply]});
    }
    if let Some(fields) = result.as_object_mut() {
        for field in ["vertices", "faces", "selection"] {
            fields.remove(field);
        }
    }
}

pub(super) fn compact_feedback(name: &str, args: &Value, reply: &mut Value) {
    if reply["ok"] != true {
        return;
    }
    if name == "mesh_edit" && reply["preview"].is_object() {
        let preview = &mut reply["preview"];
        compact_capture(preview);
        if let Some(fields) = preview.as_object_mut() {
            fields.remove("objects");
            fields.remove("inventory");
        }
        return;
    }
    if name == "pick" && args["response"] != "full" {
        compact_pick(args, &mut reply["result"]);
        return;
    }
    if name == "inspect_defects" && args["response"] != "full" {
        let overview = args.get("offset").is_none() && args.get("limit").is_none();
        compact_defects(&mut reply["result"], overview);
        return;
    }
    if name == "capture" && args["response"] != "full" {
        compact_capture(&mut reply["result"]);
        return;
    }
    if !matches!(name, "mesh_edit" | "batch") {
        return;
    }
    let Some(commands) = args["commands"].as_array() else { return };
    let Some(replies) = reply.get_mut("replies").and_then(Value::as_array_mut) else { return };
    for (step, item) in commands.iter().zip(replies.iter_mut()) {
        if step["command"] == "capture" && step["response"] != "full" && item["ok"] == true {
            compact_capture(&mut item["result"]);
        }
    }
    if name != "mesh_edit" || args["view"]["response"] == "full" {
        return;
    }
    let count = commands.len();
    if replies.len() != count + 2 || replies[count + 1]["ok"] != true {
        return;
    }
    for (i, step) in commands.iter().enumerate() {
        if step["response"] == "full" {
            continue;
        }
        let (prefix, rest) = replies.split_at_mut(i + 1);
        let result = &mut prefix[i]["result"];
        if step["command"] == "pick" {
            let next = commands.get(i + 1);
            let applied = next.is_some_and(|cmd| {
                step["as"] == "picked" && step["revision"].is_number()
                    && (cmd["vertices"]["ref"] == "picked.apply.vertices"
                        || cmd["faces"]["ref"] == "picked.apply.faces")
            });
            if applied && result["ambiguous"] == false {
                if let Some(fields) = result.as_object_mut() {
                    for key in ["apply", "selection", "vertices", "faces", "camera", "visibility", "candidates", "hit"] {
                        fields.remove(key);
                    }
                }
            } else {
                compact_pick(step, result);
            }
        }
        if matches!(step["command"].as_str(), Some("select" | "move")) {
            let next = &rest[0]["result"];
            if let Some(fields) = result.as_object_mut() {
                fields.retain(|key, value| {
                    !matches!(key.as_str(), "counts" | "geometry" | "topology" | "validation" | "selection")
                        || next.get(key) != Some(value)
                });
            }
        }
    }
    compact_capture(&mut replies[count + 1]["result"]);
    let mut changed = std::collections::BTreeSet::new();
    let mut last = None;
    for (i, step) in commands.iter().enumerate() {
        let result = &replies[i]["result"];
        if step["response"] == "full" || !result["counts"].is_object() || !result["operation"].is_object() {
            continue;
        }
        if let Some(id) = result["operation"]["object"].as_u64() {
            changed.insert(id);
        }
        last = Some(i);
    }
    let Some(last) = last else { return };
    for (i, step) in commands.iter().enumerate() {
        let result = &mut replies[i]["result"];
        if step["response"] != "full" && result["counts"].is_object() && result["operation"].is_object() {
            edit_delta(result, i == last);
        }
    }
    let capture = &mut replies[count + 1]["result"];
    if let Some(fields) = capture.as_object_mut() {
        fields.remove("objects");
        fields.remove("inventory");
        for key in ["width","height","projection"] {
            if fields.get(key).is_some() && fields.get(key) == fields.get("camera").and_then(|camera| camera.get(key)) {
                fields.remove(key);
            }
        }
    }
    let summary = &mut replies[count]["result"];
    summary["scope"] = json!("reported objects on this page");
    if summary["next_offset"].is_number() {
        summary["inventory"] = json!({"command":"query_mesh","kind":"objects"});
    }
    if let Some(items) = replies[count]["result"]["items"].as_array_mut() {
        items.retain(|item| item["id"].as_u64().is_some_and(|id| changed.contains(&id)));
        for item in items {
            if let Some(fields) = item.as_object_mut() {
                fields.retain(|key, _| matches!(key.as_str(), "id" | "name" | "vertex_count"));
            }
        }
    }
}

fn compact_capture(result: &mut Value) {
    if !result["png_base64"].as_str().is_some_and(|s| s.starts_with("iVBORw0KGgo")) {
        return;
    }
    let Some(fields) = result.as_object_mut() else { return };
    // The standard SVG is a wrapper around the same PNG sent as image content.
    if fields.get("svg").and_then(Value::as_str).is_some_and(|s| s.contains("data:image/png;base64,")) {
        fields.remove("svg");
    }
    if let Some(thin) = fields.get_mut("thin_features").and_then(Value::as_object_mut) {
        thin.remove("edge_sample");
        thin.remove("face_sample");
        thin.remove("scope");
    }
    let simple_view = matches!(fields.get("mode").and_then(Value::as_str), Some("shaded" | "topology" | "textured" | "material" | "vertex_colors"));
    if simple_view {
        for key in ["depth_range","depth_encoding","normal_encoding","normal_space","unassigned_collection_rgb","background_rgb"] {
            fields.remove(key);
        }
        for key in ["face_id_colors","object_id_colors","collection_id_colors"] {
            if fields.get(key).and_then(Value::as_object).is_some_and(|v| v.is_empty()) {
                fields.remove(key);
            }
        }
    }
    if let Some(visibility) = fields.get("visibility") {
        let all_visible = visibility["solo_objects"].is_null()
            && visibility["hide_objects"].as_array().is_some_and(Vec::is_empty)
            && visibility["visible_object_count"] == visibility["total_object_count"];
        if all_visible {
            fields.remove("visibility");
        }
    }
    if simple_view && fields.get("objects").and_then(Value::as_object).is_some_and(|items| items.len() > 4) {
        fields.remove("objects");
        fields.insert("inventory".into(),json!({"command":"query_mesh","kind":"objects"}));
    }
    if let Some(objects) = fields.get_mut("objects").and_then(Value::as_object_mut) {
        for object in objects.values_mut() {
            if let Some(vertices) = object.get("vertices").and_then(Value::as_array) {
                let count = vertices.len();
                object.as_object_mut().unwrap().remove("vertices");
                object["vertex_count"] = json!(count);
            }
        }
    }
}

fn count_field(parent: &mut Value, field: &str, count_key: &str) {
    let value = &parent[field];
    let count = if value["truncated"] == true {
        value["count"].as_u64()
    } else {
        value.as_array().map(|items| items.len() as u64)
    };
    let Some(count) = count else { return };
    parent.as_object_mut().unwrap().remove(field);
    parent[count_key] = json!(count);
}

fn edit_delta(result: &mut Value, last: bool) {
    count_field(result, "selection", "selection_count");
    let fields = result.as_object_mut().unwrap();
    fields.remove("history");
    if last {
        if fields.get("geometry").and_then(Value::as_object).is_some_and(|checks| checks.values().all(|v| v=="not_checked")) {
            fields.remove("geometry");
            fields.insert("geometry_checked".into(),json!(false));
        }
        // Only omit values duplicated by the final topology check.
        let topology = fields.get("topology").cloned().unwrap_or_default();
        if let Some(validation) = fields.get_mut("validation").and_then(Value::as_object_mut) {
            for key in ["boundary_edges","non_manifold_edges"] {
                if validation.get(key) == Some(&topology[key]) {
                    validation.remove(key);
                }
            }
        }
    }
    if !last {
        for key in ["counts", "geometry", "topology", "validation"] {
            fields.remove(key);
        }
    }
    let op = result["operation"].as_object_mut().unwrap();
    if op.contains_key("geometry_counts") {
        for key in ["profile_points","path_points","segments","mode","bands","rings"] {
            op.remove(key);
        }
    }
    for key in ["created_face_ids", "created_faces", "created_vertices", "bands", "rings", "removed_faces"] {
        let Some(value) = op.get(key) else { continue };
        let count = value.as_array().map(|v| v.len() as u64).or_else(||value["count"].as_u64());
        if let Some(count) = count {
            op.remove(key);
            if count > 0 && (key == "removed_faces" || !op.contains_key("geometry_counts")) {
                op.insert(format!("{key}_count"), json!(count));
            }
        }
    }
}

fn compact_defects(result: &mut Value, overview: bool) {
    count_field(&mut result["scope"], "faces", "face_count");
    let topology = &mut result["topology"];
    count_field(topology, "branching_boundary_vertices", "branching_boundary_vertex_count");
    count_field(topology, "edge_findings", "edge_finding_count");
    if let Some(fields) = topology.as_object_mut() {
        fields.remove("components");
    }
    if !overview || result["group_by"] == "object_pair" {
        return;
    }
    let Some(items) = result.get_mut("items").and_then(Value::as_array_mut) else { return };
    let mut kinds = std::collections::BTreeSet::new();
    items.retain(|item| kinds.insert((item["kind"].to_string(), item["intentional"].as_bool())));
    items.truncate(4);
    result["overview"] = json!("Examples from first page only. Repeat with offset:0 for all page details.");
}
