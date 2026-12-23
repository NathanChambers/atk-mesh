use super::Session;
use crate::{base64, normals, texture_scope, uv};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};

fn child(root: &Path, relative: &Path) -> Result<PathBuf, String> {
    let path = root
        .join(relative)
        .canonicalize()
        .map_err(|e| e.to_string())?;
    if !path.starts_with(root) {
        return Err("material path leaves its project directory".into());
    }
    Ok(path)
}

fn channel(folder: &Path, name: &str) -> Result<uv::Texture, String> {
    let path = child(folder, Path::new(name))?;
    if fs::metadata(&path).map_err(|e| e.to_string())?.len() > uv::MAX_TEXTURE_PNG_BYTES as u64 {
        return Err("material PNG too large".into());
    }
    uv::import_png(&fs::read(path).map_err(|e| e.to_string())?)
}

fn restore_images(folder: &Path, texture: &mut uv::Texture) -> Result<(), String> {
    let size = [texture.width, texture.height];
    for data in std::iter::once(&mut texture.rgba_base64).chain(texture.maps.values_mut()) {
        let Some(name) = data.strip_prefix("file:") else {
            continue;
        };
        let image = channel(folder, &format!("images/{name}"))?;
        if [image.width, image.height] != size {
            return Err("material channel size mismatch".into());
        }
        *data = image.rgba_base64;
    }
    Ok(())
}

impl Session {
    pub(super) fn material_source(&self, request: &Value) -> Result<Value, String> {
        let workspace = self
            .workspace()
            .ok_or("material_source requires an editor workspace")?;
        if request["revision"].as_u64() != Some(self.revision()) {
            return Err("material_source requires current revision".into());
        }
        if request["style_only"] == true {
            let mut style = atk_render::mesh_style(workspace)?;
            if let Some(data) = style.as_object_mut() {
                data.remove("source");
                if let Some(passes) = data.get_mut("passes").and_then(Value::as_array_mut) {
                    for pass in passes {
                        *pass = pass["name"].take();
                    }
                }
            }
            let fallback = self.document.mesh.default_shader.unwrap_or(crate::ModelShader::StandardPbr);
            return Ok(json!({"revision":self.revision(),"default_shader":fallback,"presets":atk_render::PRESETS,"style":style}));
        }
        let mesh = &self.document.mesh;
        let mut source = json!({"format":"atk/material-source-v1","revision":self.revision(),"modern_material_defaults":mesh.modern_material_defaults});
        if let Some(name) = request.get("texture") {
            let id = name.as_str().ok_or("expected texture name")?;
            source["texture"] = name.clone();
            source["image"] = serde_json::to_value(mesh.textures.get(id).ok_or("unknown texture")?)
                .map_err(|e| e.to_string())?;
        }
        let mut count = 0;
        if request.get("texture").is_none()
            || ["object", "faces", "region", "filter", "expand", "seed_face"]
                .iter()
                .any(|key| request.get(key).is_some())
            || request["geometry"] == true
        {
            let ids = texture_scope::faces(mesh, request)?;
            for face in ids {
                if !uv::complete(mesh, face) {
                    return Err(format!("face {face} needs complete UVs"));
                }
                let vertices = &mesh.faces[&face];
                let owner = mesh
                    .objects
                    .iter()
                    .find(|(_, o)| o.vertices.contains(&vertices[0]))
                    .map(|(id, _)| *id)
                    .ok_or("missing face owner")?;
                let triangles: Vec<_> = normals::triangles(mesh, vertices)
                    .into_iter()
                    .map(|tri| tri.map(|i| vertices[i]))
                    .collect();
                let key = face.to_string();
                source["faces"][&key] = json!(vertices);
                source["uvs"][&key] = json!(mesh.uvs[&face]);
                source["owners"][&key] = json!(owner);
                source["triangles"][&key] = json!(triangles);
                for id in vertices {
                    source["vertices"][id.to_string()] = json!(mesh.vertices[id]);
                }
                count += 1;
            }
        }
        let file = "material-source.json";
        if workspace.join("material-source.tmp").is_symlink() {
            return Err("invalid material source temporary path".into());
        }
        Self::write_json(workspace.join(file), &source).map_err(|e| e.to_string())?;
        Ok(
            json!({"format":source["format"],"revision":self.revision(),"texture":request["texture"],"faces":count,"file":file}),
        )
    }

