//! Public modeling vocabulary. Native commands remain the execution and replay format.
use crate::{Document, Mesh, command_catalog};
use serde_json::{Value, json};

struct Family {
    name: &'static str,
    description: &'static str,
    routes: &'static [(&'static str, &'static str)],
}

const FAMILIES: &[Family] = &[
    Family {
        name: "deform",
        description: "Move existing vertices while keeping connectivity. Choose local falloff, section, brush or profile.",
        routes: &[
            ("region", "shape_region"),
            ("section", "shape_section"),
            ("grab", "sculpt_grab"),
            ("stroke", "sculpt_stroke"),
            ("profile", "sculpt_profile"),
            ("offset", "radial_offset"),
            ("radial", "radial_profile"),
            ("taper", "taper"),
            ("stretch", "stretch_band"),
            ("pivot", "rake_opening"),
        ],
    },
    Family {
        name: "connect",
        description: "Create or join rows. Use strip with ID loops to share existing edges, loft for contours and loops for closed boundaries.",
        routes: &[
            ("strip", "quad_strip"),
            ("loft", "loft"),
            ("loops", "bridge_loops"),
            ("faces", "bridge_faces"),
            ("extend", "extend_boundary"),
        ],
    },
    Family {
        name: "fit",
        description: "Move vertices toward a clearance, guide, chain or frozen reference within a travel budget.",
        routes: &[
            ("clearance", "fit_surface"),
            ("guides", "fit_form_guides"),
            ("chain", "align_to_guide"),
            ("reference", "conform_surface"),
        ],
    },
    Family {
        name: "retopologize",
        description: "Replace connectivity in an existing disk. Start with preview for a guided patch. Inspect its apply request.",
        routes: &[
            ("preview", "preview_patch"),
            ("patch", "replace_patch"),
            ("reroute", "reroute_edge_flow"),
            ("triangulate", "retriangulate_region"),
        ],
    },
    Family {
        name: "refine",
        description: "Improve spacing, relax triangles, change diagonals or evaluate subdivision on a separate object.",
        routes: &[
            ("optimize", "optimize_surface"),
            ("relax", "relax_surface"),
            ("triangles", "improve_triangulation"),
            ("subdivide", "subdivision_surface"),
        ],
    },
];

fn family(name: &str) -> Option<&'static Family> {
    FAMILIES.iter().find(|f| f.name == name)
}

pub(crate) fn route(native: &str) -> Option<(&'static str, &'static str)> {
    for f in FAMILIES {
        if let Some(&(action, _)) = f.routes.iter().find(|(_, n)| *n == native) {
            return Some((f.name, action));
        }
    }
    None
}

fn publish(request: &mut Value) {
    if let Some((family, action)) = request["command"].as_str().and_then(route) {
        request["command"] = json!(family);
        request["action"] = json!(action);
    }
}

fn schema(native: &str) -> Value {
    let tool = command_catalog::native_tools()
        .iter()
        .find(|t| t["name"] == native)
        .expect("family route must be registered");
    let mut input = tool["inputSchema"].clone();
    let props = &mut input["properties"];
    props["revision"] = json!({"type":"integer"});
    props["response"] = json!({"enum":["compact","full"]});
    props["suggestions"] = json!({"type":"boolean"});
    if matches!(native, "taper" | "radial_offset" | "radial_profile") {
        props["object"] = json!({"type":"integer","description":"Optional guard. Every selected vertex must belong to this object."});
        props["axis"] = json!({"enum":["X","Y","Z"],"default":"Y"});
        if native == "radial_profile" {
            props["profile"] =
                json!({"anyOf":[{"type":"array"},{"type":"object","required":["taper"]}]});
        }
    }
    if matches!(native, "relax_surface" | "improve_triangulation") {
        props["silhouette_views"] = json!({"type":"array"});
    }
    if native != "preview_patch" {
        props["preview"] = json!({"type":"boolean","description":"Run on a copy. Return impact and a revision-guarded apply."});
    }
    if matches!(native, "loft" | "quad_strip" | "subdivision_surface") {
        props["mode"] = json!({"enum":["append","replace_region"]});
        props["region"] = json!({"type":"string"});
        props["uv"] = json!({"type":"object"});
    }
    if matches!(native, "relax_surface" | "stretch_band") {
        props["object"] = json!({"type":"integer"});
    }
    if matches!(native, "improve_triangulation" | "stretch_band") {
        props["objects"] = json!({"type":"array","items":{"type":"integer"}});
    }
    if matches!(
        native,
        "preview_patch" | "reroute_edge_flow" | "retriangulate_region"
    ) {
        props["region"] = json!({"type":"string"});
        props["face"] = json!({"type":"integer"});
        props["faces"] = command_catalog::native_tools()
            .iter()
            .find(|t| t["name"] == "preview_patch")
            .unwrap()["inputSchema"]["properties"]["faces"]
            .clone();
        if let Some(required) = input.get_mut("required").and_then(Value::as_array_mut) {
            required.retain(|v| v != "faces");
        }
    }
    if matches!(native, "taper" | "radial_offset" | "radial_profile") {
        input["required"] = if native == "radial_offset" {
            json!(["distance"])
        } else {
            json!(["profile"])
        };
    }
    if matches!(
        native,
        "preview_patch" | "reroute_edge_flow" | "replace_patch" | "retriangulate_region"
    ) {
        input["anyOf"] =
            json!([{"required":["faces"]},{"required":["face"]},{"required":["region"]}]);
    }
    input
}

