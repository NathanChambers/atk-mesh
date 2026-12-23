//! Rendering and interchange of baked channel data. Legacy paint is opaque.
use crate::{
    Mesh, base64,
    uv::{self, Texture},
};
use serde_json::{Value, json};
const CHANNELS: [&str; 7] = [
    "base_color",
    "normal",
    "roughness",
    "metallic",
    "specular",
    "occlusion",
    "height",
];

fn channel(name: &str) -> Result<(), String> {
    if !CHANNELS.contains(&name) {
        return Err(
            "channel must be base_color, normal, roughness, metallic, specular, occlusion or height".into(),
        );
    }
    Ok(())
}

fn decode(encoded: &str, count: usize) -> Result<Vec<u8>, String> {
    if encoded.len() > count.div_ceil(3) * 4 {
        return Err("image exceeds declared dimensions".into());
    }
    let bytes = base64::decode(encoded)?;
    if bytes.len() != count {
        return Err("image byte count does not match dimensions".into());
    }
    Ok(bytes)
}

pub(super) fn map_pixels(texture: &Texture, name: &str) -> Result<Vec<u8>, String> {
    channel(name)?;
    if name == "base_color" {
        return uv::pixels(texture);
    }
    if let Some(encoded) = texture.maps.get(name) {
        return decode(encoded, texture.width * texture.height * 4);
    }
    let color = match name {
        "normal" => [128, 128, 255, 255],
        "roughness" => [166, 166, 166, 255],
        "occlusion" => [255; 4],
        "specular" => [10, 10, 10, 255],
        _ => [0, 0, 0, 255],
    };
    Ok(color.repeat(texture.width * texture.height))
}

pub(super) fn validate(texture: &Texture) -> Result<(), String> {
    for (name, data) in &texture.maps {
        channel(name)?;
        if name == "base_color" {
            return Err("base_color belongs in rgba_base64".into());
        }
        decode(data, texture.width * texture.height * 4)?;
    }
    Ok(())
}
pub(super) fn validate_budget(mesh: &Mesh) -> Result<(), String> {
    let mut encoded = 0;
    for texture in mesh.textures.values() {
        encoded +=
            texture.rgba_base64.len() + texture.maps.values().map(String::len).sum::<usize>();
        if let Some(paint) = &texture.paint {
            encoded += serde_json::to_vec(paint).map_err(|e| e.to_string())?.len();
        }
    }
    if encoded > 8 * (uv::MAX_TEXTURE_PIXELS * 4).div_ceil(3) * 4 {
        return Err("texture storage budget exceeded".into());
    }
    Ok(())
}
pub(super) fn bake_normals(mesh: &mut Mesh, request: &Value) -> Result<Value, String> {
    let name = request["texture"].as_str().ok_or("missing texture")?;
    let texture = mesh.textures.get(name).ok_or("unknown texture")?;
    if texture.paint.is_some() {
        return Err(
            "Import a baked Materials snapshot before replacing a legacy stack normal".into(),
        );
    }
    let (pixels, projection) = crate::normal_bake::bake(
        mesh,
        [texture.width, texture.height],
        Some(name),
        request,
        false,
    )?;
    let texture = mesh.textures.get_mut(name).unwrap();
    std::sync::Arc::make_mut(texture)
        .maps
        .insert("normal".into(), base64::encode(&pixels));
    Ok(json!({"texture":name,"projection":projection}))
}
