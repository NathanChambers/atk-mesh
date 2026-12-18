use super::{Canvas, ImageOverlay, Options, capture_image, encode_png};
use crate::{Mesh, View, base64, picking::Overlay};
use serde_json::{Value, json};
const ORANGE: [u8; 3] = [242, 104, 14];
const CYAN: [u8; 3] = [0, 151, 181];

pub(crate) fn preview(mesh: &Mesh, view: &View, overlay: &Overlay) -> Result<Value, String> {
    let options = Options::parse(
        &json!({"width":view.camera.width,"height":view.camera.height,"mode":"topology","clean":true}),
    )?;
    let mut image = capture_image(
        mesh,
        view,
        &options,
        None,
        None,
        None,
        Some(ImageOverlay::Pick(overlay)),
    )?;
    image["camera"] = view.camera.metadata();
    image["visibility"] = view.visibility.metadata();
    Ok(image)
}

pub(super) fn draw(
    canvas: &mut Canvas,
    mesh: &Mesh,
    view: &View,
    overlay: &Overlay,
) -> Result<Option<Value>, String> {
    let focus = if overlay.hits.len() > 1 {
        Some(detail(canvas, overlay)?)
    } else {
        None
    };
    for (index, rgb) in canvas.pixels.chunks_exact_mut(3).enumerate() {
        if overlay.faces.contains(&canvas.face_ids[index]) {
            for (value, tint) in rgb.iter_mut().zip(ORANGE) {
                *value = ((*value as u16 + tint as u16 * 2) / 3) as u8
            }
        }
    }
    for id in &overlay.vertices {
        if let Some(&p) = view.points.get(id) {
            if p[0] >= 0. && p[0] < canvas.width as f64 && p[1] >= 0. && p[1] < canvas.height as f64
            {
                // A sloping incident face can be nearer at the sampled pixel center.
                let index = p[1] as usize * canvas.width + p[0] as usize;
                let own_face = mesh
                    .faces
                    .get(&canvas.face_ids[index])
                    .is_some_and(|face| face.contains(id));
                if own_face || canvas.is_visible(p, None) {
                    canvas.marker(p, ORANGE)
                }
            }
        }
    }
    for (index, id) in overlay.anchors.iter().enumerate() {
        let p = view.points[id];
        let color = [20, 54, 198];
        canvas.marker(p, color);
        canvas.label(
            p[0] as i32 + 5,
            p[1] as i32 - 11,
            overlay.labels[index],
            color,
        );
    }
    let Some(current) = overlay.hits.get(overlay.chosen) else {
        return Ok(None);
    };
    if current.vertices.len() == 2 {
        let [a, b] = [current.vertices[0], current.vertices[1]];
        if let Some([u, v]) = view
            .camera
            .raster_segment(mesh.vertices[&a], mesh.vertices[&b])?
        {
            let incident: Vec<_> = mesh
                .faces
                .iter()
                .filter(|(_, f)| f.contains(&a) && f.contains(&b))
                .map(|(&id, _)| id)
                .collect();
            canvas.colored_edge(u, v, &incident, ORANGE)
        }
    }
    for (i, hit) in overlay.hits.iter().enumerate() {
        if i != overlay.chosen && !hit.vertices.iter().all(|v| overlay.vertices.contains(v)) {
            canvas.marker(hit.pixel, CYAN)
        }
    }
    canvas.marker(current.pixel, ORANGE);
    Ok(focus)
}

fn detail(canvas: &Canvas, overlay: &Overlay) -> Result<Value, String> {
    let center = overlay.hits[0].pixel;
    let extent = overlay
        .hits
        .iter()
        .map(|h| {
            (h.pixel[0] - center[0])
                .abs()
                .max((h.pixel[1] - center[1]).abs())
        })
        .fold(0., f64::max);
    let scale = (150. / (extent + 5.)).clamp(1., 10.);
    let mut zoom = Canvas {
        width: 408,
        height: 336,
        pixels: vec![246; 408 * 336 * 3],
        depths: vec![],
        face_ids: vec![],
        occupied: vec![],
    };
    for y in 0..336 {
        for x in 0..336 {
            let u = (center[0] + (x as f64 - 168.) / scale).floor() as i32;
            let v = (center[1] + (y as f64 - 168.) / scale).floor() as i32;
            if u < 0 || v < 0 || u >= canvas.width as i32 || v >= canvas.height as i32 {
                continue;
            }
            let start = (v as usize * canvas.width + u as usize) * 3;
            zoom.pixel(x, y, canvas.pixels[start..start + 3].try_into().unwrap())
        }
    }
    let mut order: Vec<_> = overlay.hits.iter().enumerate().collect();
    order.sort_by(|a, b| a.1.pixel[1].total_cmp(&b.1.pixel[1]));
    for (row, (i, hit)) in order.into_iter().enumerate() {
        let color = if i == overlay.chosen { ORANGE } else { CYAN };
        let x = 168. + (hit.pixel[0] - center[0]) * scale;
        let y = 168. + (hit.pixel[1] - center[1]) * scale;
        let end = (row + 1) * 336 / (overlay.hits.len() + 1);
        for step in 0..=400 {
            let t = step as f64 / 400.;
            zoom.pixel(
                (x + (365. - x) * t) as i32,
                (y + (end as f64 - y) * t) as i32,
                color,
            )
        }
        zoom.marker([x, y, 0.], color);
        zoom.label(375, end as i32 - 5, overlay.labels[i], color)
    }
    let png = encode_png(zoom.width, zoom.height, png::ColorType::Rgb, &zoom.pixels)?;
    Ok(json!({"png_base64":base64::encode(&png),"center_px":&center[..2],"scale":scale}))
}