pub(crate) fn tools() -> Vec<Value> {
    let mut tools: Vec<_> = command_catalog::native_tools()
        .iter()
        .filter(|t| route(t["name"].as_str().unwrap()).is_none())
        .cloned()
        .collect();
    for f in FAMILIES {
        let actions: Vec<_> = f.routes.iter().map(|(k, _)| *k).collect();
        let mut props = json!({"action":{"enum":actions}});
        let mut cases = Vec::new();
        for &(action, native) in f.routes {
            let mut branch = schema(native);
            branch["properties"]["action"] = json!({"const":action});
            branch["additionalProperties"] = json!(false);
            for (key, spec) in branch["properties"].as_object().unwrap() {
                if key == "action" {
                    continue;
                }
                if let Some(existing) = props.get(key) {
                    if existing != spec {
                        props[key] = json!({});
                    }
                } else {
                    props[key] = spec.clone();
                }
            }
            cases.push(json!({"if":{"properties":{"action":{"const":action}}},"then":branch}));
        }
        tools.push(command_catalog::tool(
            f.name,
            f.description,
            json!({"type":"object","properties":props,"required":["action"],"allOf":cases}),
        ));
    }
    tools.sort_unstable_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
    tools
}

pub(crate) fn guidance(commands: &[&str]) -> (Vec<String>, Vec<Value>) {
    let mut listed = Vec::new();
    let mut routes = Vec::new();
    for &command in commands {
        let mut request = json!({"command":command});
        publish(&mut request);
        let name = request["command"].as_str().unwrap().to_string();
        if !listed.contains(&name) {
            listed.push(name);
        }
        if request.get("action").is_some() {
            routes.push(request);
        }
    }
    (listed, routes)
}

pub(crate) fn explain(name: &str, action: Option<&str>) -> Result<Value, String> {
    let f = family(name).ok_or("expected deform, connect, fit, retopologize or refine")?;
    let mut actions = json!({});
    for &(key, native) in f.routes {
        if action.is_some_and(|a| a != key) {
            continue;
        }
        let t = command_catalog::native_tools()
            .iter()
            .find(|t| t["name"] == native)
            .unwrap();
        actions[key] = json!({"description":t["description"],"inputSchema":schema(native)});
    }
    if actions.as_object().unwrap().is_empty() {
        return Err(format!("unknown {name} action"));
    }
    Ok(json!({"family":name,"description":f.description,"actions":actions}))
}

