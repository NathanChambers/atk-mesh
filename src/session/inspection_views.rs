use crate::{Document, base64, comparison, projection::Camera};
use serde_json::{Map, Value, json};
use std::collections::BTreeSet;

pub(super) fn freeze(input: &Value, mesh: &crate::Mesh) -> Result<Value, String> {
    let entries = input
        .as_array()
        .filter(|views| (1..=12).contains(&views.len()))
        .ok_or("views must contain 1..12 named cameras")?;
    let mut cameras = Vec::new();
    let mut names = BTreeSet::new();
    for entry in entries {
        let name = entry["name"].as_str().filter(|name| {
            !name.trim().is_empty() && name.len() <= 48 && name.bytes().all(|c| c.is_ascii_alphanumeric() || b" -_.".contains(&c))
        }).ok_or("view name must contain 1..48 letters, numbers, spaces, dots, hyphens or underscores")?;
        if !names.insert(name) {
            return Err(format!("duplicate view name: {name}"));
        }
        if !entry["view"].is_object() {
            return Err(format!("{name} requires a view camera"));
        }
        let camera = Camera::parse(&entry["view"])?;
        let mut frozen = json!({"name":name,"view":camera.metadata()});
        // A degrees -> radians -> degrees round trip can change a raster edge.
        if entry["view"].get("target").is_none() {
            for field in ["yaw", "pitch", "fov"] {
                if field == "fov" && !camera.perspective() {
                    continue;
                }
                if let Some(angle) = entry["view"].get(field) {
                    frozen["view"][field] = angle.clone();
                }
            }
        }
        if let Some(lighting) = entry.get("lighting") {
            let fields = lighting.as_object().ok_or("lighting must be an object")?;
            if fields.keys().any(|k| !matches!(k.as_str(), "light_yaw" | "light_pitch" | "exposure" | "light_direction" | "environment_intensity")) {
                return Err("lighting accepts light_yaw, light_pitch, light_direction, environment_intensity and exposure".into());
            }
            crate::render::Options::parse(lighting)?;
            frozen["lighting"] = lighting.clone();
        }
        if let Some(mode) = entry.get("mode") {
            crate::render::Options::parse(&json!({"mode":mode,"clean":true}))?;
            frozen["mode"] = mode.clone();
        }
        if let Some(review) = entry.get("review") {
            let mode = entry.get("mode").cloned().unwrap_or_else(|| json!("material"));
            crate::render::Options::parse(&json!({"mode":mode,"clean":true,"review":review}))?;
            frozen["review"] = review.clone();
        }
        if let Some(visibility) = entry.get("visibility") {
            let options = visibility.as_object().ok_or("view visibility must be an object")?;
            if options.keys().any(|key| !matches!(key.as_str(), "solo_objects" | "hide_objects" | "solo_collections" | "hide_collections")) {
                return Err("view visibility accepts only object and collection filters".into());
            }
            crate::render::CaptureVisibility::object_sets(visibility, mesh)?;
            frozen["visibility"] = visibility.clone();
        }
        if let Some(guides) = entry.get("form_guides") {
            crate::form_guides::capture_guides(mesh, guides)?;
            frozen["form_guides"] = guides.clone();
        }
        cameras.push(frozen);
    }
    Ok(json!(cameras))
}

mod surface_quality;

fn form_camera(input: &Value, mesh: &crate::Mesh, size: usize) -> Result<Value, String> {
    let entries = input.as_array().filter(|v| v.len() == 1)
        .ok_or("form requires one named camera")?;
    let mut entry = entries[0].clone();
    if entry.as_object().is_none_or(|fields| fields.keys().any(|k| !matches!(k.as_str(), "name" | "view" | "visibility"))) {
        return Err("form accepts only name, view and visibility".into());
    }
    let mut camera = entry["view"].clone();
    if !camera.is_object() {
        return Err("form requires a view camera".into());
    }
    camera["width"] = json!(size);
    camera["height"] = json!(size);
    if let Some(mut bounds) = crate::render::FrameBounds::animation(&camera)? {
        bounds.include_pose(mesh, &mesh.vertices, &entry["visibility"])?;
        if bounds.has_extent() {
            bounds.fit(&mut camera)?;
        }
    }
    entry["view"] = camera;
    let frozen = freeze(&json!([entry]), mesh)?;
    Ok(frozen[0].clone())
}

fn form_views(input: &Value, mesh: &crate::Mesh) -> Result<Value, String> {
    let camera = form_camera(input, mesh, 192)?;
    let mut views = Vec::new();
    for (name, mode) in [("Silhouette", "silhouette"), ("Shaded", "shaded"), ("Highlights", "reflection_stripes")] {
        let mut tile = camera.clone();
        tile["name"] = json!(name);
        tile["mode"] = json!(mode);
        views.push(tile);
    }
    Ok(Value::Array(views))
}

