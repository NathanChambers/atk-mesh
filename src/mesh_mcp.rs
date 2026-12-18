use super::{Duration, Value, command_catalog, execute_mcp_tool, json, mcp};

pub(super) fn catalog(compact: bool) -> Vec<Value> {
    let mut tools: Vec<_> = command_catalog::cli_tools()
        .iter()
        .filter(|tool| {
            !compact
                || matches!(
                    tool["name"].as_str(),
                    Some("help" | "batch" | "capture" | "pick" | "query_mesh" | "inspect_defects")
                )
        })
        .cloned()
        .collect();
    let mut edit = mcp::batch_tool("mesh_edit");
    edit["description"] = json!(
        "Apply native Mesh commands in order, then return object summaries and an inline PNG of the current editor. Start with help by intent. Use mesh_schema for parameters. Stops at first error and retains earlier successful steps. Use batch for commands without automatic feedback."
    );
    let schema = &mut edit["inputSchema"];
    schema["additionalProperties"] = json!(false);
    schema["properties"]["commands"]["maxItems"] = json!(1022);
    schema["properties"]["view"] = json!({"type":"object","description":"Optional capture parameters such as mode, yaw, pitch and width. Defaults to a 640px shaded view. Omit command."});
    tools.push(edit);
    tools.push(json!({"name":"mesh_schema","description":"Look up an editor command's input schema for use in batch or mesh_edit. Omit name to list available editor commands.","inputSchema":{"type":"object","properties":{"name":{"type":"string"}},"additionalProperties":false}}));
    tools
}

pub(super) fn schema(arguments: &Value) -> Result<Value, String> {
    let tools = command_catalog::editor_tools();
    if let Some(name) = arguments.get("name") {
        let tool = tools
            .iter()
            .find(|t| &t["name"] == name)
            .ok_or("unknown editor command")?;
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
        .any(|key| !matches!(key.as_str(), "commands" | "view"))
    {
        return Err("mesh_edit accepts commands and view".into());
    }
    let mut commands = mcp::batch_commands(args)?.to_vec();
    let count = commands.len();
    if count > 1022 {
        return Err("mesh_edit allows up to 1022 commands plus feedback".into());
    }
    let mut view = json!({"command":"capture","mode":"shaded","width":640,"height":640});
    if let Some(options) = args.get("view") {
        view = mcp::native_command("capture", options)?;
        let fields = view.as_object_mut().unwrap();
        fields.entry("width").or_insert(json!(640));
        fields.entry("height").or_insert(json!(640));
    }
    view["response"] = json!("full");
    commands.push(json!({"command":"query_mesh","kind":"objects"}));
    commands.push(view);
    // A single editor batch keeps the summary and capture on the same revision.
    let mut result = run("batch", &json!({"commands":commands}))?;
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
