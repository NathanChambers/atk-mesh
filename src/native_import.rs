use crate::{
    Mesh, collections,
    geometry::{add, mul},
    mesh_tree::storage,
    objects, rig, vector,
};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

#[derive(Default)]
struct Remap {
    objects: BTreeMap<u64, u64>,
    vertices: BTreeMap<u64, u64>,
    faces: BTreeMap<u64, u64>,
    textures: BTreeMap<String, String>,
}

pub(super) fn import(mesh: &mut Mesh, request: &Value) -> Result<Value, String> {
    let name = request["name"]
        .as_str()
        .filter(|name| !name.trim().is_empty())
        .ok_or("name is required for the imported collection")?;
    if mesh.collections.values().any(|group| group.name == name) {
        return Err(format!("collection {name} already exists"));
    }
    if request.get("session").is_some() {
        return Err(
            "session imports require a managed Mesh editor, use path in offline recipes".into(),
        );
    }

    let path = Path::new(
        request["path"]
            .as_str()
            .ok_or("native workspace path required")?,
    );
    let tag = storage::present(path)
        .then(|| storage::tag(path))
        .transpose()
        .map_err(|e| e.to_string())?;
    let source = storage::open(path).map_err(|e| format!("cannot read native mesh: {e}"))?;
    if let Some(before) = tag {
        let after = storage::tag(path).map_err(|e| e.to_string())?;
        if before != after {
            return Err(
                "source workspace changed during import, check its revision and retry".into(),
            );
        }
    }
    let revision = source.revision();
    if let Some(expected) = request.get("source_revision") {
        if expected.as_u64() != Some(revision) {
            return Err(format!(
                "expected source_revision {expected}, found {revision}"
            ));
        }
    }

    let source = &source.mesh;
    let bone = request.get("bone");
    if source.rig.is_some() && bone.is_none() {
        return Err("source is rigged. Open it as the base or specify a destination bone to bind the rest geometry rigidly".into());
    }
    let translation = request
        .get("value")
        .map(vector)
        .transpose()?
        .unwrap_or([0.; 3]);
    let scale = match request.get("scale") {
        Some(value) => value
            .as_f64()
            .filter(|n| n.is_finite() && *n > 0.)
            .ok_or("scale must be a positive uniform factor")?,
        None => 1.,
    };
    let place = |point| add(mul(point, scale), translation);
    let selected = selected_objects(source, request)?;
    let mut ids = Remap::default();
    for id in selected {
        let object = &source.objects[&id];
        let origin = place(object.origin);
        let label = format!("{name} {}", object.name);
        let target = objects::destination_object(mesh, &json!({"name":label,"origin":origin}))?;
        ids.objects.insert(id, target);

        let mut members = BTreeSet::new();
        for vertex in &object.vertices {
            let position = place(source.vertices[vertex]);
            let created = mesh.add_vertex(position)?;
            ids.vertices.insert(*vertex, created);
            members.insert(created);
            if let Some(color) = source.vertex_colors.get(vertex) {
                mesh.vertex_colors.insert(created, *color);
            }
        }
        let copy = mesh.objects.get_mut(&target).unwrap();
        copy.vertices = members;
        copy.smooth_angle = object.smooth_angle;
        copy.area_weighted = object.area_weighted;
        copy.vertex_color_space = object.vertex_color_space;
    }

    copy_faces(mesh, source, &mut ids, name)?;
    let mut linked = 0;
    for (&id, &target) in &ids.objects {
        if let Some(mut link) = source.objects[&id].instance.clone() {
            link.master = ids.objects[&link.master];
            link.anchor = place(link.anchor);
            link.vertices = link
                .vertices
                .iter()
                .map(|(a, b)| (ids.vertices[a], ids.vertices[b]))
                .collect();
            link.faces = link
                .faces
                .iter()
                .map(|(a, b)| (ids.faces[a], ids.faces[b]))
                .collect();
            mesh.objects.get_mut(&target).unwrap().instance = Some(link);
            linked += 1;
        }
    }
    if let Some(bone) = bone {
        rig::bind_rigid(mesh, ids.vertices.values().copied(), bone)?;
    }

    let objects: Vec<_> = ids.objects.values().copied().collect();
    let collection = create_group(mesh, name, &objects)?;
    let groups = copy_groups(mesh, source, &ids, name)?;
    let mut warnings = vec![
        "Editable snapshot. Source recipes, construction history, controls and reviews stay in the source workspace.",
    ];
    if source.rig.is_some() {
        warnings.push("Rigid attachment replaces the source skin. The destination retains its skeleton and animation.");
    }
    let shader = |model: &Mesh| {
        model
            .default_shader
            .unwrap_or(crate::ModelShader::StandardPbr)
    };
    if shader(source) != shader(mesh)
        || source.modern_material_defaults != mesh.modern_material_defaults
    {
        warnings.push("Material defaults differ. The destination keeps its own shader and defaults. Check the imported appearance under destination lighting.");
    }
    Ok(json!({
        "collection":collection,"objects":objects,"source_revision":revision,
        "object_map":ids.objects,"collection_map":groups,"texture_map":ids.textures,
        "vertices":ids.vertices.len(),"faces":ids.faces.len(),"linked_instances":linked,
        "value":translation,"scale":scale,"bone":bone,"warnings":warnings
    }))
}

