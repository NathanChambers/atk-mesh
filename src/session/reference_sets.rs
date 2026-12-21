use super::{Session, inspection_views};
use serde_json::{Map, Value, json};

pub(super) fn page(report: &Value, event: usize) -> String {
    let mut rows = Vec::new();
    for (index, entry) in report["fixed_views"].as_array().unwrap().iter().enumerate() {
        let ordinal = index + 1;
        for prefix in ["view", "overlay", "comparison"] {
            let key = format!("{prefix}_{ordinal}");
            if let Some(frame) = report["views"].get(&key) {
                rows.push(json!({"key":key,"name":entry["name"],"variant":entry["variant"],"residuals":frame["residuals"]}));
            }
        }
    }
    let data = json!({"event":event,"previous":report["comparison"]["event"],"revision":report["revision"],"rows":rows,"coverage":report["coverage"],
        "complete":report["defects"]["complete"],"findings":report["defects"]["total"]});
    include_str!("reference_review.html")
        .replace("__REVIEW__", &data.to_string().replace('<', "\\u003c"))
}

pub(super) fn residuals(
    alignment: &Value,
    names: Option<&Value>,
    uncertainty: Option<&Value>,
) -> Result<Value, String> {
    let threshold = uncertainty.map_or(Ok(3.0), |v| {
        v.as_f64()
            .filter(|x| *x > 0.0)
            .ok_or("uncertainty_px must be positive")
    })?;
    let mut groups = json!({});
    for (key, used) in [("fit", true), ("check", false)] {
        let mut errors = Vec::new();
        let mut flagged = Vec::new();
        let mut unavailable = Vec::new();
        for item in alignment["landmarks"]
            .as_array()
            .ok_or("missing landmark report")?
        {
            let in_fit =
                names.is_none_or(|list| list.as_array().is_some_and(|a| a.contains(&item["name"])));
            if in_fit != used {
                continue;
            }
            if let Some(error) = item["error_pixels"].as_f64() {
                errors.push(error * error);
                if error > threshold {
                    flagged.push(&item["name"]);
                }
            } else {
                unavailable.push(&item["name"]);
            }
        }
        let rms =
            (!errors.is_empty()).then(|| (errors.iter().sum::<f64>() / errors.len() as f64).sqrt());
        groups[key] = json!({"count":errors.len(),"rms_px":rms,"above_tolerance":flagged,"unavailable":unavailable});
    }
    groups["uncertainty_px"] = json!(threshold);
    Ok(groups)
}

fn rectangles(value: &Value) -> Result<Vec<[usize; 4]>, String> {
    let masks: Vec<[usize; 4]> = serde_json::from_value(value.clone())
        .map_err(|_| "masks require source-pixel rectangles")?;
    if masks.len() > 32 {
        return Err("at most 32 masked rectangles per view".into());
    }
    Ok(masks)
}

pub(super) fn mask_landmarks(resource: &mut Value, value: &Value) -> Result<(), String> {
    let masks = rectangles(value)?;
    let marks = crate::alignment::landmarks(resource)?;
    let kept: Vec<_> = marks
        .iter()
        .filter(|mark| {
            let [x, y] = mark.pixel;
            !masks
                .iter()
                .any(|&[l, t, r, b]| x >= l as f64 && x < r as f64 && y >= t as f64 && y < b as f64)
        })
        .collect();
    let contours: Vec<_> = crate::alignment::contours(resource)?
        .into_iter()
        .filter(|c| {
            c.landmarks
                .iter()
                .all(|name| kept.iter().any(|k| k.name == *name))
        })
        .collect();
    resource["landmarks"] = json!(kept);
    resource["contours"] = json!(contours);
    Ok(())
}

