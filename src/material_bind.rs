use crate::{Mesh, appearance_tools, command_catalog::tool, diagnostics, uv};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeSet;

pub(super) fn schema() -> Value {
    tool(
        "material_bind",
        "Assign existing baked textures to scoped faces. Supply tile for box mapping in scene units, or use existing UVs.",
        json!({
        "type":"object","properties":{"revision":{"type":"integer"},"clear_tint":{"type":"boolean"},"layers":{"type":"array","items":{"type":"object","properties":{
        "name":{"type":"string"},"objects":{"type":"array","items":{"type":"integer"}},"faces":{"type":"array","items":{"type":"integer"}},"tile":{"type":"number"}
        },"required":["name"],"additionalProperties":false}}},"required":["layers"]}),
    )
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Layer {
    name: String,
    objects: Option<Vec<u64>>,
    faces: Option<Vec<u64>>,
    tile: Option<f64>,
}
pub(super) fn bind(mesh: &mut Mesh, r: &Value) -> Result<Value, String> {
    let layers: Vec<Layer> =
        serde_json::from_value(r["layers"].clone()).map_err(|e| e.to_string())?;
    if !(1..=64).contains(&layers.len()) {
        return Err("expected 1..64 material layers".into());
    }
    let mut names = BTreeSet::new();
    let mut covered = BTreeSet::new();

    for layer in layers {
        if !names.insert(layer.name.clone()) {
            return Err("duplicate material name".into());
        }
        if layer.objects.is_none() && layer.faces.is_none() {
            return Err("specify objects or faces".into());
        }
        let mut scope = json!({});
        if let Some(ids) = &layer.objects {
            scope["objects"] = json!(ids);
        }
        if let Some(ids) = &layer.faces {
            scope["faces"] = json!(ids);
        }
        let faces = diagnostics::faces(mesh, &scope)?;
        if faces.is_empty() {
            return Err(format!("empty material scope: {}", layer.name));
        }
        if !mesh.textures.contains_key(&layer.name) {
            return Err("import material before binding".into());
        }
        if let Some(tile) = layer.tile {
            if tile <= 0. {
                return Err("tile length must be positive".into());
            }
            appearance_tools::edit(
                mesh,
                "uv_project",
                &json!({"faces":faces,"mode":"box","bounds":[[0.,0.,0.],[tile,tile,tile]]}),
            )?;
        } else if faces.iter().any(|id| !uv::complete(mesh, *id)) {
            return Err("missing UVs; supply tile length or unwrap first".into());
        }
        for id in faces {
            mesh.face_textures.insert(id, layer.name.clone());
            covered.insert(id);
        }
    }
    let before = mesh.vertex_colors.len();
    if r["clear_tint"] == true {
        let mut vertices: BTreeSet<_> = covered
            .iter()
            .flat_map(|f| mesh.faces[f].iter().copied())
            .collect();
        for (f, vs) in &mesh.faces {
            if !covered.contains(f) {
                for v in vs {
                    vertices.remove(v);
                }
            }
        }
        mesh.vertex_colors.retain(|id, _| !vertices.contains(id));
    }
    Ok(
        json!({"materials":names,"faces":covered.len(),"removed_tints":before-mesh.vertex_colors.len()}),
    )
}
