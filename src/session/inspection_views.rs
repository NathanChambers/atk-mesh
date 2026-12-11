use crate::{Document, base64, comparison, projection::Camera};
use serde_json::{Map, Value, json};
use std::collections::BTreeSet;

pub(super) fn freeze(input: &Value, mesh: &crate::Mesh) -> Result<Value, String> {
    let entries = input
        .as_array()
        .filter(|views| (1..=8).contains(&views.len()))
        .ok_or("views must contain 1..8 named cameras")?;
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
        if let Some(mode) = entry.get("mode") {
            crate::render::Options::parse(&json!({"mode":mode,"clean":true}))?;
            frozen["mode"] = mode.clone();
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

pub(super) fn capture(
    document: &mut Document,
    cameras: &Value,
    preset: &Value,
    views: &mut Map<String, Value>,
) -> Result<(), String> {
    let entries = cameras
        .as_array()
        .filter(|views| (1..=8).contains(&views.len()))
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
    for (index, entry) in entries.iter().enumerate() {
        let name = entry["name"]
            .as_str()
            .ok_or("saved view is missing its name")?;
        let mut request = entry["view"].clone();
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
        let mut view = document.execute(request)?;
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
        let key = format!("view_{}", index + 1);
        labels.push(json!({"name":name,"artifact":key,"mode":view["mode"]}));
        draw_label(&mut pixels, width, tile, x0, y0, name);
        view["name"] = json!(name);
        views.insert(key, view);
    }
    let png = comparison::encode(width, height, &pixels)?;
    views.insert(
        "contact_sheet".into(),
        json!({"width":width,"height":height,"tiles":labels,"png_base64":base64::encode(&png)}),
    );
    Ok(())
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
