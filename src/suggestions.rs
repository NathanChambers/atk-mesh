use crate::geometry::{add, length, mul, sub};
use serde_json::{Value, json};
use std::collections::BTreeSet;

type Point = [f64; 3];
type Suggestion = (&'static str, Value);

fn technique(intent: &str, reason: String) -> Value {
    json!({"reason":reason,"request":{"command":"help","intent":intent}})
}

pub(super) fn guides(mesh: &crate::Mesh) -> Option<Value> {
    let count = mesh.form_guides.len();
    if count < 2 {
        return None;
    }
    let open = mesh.form_guides.values().filter(|g| !g.closed).count();
    if open >= 4 {
        return Some(technique("Intersecting profiles", format!(
            "{open} open guides available. If four meet end to end, check a shared chart before committing rows."
        )));
    }
    Some(technique("Volume first", format!(
        "{count} guides available. Check their silhouette and depth together before choosing edge directions."
    )))
}

pub(super) fn preview(result: &Value) -> Option<Value> {
    let geometry = &result["geometry"];
    let sampling = &geometry["sampling"];
    if let Some(ratio) = sampling["current"]["spacing_ratio"].as_f64() {
        let rows = &sampling["current"]["rows"];
        let columns = &sampling["current"]["columns"];
        if ratio >= 2.0 {
            return Some(technique("Density transition", format!(
                "Mean spacing differs by {ratio:.1}x across {rows} by {columns} spans. Compare the suggested layout. For local detail, consider a density change away from the bend."
            )));
        }
        if sampling["face_budget"].as_u64()? >= 128 {
            return Some(technique("Intersecting profiles", format!(
                "This grid commits {rows} by {columns} spans. If local cuts would cross unrelated forms, test a shared chart on a sparse study first."
            )));
        }
    }
    let aspect = geometry["after"]["aspect_p95"].as_f64()?;
    if aspect >= 4.0 {
        return Some(technique("Surface refinement", format!(
            "Affected faces reach {aspect:.1} aspect at the 95th percentile. Inspect the worst face and nearby curvature before smoothing."
        )));
    }
    None
}

fn bounds(value: &Value) -> Option<[Point; 2]> {
    Some([
        crate::vector(&value["min"]).ok()?,
        crate::vector(&value["max"]).ok()?,
    ])
}

fn section(id: u64, neighbor: u64, origin: Point, span: Point, reason: &str) -> Suggestion {
    // Cut across the narrow dimension rather than looking down it.
    let mut axes = [0, 1, 2];
    axes.sort_by(|a, b| span[*a].total_cmp(&span[*b]));
    let basis =
        |axis: usize| -> Point { std::array::from_fn(|i| if i == axis { 1.0 } else { 0.0 }) };
    let mut request = json!({"command":"inspect_section","object":id,"origin":origin,
        "normal":basis(axes[2]),"width_axis":basis(axes[1]),"probe":0,"svg":true,"response":"full"});
    if neighbor != id {
        request["neighbors"] = json!([neighbor]);
    }
    ("section", json!({"reason":reason,"request":request}))
}

pub(crate) fn joint(topology: &Value, object: u64) -> Option<Value> {
    let parts = topology["components"].as_array()?;
    // Bound work even for very large assemblies. Prefer recently added components.
    let candidates: Vec<_> = parts
        .iter()
        .rev()
        .take(32)
        .filter_map(|part| {
            let id = part["object"].as_u64()?;
            let [lo, hi] = bounds(&part["bounds"])?;
            (part["face_count"].as_u64()? > 0).then_some((id, lo, hi))
        })
        .collect();
    for (i, &(id, a, b)) in candidates.iter().enumerate() {
        if id != object {
            continue;
        }
        for (j, &(other, c, d)) in candidates.iter().enumerate() {
            if i == j {
                continue;
            }
            let lo = std::array::from_fn(|i| a[i].max(c[i]));
            let hi = std::array::from_fn(|i| b[i].min(d[i]));
            let span = sub(hi, lo);
            if span.iter().any(|x| *x < 0.) || length(span) == 0. {
                continue;
            }
            let center = add(lo, mul(span, 0.5));
            return Some(section(id, other, center, span, "Separate parts have overlapping bounds. If the fit matters, a section can reveal a gap or overlap. Bounds alone do not establish contact.").1);
        }
    }
    None
}

pub(super) fn for_result(
    mesh: &crate::Mesh,
    request: &Value,
    result: &Value,
    seen: &BTreeSet<&'static str>,
) -> Option<Suggestion> {
    match request["command"].as_str()? {
        "inspect_region" if !seen.contains("section") => {
            if result["topology"]["disconnected_components"].as_u64()? < 2 {
                return None;
            }
            let id = result["object"]["id"].as_u64()?;
            let [lo, hi] = bounds(&result["bounds"])?;
            let span = sub(hi, lo);
            Some(section(
                id,
                id,
                add(lo, mul(span, 0.5)),
                span,
                "This region spans disconnected pieces. A section through its center can show how they meet.",
            ))
        }
        "inspect_defects" if !seen.contains("local") => {
            let hit = result["items"]
                .as_array()?
                .iter()
                .find(|item| item["intentional"] != true && item["location"].is_array())?;
            let center = crate::vector(&hit["location"]).ok()?;
            let face = hit["faces"].get(0)?.as_u64()?;
            let vertices = mesh.faces.get(&face)?;
            let radius = vertices
                .iter()
                .map(|v| length(sub(mesh.vertices[v], center)))
                .fold(0.0, f64::max);
            if radius <= 0. {
                return None;
            }
            Some((
                "local",
                json!({"reason":"Inspect nearby faces and bends at this reported contact before deciding whether to change the joint.",
                "request":{"command":"query_neighborhood","center":center,"radius":radius,"limit":12}}),
            ))
        }
        "help"
            if request["topic"] == "silhouette-and-finish-pass"
                && !seen.contains("construction") =>
        {
            Some((
                "construction",
                json!({"reason":"If a contour could be a seam, fold or reflection, consider what supports it and what continues behind it. Search by relationship when useful.",
                "request":{"command":"help","topic":"physical-construction"}}),
            ))
        }
        _ => None,
    }
}

const DENSE_CAGE: usize = 4096;

fn subject(description: &str) -> Option<(&'static str, &'static str)> {
    let words = crate::techniques::words(description);
    let has = |terms: &[&str]| terms.iter().any(|term| words.contains(*term));
    let anatomy = has(&["human", "humanoid", "character", "creature", "person", "woman", "man", "anatomical"]);
    let feature = has(&["face", "head"]) && anatomy;

    if (feature || has(&["portrait", "bust", "facial"])) && !has(&["body", "torso", "limbs"]) {
        return Some(("anatomical-edge-flow", "Start with a sparse lid and lip joined through the cheek. Use the surface_add flow example, then check the edge directions and shaded profile before extending the skull."));
    }

    if anatomy && has(&["body", "torso", "limbs", "character", "figure"]) {
        return Some(("character-construction", "Establish proportions and test shared bands at a shoulder or hip before repeating detail."));
    }

    if has(&["garment", "jacket", "clothing", "cloak", "shirt", "trousers"]) {
        return Some(("physical-construction", "Establish the drape, supporting contacts and thickness of one opening before repeating folds."));
    }

    if has(&["vehicle", "truck", "helicopter", "car", "aircraft", "forklift", "furniture", "chair", "desk", "manufactured"]) {
        return Some(("construction-and-feature-importance", "Resolve changing cross-sections and one visible junction in the assembled silhouette before surface detail."));
    }

    None
}

pub(super) fn brief(description: &str, seen: &mut BTreeSet<&'static str>) -> Option<Value> {
    let (topic, reason) = subject(description)?;
    if !seen.insert(topic) {
        return None;
    }

    Some(json!({"reason":reason,"request":{"command":"help","topic":topic}}))
}

/// Session-local command evidence. No geometry scan or persistent project state.
#[derive(Default)]
pub struct Construction {
    automatic_builds: usize,
    anatomical_parts: usize,
    facial_solids: usize,
    explicit_faces: usize,
    named_face: bool,
    automatic_face: bool,
    automatic_body: bool,
    inspected: bool,
    lofts: usize,
    solids: usize,
    refined: bool,
    mapped: bool,
}

impl Construction {
    pub fn observe(&mut self, request: &Value) -> bool {
        if request["suggestions"] == false {
            return false;
        }
        match request["command"].as_str() {
            Some("transaction") => {
                if request["commit"] != true {
                    return false;
                }
                let mut changed = false;
                for step in request["commands"].as_array().into_iter().flatten() {
                    changed |= self.observe(step);
                }
                return changed;
            }
            Some("inspect_loop" | "inspect_edge_flow" | "inspect_patch") => {
                self.inspected = true;
                return false;
            }
            Some("build_structure") => {
                let options = &request["options"];
                if options["network"].is_object() || options["seed"].is_object() {
                    return false;
                }
                self.automatic_builds += 1;
            }
            Some("surface_add") => {
                if let Some(polygons) = request["polygons"].as_array() {
                    self.explicit_faces += polygons.len();
                }
            }
            Some("loft") => self.lofts += 1,
            Some("object_create_box" | "extrude_polygon" | "revolve") => self.solids += 1,
            Some("move_vertices" | "sculpt_stroke" | "sculpt_profile" | "shape_region" | "sculpt_grab") => self.refined = true,
            Some("material_import" | "texture_define" | "texture_import") => self.mapped = true,
            _ => return false,
        }
        let name = request["name"].as_str().unwrap_or_default().to_ascii_lowercase();
        for word in name.split(|c: char| !c.is_ascii_alphabetic()) {
            match word {
                "head" | "face" | "nose" | "jaw" | "cheek" | "lips" | "mouth" | "brow" => {
                    self.named_face = true;
                    if matches!(request["command"].as_str(), Some("build_structure" | "revolve" | "object_create_box" | "extrude_polygon")) {
                        self.facial_solids += 1;
                        self.automatic_face |= request["command"] == "build_structure";
                    }
                }
                "torso" | "pelvis" | "arm" | "leg" | "hand" | "foot" | "thigh" | "shoulder" | "character" => {
                    self.automatic_body |= request["command"] == "build_structure";
                }
                _ => continue,
            }
            self.anatomical_parts += 1;
            break;
        }
        true
    }

    pub fn suggest(&self, result: &mut Value, seen: &mut BTreeSet<&'static str>) {
        let faces = result["counts"]["faces"].as_u64().unwrap_or(0) as usize;
        self.advise(result, seen, None, faces);
    }

    pub fn suggest_for_document(&self, result: &mut Value, seen: &mut BTreeSet<&'static str>, intent: Option<&str>, document: &crate::Document) {
        self.advise(result, seen, intent, document.mesh.faces.len());
    }

    fn advise(&self, result: &mut Value, seen: &mut BTreeSet<&'static str>, intent: Option<&str>, faces: usize) {
        if !result.is_object() {
            return;
        }

        let section = result["suggestion"]["request"]["command"] == "inspect_section";
        if result.get("suggestion").is_some() && !section {
            return;
        }

        if !self.inspected && faces >= DENSE_CAGE && self.explicit_faces >= DENSE_CAGE && seen.insert("cage-density") {
            let topic = intent.and_then(subject).map(|(topic, _)| topic);
            let (topic, check) = match topic {
                Some("anatomical-edge-flow") => ("anatomical-edge-flow", "Trace lid and lip loops across the cheek. If rows cross the features, rebuild that patch with sparse surface_add flow before adding detail."),
                Some("character-construction") => ("character-construction", "Check joint loops and concentrate density around bends."),
                None if self.named_face && intent.is_none() => ("anatomical-edge-flow", "Check lid and lip loops across the cheek before adding detail."),
                _ => ("edge-networks", "Check whether detail rows run across unrelated surfaces. Use local bands or a density transition where needed."),
            };
            let reason = format!("{faces} faces in the mesh, {} explicit polygons supplied before a loop or patch check. {check}", self.explicit_faces);
            if section {
                seen.remove("section");
            }
            result["suggestion"] = json!({"reason":reason,"request":{"command":"help","topic":topic}});
            return;
        }

        if section {
            return;
        }

        let advice = if self.automatic_face && seen.insert("face-flow") {
            Some(("anatomical-edge-flow", "Check the face before extending the skull. Automatic surface cells do not follow the orbital and muzzle loops. Test a shared cheek in surface_add flow."))
        } else if self.facial_solids >= 2 && seen.insert("face-flow") {
            Some(("anatomical-edge-flow", "Several facial solids were built. Trace the lid and lip loops through the cheek before adding separate detail."))
        } else if self.automatic_body && seen.insert("body-flow") {
            Some(("body-anatomical-edge-flow", "Automatic surface cells follow a grid. For a deforming character use this volume as a guide and test shared shoulder and hip bands before adding density."))
        } else if self.automatic_builds >= 2 && seen.insert("cell-layout") {
            Some(("edge-networks", "Repeated automatic surface builds sample each volume separately. For a continuous skin check the join and consider shared boundary paths."))
        } else if self.anatomical_parts > 0 && !self.inspected && faces >= DENSE_CAGE && seen.insert("cage-density") {
            Some(("character-construction", "The mesh already has thousands of faces. Check a sparse joint or cheek study before adding detail."))
        } else if self.anatomical_parts >= 3 && !self.inspected && seen.insert("check-joints") {
            Some(("joint-deformation-topology", "Several anatomical regions were built without a recorded loop or patch check. Inspect shared edges at a bend before detailing or subdividing."))
        } else {
            None
        };
        if let Some((topic, reason)) = advice {
            result["suggestion"] = json!({"reason":reason,"request":{"command":"help","topic":topic}});
            return;
        }

        let (reason, intent) = if self.lofts >= 6 && !self.refined && seen.insert("lofts") {
            ("Several lofts share a construction method. Where the silhouette needs asymmetry or folds, try refining the saved surface locally.", "surface refinement")
        } else if self.solids >= 8 && seen.insert("contact") {
            ("Several solids were built. If they meet, check which edges should compress, join or remain separate.", "layered contact")
        } else if self.lofts + self.solids >= 12 && !self.mapped && seen.insert("finish") {
            ("No detailed texture inputs seen in this run. If close views matter, consider texture scale and reflectance.", "material variation")
        } else {
            return;
        };
        result["suggestion"] = json!({"reason":reason,"request":{"command":"help","intent":intent}});
    }
}