impl Session {
    pub(super) fn measure_scale(&self, preset: &Value) -> Result<Option<Value>, String> {
        let Some(spec) = preset.get("calibration") else {
            return Ok(None);
        };
        let factor = match spec["units"].as_str() {
            Some("m") => 1.,
            Some("cm") => 100.,
            Some("mm") => 1000.,
            Some("in") => 1. / 0.0254,
            _ => return Err("calibration units must be m, cm, mm or in".into()),
        };
        let mesh = &self.document.mesh;
        let point = |value: &Value| {
            let name = value.as_str().ok_or("expected a mesh landmark name")?;
            mesh.landmarks
                .get(name)
                .and_then(|mark| mark.position(mesh))
                .ok_or_else(|| format!("missing or stale scale landmark {name}"))
        };
        let mut result = spec.clone();
        result["datum_m"] = json!(point(&spec["datum"])?);
        if let Some(variant) = spec.get("variant") {
            if !variant
                .as_str()
                .is_some_and(|name| !name.is_empty() && name.len() <= 120)
            {
                return Err("calibration variant must be a short label".into());
            }
            for view in preset["views"].as_array().into_iter().flatten() {
                if view.get("variant").is_some_and(|v| v != variant)
                    && view["masks"].as_array().is_none_or(Vec::is_empty)
                {
                    return Err(
                        "mask incompatible reference regions or use a matching variant".into(),
                    );
                }
            }
        }
        let distances = result["distances"]
            .as_array_mut()
            .filter(|items| items.len() <= 64)
            .ok_or("provide at most 64 calibration distances")?;
        for test in distances {
            let a = point(&test["from"])?;
            let b = point(&test["to"])?;
            let target = test["target"]
                .as_f64()
                .filter(|x| *x > 0.)
                .ok_or("positive target required")?;
            let tolerance = test["tolerance"]
                .as_f64()
                .filter(|x| *x >= 0.)
                .ok_or("nonnegative tolerance required")?;
            let length = crate::geometry::length(crate::geometry::sub(a, b)) * factor;
            test["measured"] = json!(length);
            test["passes"] = json!((length - target).abs() <= tolerance);
        }
        Ok(Some(result))
    }

    pub(super) fn freeze_references(&self, views: &Value) -> Result<Value, String> {
        let mut entries = views.clone();
        for entry in entries
            .as_array_mut()
            .filter(|views| (1..=12).contains(&views.len()))
            .ok_or("provide 1..12 views")?
        {
            if let Some(id) = entry.get("reference") {
                if entry.get("view").is_none() {
                    let context = self.reference_context(&json!({"reference":id}))?;
                    entry["view"] = context.view;
                }
            } else if ["masks", "fit_names", "crop", "uncertainty_px", "variant"]
                .iter()
                .any(|key| entry.get(key).is_some())
            {
                return Err("source annotations require a reference".into());
            }
        }
        let mut frozen = inspection_views::freeze(&entries, &self.document.mesh)?;
        for (entry, locked) in entries
            .as_array()
            .unwrap()
            .iter()
            .zip(frozen.as_array_mut().unwrap())
        {
            let Some(id) = entry.get("reference") else {
                continue;
            };
            let mut request = locked["view"].clone();
            request["command"] = json!("compare_reference");
            request["reference"] = id.clone();
            if let Some(crop) = entry.get("crop") {
                request["crop"] = crop.clone();
            }
            let context = self.reference_context(&request)?;
            locked["reference"] = id.clone();
            locked["crop"] = json!(context.frame.crop);
            locked["reference_hash"] = context.resource["content_hash"].clone();
            if let Some(value) = entry.get("masks") {
                let [width, height] = crate::comparison::dimensions(&context.bytes)?;
                for [left, top, right, bottom] in rectangles(value)? {
                    if left >= right || top >= bottom || right > width || bottom > height {
                        return Err("mask is outside the reference image".into());
                    }
                }
                locked["masks"] = value.clone();
            }
            locked["alignment_version"] =
                json!(context.resource["alignment_version"].as_u64().unwrap_or(0));
            if let Some(variant) = entry.get("variant") {
                if !variant
                    .as_str()
                    .is_some_and(|s| !s.is_empty() && s.len() <= 120)
                {
                    return Err("variant must be a short label".into());
                }
                locked["variant"] = variant.clone();
            }
            if let Some(names) = entry.get("fit_names") {
                let marks = crate::alignment::landmarks(&context.resource)?;
                for name in names.as_array().ok_or("fit_names must be an array")? {
                    if !marks.iter().any(|mark| name == &mark.name) {
                        return Err(format!("unknown fit landmark {name}"));
                    }
                }
            }
            for key in ["fit_names", "uncertainty_px"] {
                if let Some(value) = entry.get(key) {
                    locked[key] = value.clone();
                }
            }
            let alignment = crate::alignment::project(
                &self.document.mesh,
                &context.resource,
                &context.camera,
                &context.frame,
                self.document.revision(),
            )?;
            residuals(
                &alignment,
                entry.get("fit_names"),
                entry.get("uncertainty_px"),
            )?;
        }
        Ok(frozen)
    }

