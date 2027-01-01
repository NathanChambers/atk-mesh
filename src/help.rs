use serde_json::{Value, json};
use std::collections::BTreeMap;

pub(super) const COMMAND: &str = "help";

pub(super) fn tool() -> Value {
    crate::command_catalog::tool(
        COMMAND,
        "Start with one intent including shape, finish and command names. For original manufactured assets add brief:true. Reuse signatures and request only missing details.",
        json!({
            "type":"object",
            "properties":{
                "family":{"type":"string","description":"A command family (deform, connect, fit, retopologize, refine) or a standalone editor command without an action."},
                "action":{"type":"string"},
                "brief":{"type":"boolean","description":"With intent, include the compact construction and review procedure for an original hard-surface asset."},
                "object":{"type":"integer","description":"Scope intent to a saved mesh object."},
                "region":{"enum":["selection"],"description":"Use the current vertex selection."},
                "faces":{"type":"array","items":{"type":"integer"},"minItems":1},
                "vertices":{"type":"array","items":{"type":"integer"},"minItems":1},
                "intent":{"type":"string","description":"Modeling outcome or technique, e.g. attach folded ears to a head"},"all":{"type":"boolean"},"limit":{"type":"integer"},"offset":{"type":"integer"},"topic":{"type":"string"}}
        }),
    )
}

fn topics() -> BTreeMap<String, (&'static str, &'static str)> {
    let mut topics = BTreeMap::from([
        ("assembly-brief".into(), ("Original manufactured assets", include_str!("../docs/assembly-brief.md"))),
        ("assembly-review".into(), ("Manufactured asset review", include_str!("../docs/assembly-review.md"))),
        ("material-workflow".into(), ("Materials and project styles", include_str!("../docs/material-workflow.md"))),
        (
            "skill".into(),
            ("Mesh quick start", crate::techniques::QUICK_START),
        ),
        (
            "edge-networks".into(),
            ("Shared edge networks", include_str!("../docs/edge-networks.md")),
        ),
        (
            "anatomical-edge-flow".into(),
            ("Anatomical edge flow", include_str!("../docs/anatomical-edge-flow.md")),
        ),
        (
            "hard-surface-modeling".into(),
            ("Hard-surface modeling", include_str!("../docs/hard-surface-modeling.md")),
        ),
        (
            "motion-authoring".into(),
            ("Motion authoring", include_str!("../docs/motion.md")),
        ),
        (
            "workflow".into(),
            ("Modeling workflow", include_str!("../docs/workflow.md")),
        ),
        (
            "project-integration".into(),
            (
                "Project integration",
                include_str!("../docs/project-integration.md"),
            ),
        ),
    ]);
    let reference = include_str!("../docs/command-reference.md");
    let mut headings = Vec::new();
    let mut offset = 0;
    for line in reference.split_inclusive('\n') {
        let heading = line
            .strip_prefix("## ")
            .or_else(|| line.strip_prefix("### "));
        if let Some(title) = heading {
            headings.push((offset, offset + line.len(), title.trim()));
        }
        offset += line.len();
    }
    for (index, (_, start, title)) in headings.iter().enumerate() {
        let end = headings
            .get(index + 1)
            .map_or(reference.len(), |heading| heading.0);
        let mut words = Vec::new();
        for word in title.split_whitespace() {
            let word = word.trim_matches(|character: char| !character.is_alphanumeric());
            words.push(word.to_ascii_lowercase());
        }
        let key = words.join("-");
        topics.insert(key, (*title, reference[*start..end].trim()));
    }
    topics
}

