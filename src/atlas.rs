use crate::{Mesh, normals, uv};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use uvunwrap::{Density, MeshInput, Options};

#[derive(Default)]
struct Part {
    positions: Vec<[f32; 3]>,
    old_uvs: Vec<[f32; 2]>,
    indices: Vec<u32>,
    corners: Vec<(u64, u64)>,
    polygons: Vec<u32>,
    materials: Vec<u32>,
    splits: Vec<[bool; 3]>,
}

impl Part {
    fn input(&self, existing: bool) -> MeshInput<'_> {
        MeshInput {
            polygons: Some(&self.polygons),
            seams: Some(&self.splits),
            face_materials: Some(&self.materials),
            existing_uvs: existing.then_some(self.old_uvs.as_slice()),
            ..MeshInput::new(&self.positions, &self.indices)
        }
    }
}

pub(super) fn edit(mesh: &mut Mesh, request: &Value, repack: bool) -> Result<Value, String> {
    let faces = uv::faces(mesh, request)?;
    let resolution = request
        .get("resolution")
        .map_or(Some(1024), Value::as_u64)
        .filter(|v| (16..=4096).contains(v))
        .ok_or("resolution must be 16..4096")? as u32;
    let padding = request
        .get("padding")
        .map_or(Some(2), Value::as_u64)
        .filter(|v| *v < u64::from(resolution / 2))
        .ok_or("padding must be below half the resolution")? as u32;
    let axis = request
        .get("cylinder_axis")
        .map(|v| {
            v.as_u64()
                .filter(|x| *x < 3)
                .ok_or("cylinder_axis must be 0, 1 or 2")
        })
        .transpose()?;
    if repack && axis.is_some() {
        return Err("cylinder_axis requires uv_unwrap".into());
    }
    let density = match request.get("texels_per_unit") {
        None => Density::Auto {
            page_size: resolution,
        },
        Some(v) => {
            let scale = v.as_f64().ok_or("expected numeric texels_per_unit")? as f32;
            if !scale.is_finite() || scale <= 0. {
                return Err("texels_per_unit must be positive and finite".into());
            }
            Density::Fixed {
                texels_per_unit: scale,
                page_size: Some(resolution),
            }
        }
    };
    let seams: Vec<[u64; 2]> = request
        .get("seams")
        .map(|v| serde_json::from_value(v.clone()))
        .transpose()
        .map_err(|_| "seams must contain vertex ID pairs")?
        .unwrap_or_default();
    if repack && !seams.is_empty() {
        return Err("uv_pack uses existing UV islands; explicit seams apply to uv_unwrap".into());
    }
    let edge = |a: u64, b: u64| [a.min(b), a.max(b)];
    let seams: BTreeSet<_> = seams.into_iter().map(|[a, b]| edge(a, b)).collect();
    let mut found = BTreeSet::new();
    let owners: BTreeMap<_, _> = mesh
        .objects
        .iter()
        .flat_map(|(id, obj)| obj.vertices.iter().map(move |v| (*v, *id)))
        .collect();
    if axis.is_some() && !seams.is_empty() {
        return Err("cylinder_axis generates its own seams".into());
    }
    // The packer welds coincident vertices within an input. Keep unrelated
    // objects separate, even when they occupy exactly the same position.
    let mut groups = BTreeMap::new();
    for &id in &faces {
        let owner = owners[&mesh.faces[&id][0]];
        groups.entry(owner).or_insert_with(Vec::new).push(id);
    }
    let mut parts = Vec::new();
    for (owner, faces) in groups {
        let cylinder = axis.map(|axis| Cylinder::new(mesh, owner, axis as usize));
        let mut part = Part::default();
        let Part {
            positions,
            old_uvs,
            indices,
            corners,
            polygons,
            materials,
            splits,
        } = &mut part;
        let mut points = BTreeMap::new();
        let mut material_ids = BTreeMap::new();
        for (polygon, &face_id) in faces.iter().enumerate() {
            let face = &mesh.faces[&face_id];
            if repack && !uv::complete(mesh, face_id) {
                return Err(format!("face {face_id} needs complete UVs before packing"));
            }
            let projection = cylinder.as_ref().map(|c| c.project(mesh, face_id));
            let key = (
                mesh.face_textures.get(&face_id),
                projection.as_ref().map(|p| p.0),
            );
            let next_id = material_ids.len() as u32;
            let material = *material_ids.entry(key).or_insert(next_id);
            for i in 0..face.len() {
                let pair = edge(face[i], face[(i + 1) % face.len()]);
                if seams.contains(&pair) {
                    found.insert(pair);
                }
            }
            for tri in normals::triangles(mesh, face) {
                polygons.push(polygon as u32);
                materials.push(material);
                let ids = tri.map(|i| face[i]);
                splits.push(std::array::from_fn(|i| {
                    seams.contains(&edge(ids[i], ids[(i + 1) % 3]))
                }));
                for id in ids {
                    let old = if let Some((_, coords)) = &projection {
                        coords[&id]
                    } else if repack {
                        mesh.uvs[&face_id][&id].map(|v| v as f32)
                    } else {
                        [0.0; 2]
                    };
                    let key = (id, old.map(f32::to_bits));
                    let index = points.entry(key).or_insert_with(|| {
                        let index = positions.len() as u32;
                        positions.push(mesh.vertices[&id].map(|v| v as f32));
                        old_uvs.push(old);
                        index
                    });
                    indices.push(*index);
                    corners.push((face_id, id));
                }
            }
        }
        parts.push(part);
    }
    if found != seams {
        return Err("each seam must be a polygon edge inside the selected faces".into());
    }
    let inputs: Vec<_> = parts
        .iter()
        .map(|part| part.input(repack || axis.is_some()))
        .collect();
    let options = Options {
        density,
        padding,
        ..Options::default()
    };
    let atlas = uvunwrap::generate(&inputs, &options).map_err(|e| format!("UV atlas: {e}"))?;
    if atlas.page_count != 1 {
        return Err(
            "atlas needs multiple pages; reduce padding, increase resolution or select fewer faces"
                .into(),
        );
    }
    let mut generated = BTreeMap::<u64, BTreeMap<u64, [f64; 2]>>::new();
    for (part, out) in parts.iter().zip(&atlas.meshes) {
        for ((face, id), index) in part.corners.iter().copied().zip(&out.indices) {
            let point = out.vertices[*index as usize].uv;
            // Preserve square texels when the packer crops the atlas height.
            let uv = [
                f64::from(point[0]) * f64::from(atlas.width) / f64::from(resolution),
                f64::from(point[1]) * f64::from(atlas.height) / f64::from(resolution),
            ];
            if generated
                .entry(face)
                .or_default()
                .insert(id, uv)
                .is_some_and(|old| old != uv)
            {
                return Err(format!(
                    "face {face} needs an internal UV seam; split or triangulate it first"
                ));
            }
        }
    }
    // Packing replaces the previous projection, including its region.
    for &face in generated.keys() {
        mesh.projection_regions.insert(face, [0., 0., 1., 1.]);
    }
    mesh.uvs.extend(generated);
    Ok(
        json!({"faces":faces.len(),"charts":atlas.chart_count,"resolution":resolution,"padding":padding,"texels_per_unit":atlas.texels_per_unit}),
    )
}

