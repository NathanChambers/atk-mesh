//! Predict material transport for selected source faces before baking or exporting.
use crate::{Mesh, responses, uv};
use serde_json::{Value, json};
use std::collections::BTreeMap;

#[derive(Default)]
struct Coverage {
    faces: usize,
    painted_corners: usize,
    corners: usize,
    missing_uvs: usize,
    missing_examples: Vec<u64>,
    mixed_faces: usize,
}

impl Coverage {
    fn include(&mut self, mesh: &Mesh, id: u64) {
        let face = &mesh.faces[&id];
        self.faces += 1;
        self.corners += face.len();
        let first = mesh.vertex_colors.get(&face[0]);
        self.painted_corners += face
            .iter()
            .filter(|v| mesh.vertex_colors.contains_key(*v))
            .count();
        if face.iter().any(|v| mesh.vertex_colors.get(v) != first) {
            self.mixed_faces += 1;
        }
        if !uv::complete(mesh, id) {
            self.missing_uvs += 1;
            if self.missing_examples.len() < 8 {
                self.missing_examples.push(id);
            }
        }
    }

    fn describe(&self, texture: Option<&uv::Texture>, name: Option<&str>) -> Value {
        let mut row = json!({
            "texture":name,"faces":self.faces,
            "painted_corners":self.painted_corners,
            "unpainted_corners":self.corners-self.painted_corners,
            "mixed_vertex_faces":self.mixed_faces,
            "incomplete_uv_faces":self.missing_uvs,
            "incomplete_uv_examples":self.missing_examples,
            "glb_textured_faces":0
        });
        let Some(t) = texture else { return row };
        let mask = t.alpha_cutoff.is_some();
        let mut embedded = vec!["base_color"];
        let mut separate = Vec::new();
        for key in t.maps.keys() {
            if !mask && matches!(key.as_str(), "roughness" | "metallic" | "normal" | "occlusion") {
                embedded.push(key.as_str());
            } else {
                separate.push(key.as_str());
            }
        }
        row["dimensions"] = json!([t.width, t.height]);
        row["filter"] = json!(t.filter.unwrap_or_default());
        row["double_sided"] = json!(t.double_sided);
        row["glb_textured_faces"] = json!(self.faces - self.missing_uvs);
        row["glb"] = json!({
            "alpha_cutoff":t.alpha_cutoff,
            "opacity":t.opacity,
            "mode":if mask {"unlit_mask"} else if t.opacity.is_some() {"blend"} else {"opaque"},
            "channels_if_bound":embedded,
            "export_separately":separate
        });
        if !mask {
            let mut defaults = BTreeMap::new();
            for (key, value) in [("metallic", 0.0), ("roughness", 166.0 / 255.0)] {
                if !t.maps.contains_key(key) {
                    defaults.insert(key, value);
                }
            }
            row["glb"]["defaults"] = json!(defaults);
        }
        row
    }
}

pub(super) fn query(mesh: &Mesh, request: &Value, revision: u64) -> Result<Value, String> {
    let ids = uv::faces(mesh, request)?;
    let linear_objects: Vec<_> = mesh.objects.iter()
        .filter(|(_, object)| object.vertex_color_space == crate::objects::VertexColorSpace::Linear)
        .map(|(id, _)| *id)
        .collect();
    let mut groups = BTreeMap::<Option<&str>, Coverage>::new();
    for &id in &ids {
        let key = mesh.face_textures.get(&id).map(String::as_str);
        groups.entry(key).or_default().include(mesh, id);
    }
    let (offset, limit) = responses::page(request)?;
    let rows: Vec<_> = groups
        .iter()
        .skip(offset)
        .take(limit)
        .map(|(&name, counts)| counts.describe(name.map(|s| mesh.textures[s].as_ref()), name))
        .collect();
    let bound: usize = groups
        .iter()
        .filter(|(name, _)| name.is_some())
        .map(|(_, c)| c.faces)
        .sum();
    let skipped: usize = groups
        .iter()
        .filter(|(name, _)| name.is_some())
        .map(|(_, c)| c.missing_uvs)
        .sum();
    Ok(json!({
        "revision":revision,"faces":ids.len(),"total":groups.len(),"offset":offset,"items":rows,
        "glb":{
            "texture_faces":bound-skipped,"unbound_faces":ids.len()-bound,
            "dropped_for_uv":skipped,
            "base_color":"sRGB RGB, linear alpha for MASK only",
            "normal":"linear tangent space with green inverted for flipped V",
            "metallic_roughness":"linear roughness G / metallic B",
            "vertex_color":"Raw RGB floats copied to linear COLOR_0. Display paint can appear brighter in GLB.",
            "linear_vertex_color_objects":linear_objects
        },
        "face_average_rgb":{
            "ignored_texture_faces":bound,
            "faces_with_color_or_coverage_variation":groups.values().map(|c|c.mixed_faces).sum::<usize>(),
            "fallback_corners":groups.values().map(|c|c.corners-c.painted_corners).sum::<usize>(),
            "policy":"Average display RGB per source polygon. Unpainted corners require a fallback. UV, alpha and all PBR maps are lost."
        }
    }))
}