    pub(super) fn check_references(&self, views: &Value) -> Result<(), String> {
        for entry in views.as_array().ok_or("invalid saved views")? {
            if entry.get("reference").is_none() {
                continue;
            }
            let context = self.reference_context(entry)?;
            if context.resource["content_hash"] != entry["reference_hash"] {
                return Err("reference changed; explicitly update the preset".into());
            }
            for point in crate::alignment::landmarks(&context.resource)? {
                crate::alignment::vertices(&self.document.mesh, &point)?;
            }
        }
        Ok(())
    }

    pub(super) fn compare_views(
        &mut self,
        cameras: &Value,
        preset: &Value,
        frames: &mut Map<String, Value>,
        scoped: bool,
    ) -> Result<(), String> {
        for (index, entry) in cameras
            .as_array()
            .ok_or("invalid saved views")?
            .iter()
            .enumerate()
        {
            let Some(id) = entry.get("reference") else {
                continue;
            };
            let mut request = entry["view"].clone();
            request["command"] = json!("compare_reference");
            request["reference"] = id.clone();
            request["alignment_version"] = entry["alignment_version"].clone();
            request["crop"] = entry["crop"].clone();
            request["layout"] = json!("overlay");
            if let Some(masks) = entry.get("masks") {
                request["masks"] = masks.clone();
            }
            let filters = entry.get("visibility").unwrap_or(&preset["visibility"]);
            if let Some(filters) = filters.as_object() {
                for (key, value) in filters {
                    request[key] = value.clone();
                }
            }
            let ordinal = index + 1;
            let (source, silhouette, settings, alignment) = self.reference_render(&request)?;
            let draw_overlay = || crate::comparison::compose(&source, &silhouette, &settings, &alignment);
            let mut overlay = if scoped {
                draw_overlay()?
            } else {
                request["layout"] = json!("side_by_side");
                let capture = &frames[&format!("view_{ordinal}")];
                let sheet = || crate::comparison::compose(&source, capture, &request, &alignment);
                let pixels = capture["width"].as_u64().unwrap_or(0).saturating_mul(capture["height"].as_u64().unwrap_or(0));
                let (overlay, comparison) = if pixels > 2_000_000 {
                    (draw_overlay()?, sheet()?)
                } else {
                    std::thread::scope(|scope| -> Result<_, String> {
                        let worker = scope.spawn(sheet);
                        let overlay = draw_overlay()?;
                        Ok((overlay, worker.join().map_err(|_| "comparison worker failed")??))
                    })?
                };
                frames.insert(format!("comparison_{ordinal}"), comparison);
                overlay
            };
            overlay["residuals"] = residuals(
                &overlay["alignment"],
                entry.get("fit_names"),
                entry.get("uncertainty_px"),
            )?;
            frames.insert(format!("overlay_{ordinal}"), overlay);
        }
        Ok(())
    }
}