struct Cylinder {
    axis: usize,
    center: [f64; 3],
    radius: f64,
}

impl Cylinder {
    fn new(mesh: &Mesh, owner: u64, axis: usize) -> Self {
        let mut low = [f64::INFINITY; 3];
        let mut high = [f64::NEG_INFINITY; 3];
        for id in &mesh.objects[&owner].vertices {
            let point = mesh.vertices[id];
            for i in 0..3 {
                low[i] = low[i].min(point[i]);
                high[i] = high[i].max(point[i]);
            }
        }
        let center = std::array::from_fn(|i| (low[i] + high[i]) * 0.5);
        let u = (axis + 1) % 3;
        let v = (axis + 2) % 3;
        let radius = (high[u] - low[u] + high[v] - low[v]) * 0.25;
        Self {
            axis,
            center,
            radius,
        }
    }

    fn project(&self, mesh: &Mesh, face: u64) -> (i8, BTreeMap<u64, [f32; 2]>) {
        let normal = crate::appearance_tools::normal(mesh, face);
        let axial = normal[self.axis];
        let cap = if axial.abs() > 0.70710678 * crate::geometry::length(normal) {
            axial.signum() as i8
        } else {
            0
        };
        let mut coords = BTreeMap::new();
        let mut low = f64::INFINITY;
        let mut high = f64::NEG_INFINITY;
        for &id in &mesh.faces[&face] {
            let p = crate::geometry::sub(mesh.vertices[&id], self.center);
            let x = p[(self.axis + 1) % 3];
            let y = p[(self.axis + 2) % 3];
            let angle = y.atan2(x);
            low = low.min(angle);
            high = high.max(angle);
            let uv = if cap == 0 {
                [angle, p[self.axis]]
            } else {
                [x, y * f64::from(cap)]
            };
            coords.insert(id, uv);
        }
        // Unroll across the branch cut before converting arc length to atlas units.
        if cap == 0 {
            for uv in coords.values_mut() {
                if high - low > std::f64::consts::PI && uv[0] < 0. {
                    uv[0] += std::f64::consts::TAU;
                }
                uv[0] *= self.radius;
            }
        }
        (
            cap,
            coords
                .into_iter()
                .map(|(id, p)| (id, p.map(|v| v as f32)))
                .collect(),
        )
    }
}