fn impact(a: &Mesh, b: &Mesh) -> Value {
    let mut moved = 0;
    let mut max_move = 0_f64;
    for (id, &p) in &a.vertices {
        if let Some(&q) = b.vertices.get(id) {
            if p != q {
                moved += 1;
                max_move = max_move.max(crate::geometry::length(crate::geometry::sub(p, q)));
            }
        }
    }
    let added = b
        .faces
        .keys()
        .filter(|id| !a.faces.contains_key(id))
        .count();
    let removed = a
        .faces
        .keys()
        .filter(|id| !b.faces.contains_key(id))
        .count();
    let rewired = a
        .faces
        .iter()
        .filter(|(id, row)| b.faces.get(id).is_some_and(|new| new != *row))
        .count();
    json!({"faces_before":a.faces.len(),"faces_after":b.faces.len(),"faces_added":added,"faces_removed":removed,"faces_rewired":rewired,"vertices_added":b.vertices.keys().filter(|id|!a.vertices.contains_key(id)).count(),"vertices_removed":a.vertices.keys().filter(|id|!b.vertices.contains_key(id)).count(),"vertices_moved":moved,"max_move":max_move,"connectivity_changed":added+removed+rewired>0})
}

pub(crate) fn is_family(request: &Value) -> bool {
    request["command"].as_str().and_then(family).is_some()
}

pub(crate) fn execute(doc: &mut Document, mut request: Value) -> Result<Value, String> {
    let f = family(request["command"].as_str().unwrap()).unwrap();
    let key = request["action"].as_str();
    let &(_, native) = f
        .routes
        .iter()
        .find(|(action, _)| Some(*action) == key)
        .ok_or_else(|| {
            format!(
                "{} requires action from {:?}",
                f.name,
                f.routes.iter().map(|v| v.0).collect::<Vec<_>>()
            )
        })?;
    if matches!(native, "taper" | "radial_offset" | "radial_profile")
        && let Some(value) = request.get("object")
    {
        let object = value
            .as_u64()
            .and_then(|id| doc.mesh.objects.get(&id))
            .ok_or("unknown selection object")?;
        if !doc.mesh.selection.is_subset(&object.vertices) {
            return Err("selection extends outside the requested object".into());
        }
    }
    let spec = schema(native);
    let props = spec["properties"].as_object().unwrap();
    for field in request.as_object().unwrap().keys() {
        if !matches!(
            field.as_str(),
            "command" | "action" | "response" | "cli_request_id" | "suggestions"
        ) && !props.contains_key(field)
        {
            return Err(format!(
                "{} {} does not accept {field}",
                f.name,
                key.unwrap()
            ));
        }
    }
    if request
        .get("revision")
        .is_some_and(|r| r.as_u64() != Some(doc.revision))
    {
        return Err("stale document revision".into());
    }
    if f.name == "retopologize"
        && !["faces", "face", "region"]
            .iter()
            .any(|k| request.get(k).is_some())
    {
        return Err("retopologize requires explicit face, faces or region".into());
    }
    if let Some(keys) = spec["required"].as_array() {
        for k in keys.iter().filter_map(Value::as_str) {
            if request.get(k).is_none() {
                return Err(format!("{} {} requires {k}", f.name, key.unwrap()));
            }
        }
    }
    let preview = request
        .as_object_mut()
        .unwrap()
        .remove("preview")
        .map_or(Ok(false), |v| v.as_bool().ok_or("preview must be boolean"))?;
    if doc.mesh.defer_validation && (preview || native == "preview_patch") {
        return Err(
            "preview a family outside a transaction or preview the transaction itself".into(),
        );
    }
    request.as_object_mut().unwrap().remove("action");
    request["command"] = json!(native);
    if native == "preview_patch" {
        let mut result = doc.execute(request)?;
        if let Some(apply) = result.get_mut("apply") {
            publish(apply);
            let mut scratch = Document {
                mesh: doc.mesh.clone(),
                revision: doc.revision,
                ..Document::empty()
            };
            scratch.execute(apply.clone())?;
            result["impact"] = impact(&doc.mesh, &scratch.mesh);
        }
        return Ok(result);
    }
    if !preview {
        return doc.execute(request);
    }
    let mut scratch = Document {
        mesh: doc.mesh.clone(),
        revision: doc.revision,
        views: doc.views.clone(),
        next_view: doc.next_view,
        ..Document::empty()
    };
    let result = scratch.execute(request.clone())?;
    publish(&mut request);
    request["revision"] = json!(doc.revision);
    Ok(
        json!({"revision":doc.revision,"operation":result["operation"],"impact":impact(&doc.mesh,&scratch.mesh),"apply":request}),
    )
}