    pub(super) fn import_material(
        &mut self,
        request: &Value,
        inspect: bool,
    ) -> Result<Value, String> {
        let session = request["session"]
            .as_str()
            .ok_or("missing material session")?;
        if session.is_empty()
            || !session
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"-_".contains(&c))
        {
            return Err("invalid material session".into());
        }
        let name = request
            .get("name")
            .unwrap_or(&request["session"])
            .as_str()
            .ok_or("invalid texture name")?;
        if request["replace"] == true && request["revision"].as_u64() != Some(self.revision()) {
            return Err("replacing a snapshot requires the current Mesh revision".into());
        }
        if self.document.mesh.textures.contains_key(name) && request["replace"] != true {
            return Err("texture already exists, choose a new name".into());
        }
        let revision = request["material_revision"]
            .as_u64()
            .filter(|n| *n > 0)
            .ok_or("expected a positive material_revision")?;
        let workspace = self
            .workspace()
            .ok_or("material import requires a workspace")?
            .canonicalize()
            .map_err(|e| e.to_string())?;
        let base = workspace.parent().ok_or("missing workspace parent")?;
        if !base.ends_with(".mesh/workspaces") {
            return Err("expected a project .mesh/workspaces session".into());
        }
        let project = base
            .parent()
            .and_then(Path::parent)
            .ok_or("missing project root")?;
        let materials = child(project, Path::new(".materials/workspaces"))?;
        let folder = child(&materials, Path::new(session))?;
        let manifest = child(&folder, Path::new("project.json"))?;
        let bytes = fs::read(manifest).map_err(|e| e.to_string())?;
        let saved: Value = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
        if saved["revision"] != revision || saved["packed_orm"] != true {
            return Err("expected current material revision with packed ORM".into());
        }
        let output = child(&folder, Path::new(&revision.to_string()))?;
        let mut edit = if saved.get("layers").is_some() {
            let path = child(&output, Path::new("snapshot.json"))?;
            let bytes = fs::read(path).map_err(|e| e.to_string())?;
            let mut texture: uv::Texture = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
            restore_images(&folder, &mut texture)?;
            if texture.paint.is_some() {
                return Err("expected a flattened material snapshot".into());
            }
            serde_json::to_value(texture).map_err(|e| e.to_string())?
        } else {
            let mut texture = channel(&output, "color.png")?;
            let normal = channel(&output, "normal.png")?;
            let orm = channel(&output, "orm.png")?;
            if [normal.width, normal.height] != [texture.width, texture.height]
                || [orm.width, orm.height] != [texture.width, texture.height]
            {
                return Err("material channel size mismatch".into());
            }
            texture.maps.insert("normal".into(), normal.rgba_base64);
            let pixels = uv::pixels(&orm)?;
            for (index, field) in ["occlusion", "roughness", "metallic"].iter().enumerate() {
                let plane: Vec<u8> = pixels
                    .chunks_exact(4)
                    .flat_map(|p| [p[index], p[index], p[index], 255])
                    .collect();
                texture
                    .maps
                    .insert(field.to_string(), base64::encode(&plane));
            }
            let mut data = serde_json::to_value(texture).map_err(|e| e.to_string())?;
            data.as_object_mut().unwrap().remove("filter");
            data
        };
        edit["command"] = json!("texture_define");
        edit["name"] = json!(name);
        if let Some(expected) = request.get("revision") {
            edit["revision"] = expected.clone();
        }
        self.document.execute_with_inspection(edit, inspect)
    }
}