pub(crate) fn batch(document: &mut Document, request: &Value) -> Result<Value, String> {
    let form = request.get("form").map_or(Ok(false), |v| v.as_bool().ok_or("form must be boolean"))?;
    if request.get("surface_quality").map_or(Ok(false), |v| v.as_bool().ok_or("surface_quality must be boolean"))? {
        if form {
            return Err("choose either form or surface_quality".into());
        }
        return surface_quality::sheet(document, &request["views"]);
    }
    let cameras = if form {
        form_views(&request["views"], &document.mesh)?
    } else {
        freeze(&request["views"], &document.mesh)?
    };
    if request["views"].as_array().unwrap().iter().any(|v| v.get("reference").is_some()) {
        return Err("use review_define for registered image comparisons".into());
    }
    let mut views = Map::new();
    let output = if form { Output::Sheet } else { Output::Batch };
    capture(document, &cameras, &json!({}), &mut views, output)?;
    Ok(json!({"revision":document.revision(), "views":views}))
}

pub(super) fn geometry(document: &Document, preset: &Value) -> Result<(Value, Value), String> {
    let defects = if preset["defects"] == false {
        Value::Null
    } else {
        let default = json!({"limit":256});
        let options = preset.get("defects").filter(|v| v.is_object()).unwrap_or(&default);
        crate::diagnostics::inspect(&document.mesh, options, document.revision())?
    };
    let metrics = crate::source_metrics::inspect(&document.mesh, &json!({}))?;
    Ok((defects, metrics))
}

pub(super) enum Output {
    Sheet,
    Batch,
    Inspection,
}

pub(super) fn capture(
    document: &mut Document,
    cameras: &Value,
    preset: &Value,
    views: &mut Map<String, Value>,
    output: Output,
) -> Result<Option<(Value, Value)>, String> {
    let entries = cameras
        .as_array()
        .filter(|views| (1..=12).contains(&views.len()))
        .ok_or("invalid saved inspection views")?;
    let tile = entries
        .iter()
        .flat_map(|entry| {
            ["width", "height"].map(|key| entry["view"][key].as_u64().unwrap_or_default())
        })
        .max()
        .unwrap_or_default()
        .clamp(152, 512) as usize;
    let columns = entries.len().min(3);
    let width = columns * tile;
    let height = entries.len().div_ceil(columns) * (tile + 34);
    let mut pixels = vec![32; width * height * 3];
    let mut labels = Vec::new();
    let mut requests = Vec::new();
    for entry in entries {
        let mut request = entry["view"].clone();
        if let Some(lighting) = entry["lighting"].as_object() {
            for (key, value) in lighting {
                request[key] = value.clone();
            }
        }
        if let Some(review) = entry.get("review") {
            request["review"] = review.clone();
        }
        let filters = entry.get("visibility").unwrap_or(&preset["visibility"]);
        if let Some(options) = filters.as_object() {
            for (key, value) in options {
                request[key] = value.clone();
            }
        }
        request["command"] = json!("capture");
        request["clean"] = json!(true);
        request["mode"] = entry.get("mode").cloned().unwrap_or_else(|| json!("material"));
        if let Some(pairs) = preset.get("landmark_pairs") {
            request["landmark_pairs"] = pairs.clone();
        }
        if let Some(guides) = entry.get("form_guides") {
            request["form_guides"] = guides.clone();
        }
        requests.push(request);
    }
    let mut rendered = Vec::new();
    let available = std::thread::available_parallelism().map_or(1, usize::from);
    let large = document.mesh.faces.len() > 300_000 || requests.iter().any(|r| {
        let width = r["width"].as_u64().unwrap_or_default();
        let height = r["height"].as_u64().unwrap_or_default();
        width.saturating_mul(height) > 2_000_000
    });
    let small = document.mesh.faces.len() <= 20_000 && requests.iter().all(|r| {
        let w = r["width"].as_u64().unwrap_or_default();
        let h = r["height"].as_u64().unwrap_or_default();
        w.saturating_mul(h) <= 400_000
    });
    let workers = if large { 1 } else if small { available.min(6) } else { available.min(3) };
    let mut measurements = None;
    for group in requests.chunks(workers) {
        let shared = &*document;
        let concurrent = matches!(output, Output::Inspection) && rendered.is_empty() && available > 1 && !large && shared.mesh.faces.len() <= 50_000;
        let frames = std::thread::scope(|scope| {
            let checks = concurrent.then(|| scope.spawn(|| geometry(shared, preset)));
            let handles: Vec<_> = group.iter().map(|request| scope.spawn(move || shared.render_static(request))).collect();
            if let Some(checks) = checks {
                measurements = Some(checks.join().map_err(|_| "geometry worker failed")??);
            }
            handles.into_iter().map(|handle| handle.join().map_err(|_| "render worker failed")?).collect::<Result<Vec<_>, String>>()
        })?;
        for (result, view) in frames {
            rendered.push(match output {
                Output::Sheet => result,
                _ => document.remember_view(result, view),
            });
        }
    }
    for (index, (entry, mut view)) in entries.iter().zip(rendered).enumerate() {
        let name = entry["name"].as_str().ok_or("saved view is missing its name")?;
        let encoded = view["png_base64"]
            .as_str()
            .ok_or("capture did not produce a PNG")?;
        let (w, h, rgb) = comparison::decode(&base64::decode(encoded)?)?;
        let scale = (tile as f64 / w.max(h) as f64).min(1.0);
        let dw = ((w as f64 * scale) as usize).max(1);
        let dh = ((h as f64 * scale) as usize).max(1);
        let x0 = (index % columns) * tile;
        let y0 = (index / columns) * (tile + 34);
        for y in 0..dh {
            for x in 0..dw {
                let src = (y * h / dh * w + x * w / dw) * 3;
                let dst = ((y0 + 34 + (tile - dh) / 2 + y) * width + x0 + (tile - dw) / 2 + x) * 3;
                pixels[dst..dst + 3].copy_from_slice(&rgb[src..src + 3]);
            }
        }
        draw_label(&mut pixels, width, tile, x0, y0, name);
        let mut label = json!({"name":name,"mode":view["mode"]});
        if !matches!(output, Output::Sheet) {
            let key = format!("view_{}", index + 1);
            label["artifact"] = json!(key);
            view["name"] = json!(name);
            views.insert(key, view);
        }
        labels.push(label);
    }
    let png = comparison::encode(width, height, &pixels)?;
    views.insert(
        "contact_sheet".into(),
        json!({"width":width,"height":height,"tiles":labels,"png_base64":base64::encode(&png)}),
    );
    Ok(measurements)
}

