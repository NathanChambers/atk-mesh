//! Read-only review of the visible surface. Both lights use the same smooth normal buffer.
use crate::{Document, base64, comparison, normals, projection::dot};
use serde_json::{Value, json};

const SIZE: usize = 256;
const WIDTH: usize = SIZE * 3;
const HEADER: usize = 34;
const RADIUS: usize = 5;

fn render(document: &Document, request: &mut Value, mode: &str) -> Result<Vec<u8>, String> {
    request["mode"] = json!(mode);
    let (result, _) = document.render_static(request)?;
    let png = result["png_base64"]
        .as_str()
        .ok_or("missing review image")?;
    let (w, h, rgb) = comparison::decode(&base64::decode(png)?)?;
    if (w, h) != (SIZE, SIZE) {
        return Err("unexpected surface review dimensions".into());
    }
    Ok(rgb)
}

// Deviation from the bisector of opposite samples. A steady turn has little residual.
// Ignore silhouettes and large discontinuities, which can straddle unrelated sheets.
fn candidates(samples: &[[f64; 3]]) -> Vec<(usize, usize, f64)> {
    let mut peaks = Vec::new();
    for y in RADIUS..SIZE - RADIUS {
        for x in RADIUS..SIZE - RADIUS {
            let i = y * SIZE + x;
            let n = samples[i];
            if n[2] < 0.5 {
                continue;
            }
            let mut worst: f64 = 0.0;
            for step in [1, SIZE, SIZE + 1, SIZE - 1] {
                let radius = if step == 1 || step == SIZE { RADIUS } else { 4 };
                let offset = step * radius;
                let a = samples[i - offset];
                let b = samples[i + offset];
                if (1..=radius).any(|k| {
                    [i - step * k, i + step * k]
                        .iter()
                        .any(|&j| dot(n, samples[j]) < 0.8)
                }) {
                    continue;
                }
                let mid = normals::unit(std::array::from_fn(|axis| a[axis] + b[axis]));
                worst = worst.max(1.0 - dot(n, mid));
            }
            if worst > 1.0 - 6_f64.to_radians().cos() {
                peaks.push((x, y, (1.0 - worst).acos().to_degrees()));
            }
        }
    }
    peaks.sort_by(|a, b| b.2.total_cmp(&a.2));
    let mut chosen: Vec<(usize, usize, f64)> = Vec::new();
    for (x, y, angle) in peaks {
        if chosen
            .iter()
            .all(|&(u, v, _)| x.abs_diff(u).pow(2) + y.abs_diff(v).pow(2) >= 36 * 36)
        {
            chosen.push((x, y, angle));
            if chosen.len() == 3 {
                break;
            }
        }
    }
    chosen
}

pub(super) fn sheet(document: &Document, views: &Value) -> Result<Value, String> {
    let entry = super::form_camera(views, &document.mesh, SIZE)?;
    let mut request = entry["view"].clone();
    let camera = crate::projection::Camera::parse(&request)?;
    if let Some(filters) = entry["visibility"].as_object() {
        for (key, value) in filters {
            request[key] = value.clone();
        }
    }
    request["clean"] = json!(true);
    request["command"] = json!("capture");
    let rgb = render(document, &mut request, "normals")?;
    let bends = render(document, &mut request, "curvature")?;
    let mut pixels = vec![32; WIDTH * (SIZE + HEADER) * 3];
    let mut samples = vec![[0.0; 3]; SIZE * SIZE];
    for (i, pixel) in rgb.chunks_exact(3).enumerate() {
        if pixel == [32, 32, 32] {
            continue;
        }
        let world = normals::unit(std::array::from_fn(|k| pixel[k] as f64 / 127.5 - 1.0));
        let n = [camera.right, camera.up, camera.forward].map(|axis| dot(axis, world));
        samples[i] = n;
        let start = ((HEADER + i / SIZE) * WIDTH + i % SIZE) * 3;
        for (tile, sign) in [1.0, -1.0].into_iter().enumerate() {
            let light = dot(n, [sign * 0.72, sign * 0.56, 0.41]).clamp(0.0, 1.0);
            let value = (42.0 + 207.0 * light.powf(0.8)).round() as u8;
            let offset = start + tile * SIZE * 3;
            pixels[offset..offset + 3].fill(value);
        }
        let offset = start + SIZE * 6;
        pixels[offset..offset + 3].copy_from_slice(&bends[i * 3..i * 3 + 3]);
    }

    let mut tiles = Vec::new();
    for (index, (name, mode)) in [
        ("Upper right", "rake"),
        ("Lower left", "rake"),
        ("Signed bend", "curvature"),
    ]
    .into_iter()
    .enumerate()
    {
        super::draw_label(&mut pixels, WIDTH, SIZE, SIZE * index, 0, name);
        tiles.push(json!({"name":name,"mode":mode}));
    }
    let mut spots = Vec::new();
    for (x, y, angle) in candidates(&samples) {
        spots.push(json!({"pixel":[x,y],"normal_residual_degrees":angle.round()}));
        // Outline only the bend tile. Leave the lighting pair unobstructed.
        for v in y.saturating_sub(7)..=(y + 7).min(SIZE - 1) {
            for u in x.saturating_sub(7)..=(x + 7).min(SIZE - 1) {
                if (36..=49).contains(&(u.abs_diff(x).pow(2) + v.abs_diff(y).pow(2))) {
                    let offset = ((HEADER + v) * WIDTH + 2 * SIZE + u) * 3;
                    pixels[offset..offset + 3].copy_from_slice(&[255, 232, 83]);
                }
            }
        }
    }
    let png = comparison::encode(WIDTH, SIZE + HEADER, &pixels)?;
    Ok(json!({"revision":document.revision(),
        "surface_quality":{"candidates":spots,"camera":entry["view"],
            "guide":"Yellow rings mark local changes in normal direction, not defects. Compare the two lights. Red convex, blue concave. Pixels start at the top left of each 256px tile."},
        "views":{"contact_sheet":{"width":WIDTH,"height":SIZE + HEADER,"tiles":tiles,"png_base64":base64::encode(&png)}}}))
}