pub(super) fn execute(request: &Value, mesh: &crate::Mesh, revision: u64) -> Result<Value, String> {
    if request.get("brief").is_some() && request.get("intent").is_none() {
        return Err("brief requires intent".into());
    }
    if request.get("family").is_some() {
        return crate::families::contextual_help(mesh, request, revision);
    }
    if ["object", "region", "faces", "vertices"].iter().any(|key| request.get(key).is_some()) {
        return crate::techniques::regional(mesh, request, revision);
    }
    if request.get("intent").is_some() {
        return crate::techniques::search(request);
    }
    let Some(topic) = request.get("topic") else {
        let all = request
            .get("all")
            .map(|value| value.as_bool().ok_or("all must be a boolean"))
            .transpose()?;
        if all == Some(true) {
            let titles: BTreeMap<_, _> = topics()
                .into_iter()
                .map(|(key, (title, _))| (key, title))
                .collect();
            return Ok(json!({"topics":titles}));
        }

        return Ok(json!({
            "start":{"command":"help","topic":"workflow"},
            "parameters":{"command":"help","topic":"action-parameters"},
            "family_help":{"command":"help","family":"retopologize","action":"preview"},
            "tasks":{
                "select_geometry":["visual-picking","image-lasso-and-opening-rake"],
                "get_started":["minimal-example","physical-construction","project-integration"],
                "model_geometry":["reference-preparation","workflow","form-guides","joint-guides","semantic-form-guide-markings","editable-solids-and-subdivision","command-api","batch-commands"],
                "finish_or_revise":["critical-review","silhouette-and-finish-pass","saved-reference-reviews","reference-alignment"],
                "model_characters":["character-construction","character-proportions","anatomical-edge-flow","body-anatomical-edge-flow","joint-deformation-topology","hands-and-feet","loft-topology","edge-networks","critical-review","form-guides","build-and-revise-an-eyelid-strip","layered-character-geometry","modular-equipment-import","boundary-preserving-patch-edits","saved-reference-reviews"],
                "sculpt_geometry":["local-sculpting","bounded-surface-cleanup"],
                "inspect_and_review":["visual-picking","workspace-resources","capture-cameras","validation-render-modes","saved-reference-reviews"],
                "plan_repeated_parts":["linked-mesh-instances"],
            "model_hard_surfaces":["hard-surface-modeling","modelling-intent","primary-form-blockout","construction-and-feature-importance","reference-modelling-workflow","vehicle-body-surfacing","loft-topology","linked-panel-controls","fitted-assemblies","linked-mesh-instances","silhouette-and-finish-pass","critical-review"],
                "repair_local_geometry":["boundary-preserving-patch-edits","repair-transactions"],
                "check_moving_parts":["junction-review","independent-defect-diagnostics"],
                "edit_materials":["uv-editing-and-vertex-painting","layered-textures-and-material-previews"],
                "rig_and_animate":["motion-authoring","rigging-and-animation"],
                "import_assets":["modular-equipment-import","importing-glb-geometry"],
                "export_assets":["export","export-verification"],
                "report_cli_feedback":["cli-feedback"]
            },
            "find_techniques":{"command":"help","intent":"connect a folded ear to the skull"},
            "read_topic":{"command":"help","topic":"minimal-example"},
            "all_topics":{"command":"help","all":true},
            "pagination":"Continue with next_offset until null."
        }));
    };
    let topic = topic
        .as_str()
        .ok_or("topic must be a string")?;
    let topic = match topic {
        "sculpt" => "local-sculpting",
        "capture" => "capture-cameras",
        "pick" | "selection" | "select" | "lasso" => "visual-picking",
        _ => topic,
    };
    let topics = topics();
    let (title, text) = topics
        .get(topic)
        .ok_or("unknown help topic; use help with all:true to list topics")?;
    let (offset, limit) = crate::responses::page(request)?;
    let lines: Vec<_> = text.lines().collect();
    let page: Vec<_> = lines.iter().skip(offset).take(limit).copied().collect();
    let next = offset.saturating_add(limit);
    Ok(
        json!({"topic":topic,"title":title,"text":page.join("\n"),"total":lines.len(),"offset":offset,"next_offset":if next < lines.len() {Some(next)} else {None}}),
    )
}