// Five columns per glyph, least significant bit at the top.
fn draw_label(pixels: &mut [u8], width: usize, tile: usize, x: usize, y: usize, label: &str) {
    const LETTERS: [[u8; 5]; 26] = [
        [126, 17, 17, 17, 126],
        [127, 73, 73, 73, 54],
        [62, 65, 65, 65, 34],
        [127, 65, 65, 34, 28],
        [127, 73, 73, 73, 65],
        [127, 9, 9, 9, 1],
        [62, 65, 73, 73, 122],
        [127, 8, 8, 8, 127],
        [0, 65, 127, 65, 0],
        [32, 64, 65, 63, 1],
        [127, 8, 20, 34, 65],
        [127, 64, 64, 64, 64],
        [127, 2, 12, 2, 127],
        [127, 4, 8, 16, 127],
        [62, 65, 65, 65, 62],
        [127, 9, 9, 9, 6],
        [62, 65, 81, 33, 94],
        [127, 9, 25, 41, 70],
        [38, 73, 73, 73, 50],
        [1, 1, 127, 1, 1],
        [63, 64, 64, 64, 63],
        [31, 32, 64, 32, 31],
        [63, 64, 56, 64, 63],
        [99, 20, 8, 20, 99],
        [3, 4, 120, 4, 3],
        [97, 81, 73, 69, 67],
    ];
    const DIGITS: [[u8; 5]; 10] = [
        [62, 81, 73, 69, 62],
        [0, 66, 127, 64, 0],
        [66, 97, 81, 73, 70],
        [33, 65, 69, 75, 49],
        [24, 20, 18, 127, 16],
        [39, 69, 69, 69, 57],
        [60, 74, 73, 73, 48],
        [1, 113, 9, 5, 3],
        [54, 73, 73, 73, 54],
        [6, 73, 73, 41, 30],
    ];
    let scale = if tile >= 296 { 2 } else { 1 };
    let per_row = (tile - 8) / (6 * scale);
    for (index, c) in label.bytes().take(48).map(|c| c.to_ascii_uppercase()).enumerate() {
        let glyph = match c {
            b'A'..=b'Z' => LETTERS[(c - b'A') as usize],
            b'0'..=b'9' => DIGITS[(c - b'0') as usize],
            b'-' => [8; 5],
            b'_' => [64; 5],
            b'.' => [0, 96, 96, 0, 0],
            _ => continue,
        };
        for (col, bits) in glyph.iter().enumerate() {
            for row in 0..7 {
                if bits & (1 << row) == 0 {
                    continue;
                }
                let px = x + 4 + ((index % per_row) * 6 + col) * scale;
                let py = y + 2 + ((index / per_row) * 8 + row) * scale;
                for dy in 0..scale {
                    for dx in 0..scale {
                        let offset = ((py + dy) * width + px + dx) * 3;
                        pixels[offset..offset + 3].fill(240);
                    }
                }
            }
        }
    }
}
