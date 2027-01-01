use serde_json::{Value, json};
use std::sync::OnceLock;

// Top-level chart selection is distinct from chart definitions inside a recipe.
fn chart_selector(command: &str) -> Option<&'static str> {
    match command {
        "inspect_structure" => Some("chart"),
        "preview_structure" | "regenerate_structure" | "regenerate_feature" => Some("charts"),
        _ => None,
    }
}

pub(crate) fn validate_chart_selector(command: &str, request: &Value) -> Result<(), String> {
    for key in ["chart", "charts"] {
        if request.get(key).is_some() && chart_selector(command) != Some(key) {
            return Err(format!("{command} does not support {key}. Use inspect_structure with chart or regenerate_structure/regenerate_feature with charts."));
        }
    }
    Ok(())
}

pub fn cli_tools() -> &'static [Value] {
    static PUBLIC: OnceLock<Vec<Value>> = OnceLock::new();
    PUBLIC.get_or_init(crate::families::tools)
}

pub fn is_legacy_modeling_command(name: &str) -> bool {
    crate::families::route(name).is_some()
}

pub(crate) fn native_tools() -> &'static [Value] {
    static TOOLS: OnceLock<Vec<Value>> = OnceLock::new();
    TOOLS.get_or_init(|| {
        let mut tools = legacy_tools();
        tools.extend([
            tool("material_handoff", "Predict GLB and face-averaged vertex RGB material losses by assigned texture. Inspect incomplete UVs, omitted maps and color spaces.", json!({"type":"object","properties":{
                "object":{"type":"integer"},"faces":{"type":"array","items":{"type":"integer"}},"region":{"type":"string"},"offset":{"type":"integer","minimum":0},"limit":{"type":"integer","minimum":1},"revision":{"type":"integer"}
            }})),
            tool("inspect_lasso", "Inspect visible polygon coverage per face. Use pick with polygon to expand or save the selection.", json!({"type":"object","properties":{
                "view_id":{"type":"integer"},"polygon":{"type":"array","minItems":3,"maxItems":128,"items":{"type":"array","minItems":2,"maxItems":2,"items":{"type":"number"}}},"object":{"type":"integer"},"min_coverage":{"type":"number"},"min_pixels":{"type":"integer"}
            },"required":["view_id","polygon"]})),
            tool("inspect_opening", "Snap four image points to one open boundary and preview fixed, rotating and blended vertices.", json!({"type":"object","properties":{
                "view_id":{"type":"integer"},"object":{"type":"integer"},"anchors":{"type":"array","minItems":4,"maxItems":4,"items":{"type":"array","minItems":2,"maxItems":2,"items":{"type":"number"}}},"corners":{"type":"array","minItems":4,"maxItems":4,"items":{"type":"integer"}},"snap_pixels":{"type":"number"},"blend_radius":{"type":"number"},"pinned":{"type":"array","items":{"type":"integer"}}
            },"required":["view_id","object","blend_radius"],"oneOf":[{"required":["anchors"]},{"required":["corners"]}]})),
            tool("rake_opening", "Pivot a resolved opening around its held sill and blend into the surrounding mesh.", json!({"type":"object","properties":{
                "object":{"type":"integer"},"revision":{"type":"integer"},"corners":{"type":"array","minItems":4,"maxItems":4,"items":{"type":"integer"}},"blend_radius":{"type":"number"},"degrees":{"type":"number"},"pinned":{"type":"array","items":{"type":"integer"}}
            },"required":["object","revision","corners","blend_radius","degrees"]})),
            tool("editor_lease", "Read or renew the editor's idle lease, pin or unpin it, or request a clean exit when idle.", json!({"type":"object","properties":{"action":{"type":"string","enum":["status","renew","pin","unpin","close_when_idle"]}}})),
            tool("batch_submit", "Start an ordered batch on the editor and return immediately. Reuse the same id and commands after a lost reply.", json!({"type":"object","properties":{"id":{"type":"string"},"commands":{"type":"array","minItems":1,"maxItems":1024,"items":{"type":"object"}}},"required":["id","commands"]})),
            tool("batch_status", "Read progress for a batch job. Use reply to fetch one command result by one-based index.", json!({"type":"object","properties":{"id":{"type":"string"},"reply":{"type":"integer","minimum":1,"maximum":1024}},"required":["id"]})),
            tool("list_viewer_sessions", "List active tabs scoped to the mesh project.", json!({"type":"object"})),
            tool("viewer_context", "Read a tab's current camera, selection and view state. Specify its ID when several tabs are open.", json!({"type":"object","properties":{"id":{"type":"string"}}})),
            tool("list_viewer_snapshots", "List saved mesh viewer snapshots.", json!({"type":"object"})),
            tool("review_feedback", "Project review queue. List or get context, claim a queued comment, then submit a note for reviewer approval. Changes require id and current version. Use --project or the project viewer.", json!({
                "type":"object","required":["action"],"properties":{
                    "action":{"enum":["list","get","claim","release","submit","accept","reopen","reply"]},
                    "session":{"type":"string"},"status":{"type":"string"},"id":{"type":"string"},
                    "version":{"type":"integer"},"note":{"type":"string"},"media":{"type":"boolean"}
                }
            })),
            tool("viewer_snapshot", "Read a saved mesh viewer snapshot by its ID.", json!({"type":"object","properties":{"id":{"type":"string"}},"required":["id"]})),
        ]);
        tools.extend(crate::subdivision::continuity::tools());
        tools.extend(crate::cage::tools());
        tools.extend(crate::fitting::tools());
        tools.extend(crate::guide_fit::tools());
        tools.extend(crate::surface_intent::tools());
        tools.extend(crate::structure::tools());
        tools.push(tool("probe_surface","Nearest point and optional ordered intersections from point to end. Choose one saved structure, frozen reference or live object.",json!({"type":"object","required":["point"],"properties":{"structure":{"type":"string"},"reference":{"type":"string"},"object":{"type":"integer"},"faces":{"type":"array"},"point":{"type":"array"},"end":{"type":"array"}}})));
        tools.extend(crate::edge_flow::tools());
        tools.push(crate::grab::schema());
        tools.push(crate::edge_flow::profile::schema());
        tools.extend(crate::remesh::tools());
        tools.push(crate::material_bind::schema());
        tools.push(crate::shaping::molded::schema());
        tools.extend(crate::feedback::tools());
        tools.extend(crate::workflow::resource_tools());
        tools.push(tool("intent", "Read the finished asset brief. Supply a reasoned description to replace it, or empty text to clear it.",
            json!({"type":"object","properties":{"description":{"type":"string"}}})));
        tools.push(crate::workflow::visual_brief::tool());
        tools.extend(crate::reconstruction::tools());
        tools.push(crate::help::tool());
        tools.extend(crate::surface_build::tools());
        tools.push(crate::picking::tool());
        crate::selections::advertise(&mut tools);
        tools.sort_unstable_by(|left, right| left["name"].as_str().cmp(&right["name"].as_str()));
        tools
    })
}