fn selected_objects(source: &Mesh, request: &Value) -> Result<BTreeSet<u64>, String> {
    let selected: BTreeSet<u64> = match request.get("objects") {
        Some(value) => serde_json::from_value(value.clone())
            .map_err(|_| "objects must be source object IDs")?,
        None => source.objects.keys().copied().collect(),
    };
    if selected.is_empty() {
        return Err("select at least one source object".into());
    }
    for id in &selected {
        let object = source
            .objects
            .get(id)
            .ok_or_else(|| format!("unknown source object {id}"))?;
        if let Some(link) = &object.instance
            && !selected.contains(&link.master)
        {
            return Err(format!(
                "include source master {} for instance {id}",
                link.master
            ));
        }
    }
    Ok(selected)
}

fn copy_faces(mesh: &mut Mesh, source: &Mesh, ids: &mut Remap, name: &str) -> Result<(), String> {
    for (id, face) in &source.faces {
        if !ids.vertices.contains_key(&face[0]) {
            continue;
        }
        let mapped = face.iter().map(|vertex| ids.vertices[vertex]).collect();
        let target = mesh.add_face(mapped)?;
        ids.faces.insert(*id, target);
        if source.flat_faces.contains(id) {
            mesh.flat_faces.insert(target);
        }
        if let Some(normals) = source.panel_normals.get(id) {
            mesh.panel_normals.insert(target, normals.clone());
        }
        if let Some(region) = source.projection_regions.get(id) {
            mesh.projection_regions.insert(target, *region);
        }
        if let Some(uvs) = source.uvs.get(id) {
            let corners = uvs.iter().map(|(v, uv)| (ids.vertices[v], *uv)).collect();
            mesh.uvs.insert(target, corners);
        }
        if let Some(key) = source.face_textures.get(id) {
            if !ids.textures.contains_key(key) {
                let texture = source.textures.get(key).ok_or("missing source texture")?;
                let mut label = key.clone();
                if mesh
                    .textures
                    .get(key)
                    .is_some_and(|current| current != texture)
                {
                    label = format!("{name} {key}");
                }
                if mesh
                    .textures
                    .get(&label)
                    .is_some_and(|current| current != texture)
                {
                    return Err(format!(
                        "texture {label} already exists, choose a different import name"
                    ));
                }
                mesh.textures
                    .entry(label.clone())
                    .or_insert_with(|| texture.clone());
                ids.textures.insert(key.clone(), label);
            }
            mesh.face_textures.insert(target, ids.textures[key].clone());
        }
    }
    Ok(())
}

fn create_group(mesh: &mut Mesh, name: &str, members: &[u64]) -> Result<u64, String> {
    let result = collections::edit(
        mesh,
        "collection_create",
        &json!({"name":name,"objects":members}),
    )?;
    result["collection"]
        .as_u64()
        .ok_or_else(|| "missing destination collection".into())
}

fn copy_groups(
    mesh: &mut Mesh,
    source: &Mesh,
    ids: &Remap,
    name: &str,
) -> Result<BTreeMap<u64, u64>, String> {
    let mut groups = BTreeMap::new();
    for (id, group) in &source.collections {
        let members: Vec<_> = group
            .objects
            .iter()
            .filter_map(|o| ids.objects.get(o).copied())
            .collect();
        if members.is_empty() {
            continue;
        }
        let label = format!("{name} / {}", group.name);
        let target = create_group(mesh, &label, &members)?;
        groups.insert(*id, target);
    }
    for (object, collection) in &source.primary_collections {
        if let Some(target) = ids.objects.get(object) {
            mesh.primary_collections.insert(*target, groups[collection]);
        }
    }
    Ok(groups)
}
