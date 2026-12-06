use serde_json::{Value, json};
use std::sync::OnceLock;

pub fn cli_tools() -> &'static [Value] {
    static TOOLS: OnceLock<Vec<Value>> = OnceLock::new();
    TOOLS.get_or_init(|| {
        let mut tools = legacy_tools();
        tools.extend([
            tool("list_viewer_sessions", "List active tabs scoped to the mesh project.", json!({"type":"object"})),
            tool("viewer_context", "Read a tab's current camera, selection and view state. Specify its ID when several tabs are open.", json!({"type":"object","properties":{"id":{"type":"string"}}})),
            tool("list_viewer_snapshots", "List saved mesh viewer snapshots.", json!({"type":"object"})),
            tool("viewer_snapshot", "Read a saved mesh viewer snapshot by its ID.", json!({"type":"object","properties":{"id":{"type":"string"}},"required":["id"]})),
        ]);
        tools.extend(crate::feedback::tools());
        tools.extend(crate::workflow::resource_tools());
        tools.extend(crate::reconstruction::tools());
        tools.push(crate::help::tool());
        tools.sort_unstable_by(|left, right| left["name"].as_str().cmp(&right["name"].as_str()));
        tools
    })
}

pub fn editor_tools() -> &'static [Value] {
    static TOOLS: OnceLock<Vec<Value>> = OnceLock::new();
    TOOLS.get_or_init(|| {
        cli_tools().iter().filter(|tool| {
            let name = tool["name"].as_str().expect("mesh tool name");
            !crate::feedback::is_name(name) && !crate::reconstruction::is_local(name) && name != "replay"
        }).cloned().collect()
    })
}

fn legacy_tools() -> Vec<Value> {
    let mut catalog: Value = serde_json::from_str(include_str!("mcp_tools.json")).expect("valid mesh command catalog");
    catalog["result"]["tools"].as_array_mut().map(std::mem::take).expect("mesh command list")
}

pub(crate) fn tool(name: &str, description: &str, schema: Value) -> Value {
    json!({"name":name,"description":description,"inputSchema":schema})
}