pub fn editor_control_path(name: &str) -> Option<&'static str> {
    match name {
        "batch_submit" | "batch_status" => Some("/batch-jobs"),
        "editor_lease" => Some("/editor-lease"),
        _ => None,
    }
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

/// Common shape vocabulary shared by technique discovery and MCP search.
pub fn primitive_commands(query: &str) -> Vec<&'static str> {
    let lower = query.to_ascii_lowercase();
    let words: Vec<_> = lower.split(|c: char| !c.is_alphanumeric()).collect();
    let has = |terms: &[&str]| terms.iter().any(|term| words.contains(term));
    let general = has(&["primitive", "primitives"]);
    let mut commands = Vec::new();
    if has(&["import", "importing"]) {
        if has(&["glb"]) {
            commands.push("import_glb");
        }
        if has(&["native", "workspace", "workspaces", "sibling"]) || lower.contains("import_mesh") {
            commands.push("import_mesh");
        }
    }
    if general || has(&["rounded", "panel", "panels", "beveled", "bevelled", "prism"]) {
        commands.push("mold_panel");
        commands.push("extrude_polygon");
    }
    if general || has(&["box", "boxes", "cuboid", "block"]) {
        commands.push("object_create_box");
    }
    if general || has(&["cylinder", "cylinders", "cylindrical", "dial", "knob", "knobs", "cone", "lathe", "revolve", "revolved", "rotational"]) {
        commands.push("revolve");
    }
    if general || has(&["pipe", "tube", "cable", "hose", "wire"]) {
        commands.push("sweep");
    }
    if has(&["linear", "gamma", "srgb"]) || lower.contains("color space") || lower.contains("colour space") {
        commands.push("vertex_color_space");
    }
    if !has(&["material", "texture", "shader", "clear", "query", "shade"]) && has(&["paint", "painting", "color", "colour", "colors", "colours", "colored", "coloured"]) {
        commands.push("vertex_color_set");
    }
    commands
}

pub fn signature(tool: &Value) -> Value {
    let schema = &tool["inputSchema"];
    let params: Vec<_> = schema["properties"].as_object().into_iter().flat_map(|p| p.keys()).collect();
    let mut entry = json!({"parameters":params});
    let actions = &schema["properties"]["action"]["enum"];
    if actions.is_array() && schema["allOf"].is_array() {
        entry["actions"] = actions.clone();
        entry["lookup"] = json!("Use name and action for that variant");
    } else if let Some(description) = tool["description"].as_str() {
        let first = description.lines().next().unwrap_or_default();
        if first.len() <= 240 {
            entry["usage"] = json!(first);
        }
    }
    if let Some(required) = schema.get("required") {
        entry["required"] = required.clone();
    }
    entry
}
