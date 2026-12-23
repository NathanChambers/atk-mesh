//! Only workspace persistence uses file references. Commands, exports and viewer
//! responses still carry complete images.
use crate::{base64, render, uv};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    io::{self, Write},
    path::Path,
    sync::Arc,
};

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message.into())
}

fn filename(data: &str, width: usize, height: usize) -> String {
    let mut hash = Sha256::new();
    hash.update((width as u32).to_le_bytes());
    hash.update((height as u32).to_le_bytes());
    hash.update(data.as_bytes());
    format!("textures/{:x}.png", hash.finalize())
}

pub(super) fn check_path(root: &Path, relative: &str) -> io::Result<()> {
    let hash = relative
        .strip_prefix("textures/")
        .and_then(|s| s.strip_suffix(".png"));
    if !hash.is_some_and(|s| s.len() == 64 && s.bytes().all(|c| c.is_ascii_hexdigit())) {
        return Err(invalid("invalid workspace texture reference"));
    }
    for path in [root.join("textures"), root.join(relative)] {
        match fs::symlink_metadata(&path) {
            Ok(meta) => {
                #[cfg(windows)]
                let linked = std::os::windows::fs::MetadataExt::file_attributes(&meta) & 0x400 != 0;
                #[cfg(not(windows))]
                let linked = meta.is_symlink();
                if linked {
                    return Err(invalid("workspace texture links are not permitted"));
                }
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => break,
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

fn store(root: &Path, value: &mut Value, w: usize, h: usize) -> io::Result<()> {
    let data = value
        .as_str()
        .ok_or_else(|| invalid("expected inline pixels"))?;
    let relative = filename(data, w, h);
    check_path(root, &relative)?;
    let path = root.join(&relative);
    if !path.try_exists()? {
        let pixels = base64::decode(data).map_err(invalid)?;
        let png = render::encode_png(w, h, png::ColorType::Rgba, &pixels).map_err(invalid)?;
        let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
        let mut file = fs::File::create_new(&tmp)?;
        let result = (|| {
            file.write_all(&png)?;
            file.sync_all()?;
            drop(file);
            fs::rename(&tmp, &path)
        })();
        if result.is_err() {
            let _ = fs::remove_file(&tmp);
        }
        result?;
    }
    *value = json!({"file":relative});
    Ok(())
}

fn restore(root: &Path, value: &mut Value, w: usize, h: usize) -> io::Result<()> {
    if value.is_string() {
        return Ok(());
    }
    let relative = value["file"]
        .as_str()
        .ok_or_else(|| invalid("missing texture reference"))?;
    check_path(root, relative)?;
    let path = root.join(relative);
    let meta = fs::metadata(&path).map_err(|e| invalid(format!("{relative}: {e}")))?;
    if !meta.is_file() || meta.len() > uv::MAX_TEXTURE_PNG_BYTES as u64 {
        return Err(invalid(format!("invalid texture file {relative}")));
    }
    let image = uv::import_png(&fs::read(path)?).map_err(invalid)?;
    if (image.width, image.height) != (w, h) || filename(&image.rgba_base64, w, h) != relative {
        return Err(invalid(format!("texture content mismatch: {relative}")));
    }
    *value = Value::String(image.rgba_base64);
    Ok(())
}

// Map channels and paint bases share the parent dimensions. Layer images,
// surface masks and stamp sources each carry their own dimensions.
fn visit(
    value: &mut Value,
    image: &mut impl FnMut(&mut Value, usize, usize) -> io::Result<()>,
) -> io::Result<()> {
    match value {
        Value::Array(items) => {
            for item in items {
                visit(item, image)?;
            }
        }
        Value::Object(fields) => {
            if fields.contains_key("rgba_base64")
                && fields.get("width").is_some_and(Value::is_number)
            {
                let dimension = |key: &str| {
                    fields
                        .get(key)
                        .and_then(Value::as_u64)
                        .filter(|n| (1..=uv::MAX_TEXTURE_SIDE as u64).contains(n))
                        .ok_or_else(|| invalid("invalid texture dimensions"))
                };
                let (w, h) = (dimension("width")? as usize, dimension("height")? as usize);
                image(fields.get_mut("rgba_base64").unwrap(), w, h)?;
                for field in ["maps", "paint"] {
                    let Some(mut channels) = fields.get_mut(field) else {
                        continue;
                    };
                    if field == "paint" {
                        let Some(base) = channels.get_mut("base") else {
                            continue;
                        };
                        channels = base;
                    }
                    if let Some(map) = channels.as_object_mut() {
                        for channel in map.values_mut() {
                            image(channel, w, h)?;
                        }
                    }
                }
            }
            for child in fields.values_mut() {
                visit(child, image)?;
            }
        }
        _ => {}
    }
    Ok(())
}

pub(super) fn externalize(root: &Path, mesh: &mut Value) -> io::Result<()> {
    if let Some(textures) = mesh.get_mut("textures") {
        fs::create_dir_all(root.join("textures"))?;
        visit(textures, &mut |v, w, h| store(root, v, w, h))?;
    }
    Ok(())
}

/// File references for the textures last saved, reused while a texture is unchanged.
#[derive(Default)]
pub(super) struct SavedTextures(BTreeMap<String, (Arc<uv::Texture>, Value)>);

impl SavedTextures {
    /// Copies the serialized mesh with its images replaced by file references.
    pub(super) fn externalize(
        &mut self,
        root: &Path,
        mesh: &Value,
        textures: &BTreeMap<String, Arc<uv::Texture>>,
    ) -> io::Result<Value> {
        let fields = mesh.as_object().ok_or_else(|| invalid("expected a mesh object"))?;
        let mut result = serde_json::Map::new();
        for (field, value) in fields {
            let value = match value.as_object() {
                Some(images) if field == "textures" => self.references(root, images, textures)?,
                _ => value.clone(),
            };
            result.insert(field.clone(), value);
        }
        Ok(Value::Object(result))
    }

    fn references(
        &mut self,
        root: &Path,
        images: &serde_json::Map<String, Value>,
        textures: &BTreeMap<String, Arc<uv::Texture>>,
    ) -> io::Result<Value> {
        fs::create_dir_all(root.join("textures"))?;
        self.0.retain(|name, _| textures.contains_key(name));

        let mut result = serde_json::Map::new();
        for (name, image) in images {
            let texture = textures.get(name).ok_or_else(|| invalid("unknown texture"))?;
            let saved = self.0.get(name).filter(|(source, _)| Arc::ptr_eq(source, texture));
            if let Some((_, reference)) = saved && files_exist(root, reference)? {
                result.insert(name.clone(), reference.clone());
                continue;
            }

            let mut reference = image.clone();
            visit(&mut reference, &mut |v, w, h| store(root, v, w, h))?;
            self.0.insert(name.clone(), (texture.clone(), reference.clone()));
            result.insert(name.clone(), reference);
        }
        Ok(Value::Object(result))
    }
}

fn files_exist(root: &Path, reference: &Value) -> io::Result<bool> {
    match reference {
        Value::Array(items) => {
            for item in items {
                if !files_exist(root, item)? {
                    return Ok(false);
                }
            }
        }
        Value::Object(fields) => {
            if let Some(relative) = fields.get("file").and_then(Value::as_str) {
                check_path(root, relative)?;
                return root.join(relative).try_exists();
            }

            for field in fields.values() {
                if !files_exist(root, field)? {
                    return Ok(false);
                }
            }
        }
        _ => {}
    }
    Ok(true)
}

pub(super) fn expand(root: &Path, project: &mut Value) -> io::Result<()> {
    let mut remaining = 512usize * 1024 * 1024;
    if let Some(textures) = project.pointer_mut("/mesh/textures") {
        visit(textures, &mut |v, w, h| {
            remaining = remaining
                .checked_sub(w * h * 4)
                .ok_or_else(|| invalid("workspace texture budget exceeded"))?;
            restore(root, v, w, h)
        })?;
    }
    Ok(())
}
