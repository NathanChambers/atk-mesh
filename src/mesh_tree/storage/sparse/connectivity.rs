//! Managed connectivity rows use the same copy-on-write index as positions.
//! A vertex's incidence list gives the complete fan across patch boundaries.
use super::*;

mod encoding;
use crate::{Mesh, selections::Selection};

#[derive(Serialize, Deserialize)]
pub(in crate::mesh_tree::storage) struct Connectivity {
    pub(super) vertices: Block,
    pub(super) faces: Block,
    last_vertex: u64,
    last_face: u64,
    selection: Option<BTreeSet<u64>>,
}

#[derive(Clone, Serialize, Deserialize)]
struct Vertex {
    object: u64,
    point: [f64; 3],
    incident: BTreeSet<u64>,
}

#[derive(Clone, Serialize, Deserialize, PartialEq)]
struct Face {
    patch: usize,
    ring: Vec<u64>,
    components: BTreeSet<u64>,
}

type Vertices = BTreeMap<u64, Vertex>;
type Faces = BTreeMap<u64, Face>;

fn eligible(mesh: &Mesh) -> bool {
    if !local::supported(mesh) || mesh.faces.is_empty() {
        return false;
    }
    if !mesh.uvs.is_empty() || !mesh.vertex_colors.is_empty() || !mesh.face_textures.is_empty() {
        return false;
    }
    if !mesh.projection_regions.is_empty() || !mesh.surfaces.empty() {
        return false;
    }
    if mesh
        .named_selections
        .values()
        .any(|s| matches!(s, Selection::Edges { .. } | Selection::Path { .. }))
    {
        return false;
    }
    if mesh.faces.values().any(|ring| ring.len() > 512) {
        return false;
    }
    crate::topology::validate_topology(mesh).is_ok()
}

pub(in crate::mesh_tree::storage) fn build(
    file: &mut Log,
    dir: &Path,
    mesh: &Mesh,
) -> Result<Option<Root>> {
    if !eligible(mesh) {
        return Ok(None);
    }
    let mut vertices = Vertices::new();
    let mut faces = Faces::new();
    for (id, object) in &mesh.objects {
        for &v in &object.vertices {
            vertices.insert(
                v,
                Vertex {
                    object: *id,
                    point: mesh.vertices[&v],
                    incident: BTreeSet::new(),
                },
            );
        }
        let base = dir.join(format!("objects/{id}/patches"));
        if !base.try_exists()? {
            continue;
        }
        for folder in fs::read_dir(base)? {
            let folder = folder?;
            let patch = folder.file_name().to_string_lossy().parse()?;
            let text = fs::read_to_string(folder.path().join("faces.tsv"))?;
            for row in text.lines().skip(1) {
                let (key, _) = row.split_once('\t').ok_or("invalid indexed face")?;
                let face = key.parse()?;
                let ring = mesh.faces[&face].clone();
                for v in &ring {
                    vertices
                        .get_mut(v)
                        .ok_or("missing indexed vertex")?
                        .incident
                        .insert(face);
                }
                faces.insert(
                    face,
                    Face {
                        patch,
                        ring,
                        components: BTreeSet::new(),
                    },
                );
            }
        }
    }
    if faces.len() != mesh.faces.len() || vertices.len() != mesh.vertices.len() {
        return Err("incomplete topology index".into());
    }
    for (id, component) in &mesh.components {
        for face in &component.faces {
            faces
                .get_mut(face)
                .ok_or("unknown component face")?
                .components
                .insert(*id);
        }
    }
    if vertices.values().any(|v| v.incident.len() > 512)
        || faces.values().any(|f| f.components.len() > 64)
    {
        return Ok(None);
    }

    let vertices = vertices.into_iter().collect::<Vec<_>>();
    let faces = faces.into_iter().collect::<Vec<_>>();
    let connectivity = Connectivity {
        vertices: rewrite::<5, _>(file, None, 60, &vertices)?,
        faces: rewrite::<5, _>(file, None, 60, &faces)?,
        last_vertex: mesh
            .vertex_id_high_watermark
            .max(vertices.last().unwrap().0),
        last_face: mesh.face_id_high_watermark.max(faces.last().unwrap().0),
        selection: None,
    };
    file.active.sync_data()?;
    Ok(Some(Root::Indexed {
        connectivity,
        coordinates: None,
    }))
}

pub(in crate::mesh_tree::storage) fn restore(
    dir: &Path,
    manifest: &Manifest,
    mesh: &mut Value,
    objects: &mut BTreeMap<u64, Value>,
    vertices: &mut Positions,
    faces: &mut BTreeMap<u64, (u64, Vec<u64>)>,
) -> Result<()> {
    let Some(Root::Indexed {
        connectivity: index,
        ..
    }) = &manifest.positions
    else {
        return Ok(());
    };
    let Some(selection) = &index.selection else {
        return Ok(());
    };

    let mut file = Log::open(dir, manifest, false)?;
    let mut points = Vertices::new();
    let mut rings = Faces::new();
    collect_rows::<5, _>(&mut file, &index.vertices, 60, None, &mut points)?;
    collect_rows::<5, _>(&mut file, &index.faces, 60, None, &mut rings)?;
    let mut owners = BTreeMap::<u64, BTreeSet<u64>>::new();
    for (&id, v) in &points {
        owners.entry(v.object).or_default().insert(id);
        vertices.insert(id, v.point);
    }
    for (id, members) in owners {
        let object = objects.get_mut(&id).ok_or("unknown topology object")?;
        object["vertices"] = json!(members);
    }
    let mut components = BTreeMap::<u64, BTreeSet<u64>>::new();
    for (id, face) in rings {
        let owner = points
            .get(&face.ring[0])
            .ok_or("unknown indexed vertex")?
            .object;
        for component in face.components {
            components.entry(component).or_default().insert(id);
        }
        faces.insert(id, (owner, face.ring));
    }
    for (id, members) in components {
        mesh["components"][id.to_string()]["faces"] = json!(members);
    }
    mesh["selection"] = json!(selection);
    mesh["face_id_high_watermark"] = json!(index.last_face);
    mesh["vertex_id_high_watermark"] = json!(index.last_vertex);
    Ok(())
}

fn lookup<T>(file: &mut Log, block: &Block, ids: &BTreeSet<u64>) -> Result<BTreeMap<u64, T>>
where
    BTreeMap<u64, T>: Page,
{
    let keys = ids.iter().copied().collect::<Vec<_>>();
    let mut rows = BTreeMap::new();
    collect_rows::<5, _>(file, block, 60, Some(&keys), &mut rows)?;
    Ok(rows)
}

struct Neighborhood {
    points: Vertices,
    faces: Faces,
    patches: usize,
}

fn neighborhood(
    file: &mut Log,
    index: &Connectivity,
    object: u64,
    seeds: &BTreeSet<u64>,
) -> Result<Option<Neighborhood>> {
    let seed_rows: Vertices = lookup(file, &index.vertices, seeds)?;
    if seed_rows.len() != seeds.len() || seed_rows.values().any(|v| v.object != object) {
        return Ok(None);
    }
    let incident = seed_rows
        .values()
        .flat_map(|v| v.incident.iter().copied())
        .collect::<BTreeSet<_>>();
    if seed_rows.values().any(|v| v.incident.is_empty()) || incident.is_empty() {
        return Ok(None);
    }
    let faces: Faces = lookup(file, &index.faces, &incident)?;
    let members = faces
        .values()
        .flat_map(|f| f.ring.iter().copied())
        .collect::<BTreeSet<_>>();
    let points: Vertices = lookup(file, &index.vertices, &members)?;
    if faces.len() != incident.len()
        || points.len() != members.len()
        || points.values().any(|v| v.object != object)
    {
        return Err("incomplete topology neighborhood".into());
    }
    let patches = faces
        .values()
        .map(|f| f.patch)
        .collect::<BTreeSet<_>>()
        .len();
    Ok(Some(Neighborhood {
        points,
        faces,
        patches,
    }))
}

impl Neighborhood {
    fn populate(&self, mesh: &mut Mesh) {
        mesh.vertices
            .extend(self.points.iter().map(|(&id, v)| (id, v.point)));
        mesh.faces
            .extend(self.faces.iter().map(|(&id, f)| (id, f.ring.clone())));
    }
}

pub(in crate::mesh_tree::storage) fn load_positions(
    dir: &Path,
    manifest: &Manifest,
    object: u64,
    selected: &BTreeSet<u64>,
    mesh: &mut Mesh,
) -> Result<Option<usize>> {
    let Some(Root::Indexed { connectivity, .. }) = &manifest.positions else {
        return Ok(None);
    };
    if connectivity.selection.is_none() {
        return Ok(None);
    }
    let mut file = Log::open(dir, manifest, false)?;
    let Some(region) = neighborhood(&mut file, connectivity, object, selected)? else {
        return Ok(Some(0));
    };
    region.populate(mesh);
    Ok(Some(region.patches))
}

pub(in crate::mesh_tree::storage) fn update(
    root: &Path,
    args: &[String],
    expected: &str,
) -> Result<Option<Value>> {
    let (mut manifest, dir) = current(root)?;
    let Some(Root::Indexed {
        connectivity: index,
        ..
    }) = &manifest.positions
    else {
        return Ok(None);
    };
    let mut object = None;
    let mut seeds = BTreeSet::new();
    let mut targets = BTreeSet::new();
    for step in args.split(|s| s == "--") {
        let [action, path, first, second, ..] = step else {
            return Ok(None);
        };
        if !operations::topology_action(action) {
            return Ok(None);
        }
        let Some(raw) = path.strip_prefix("objects/") else {
            return Ok(None);
        };
        let id = raw.parse::<u64>()?;
        if object.is_some_and(|other| other != id) {
            return Ok(None);
        }
        object = Some(id);
        if action == "split-edge" {
            seeds.insert(first.parse::<u64>()?);
            seeds.insert(second.parse()?);
        } else {
            targets.insert(first.parse::<u64>()?);
        }
    }

    let object = object.ok_or("missing topology object")?;
    let mut file = Log::open(&dir, &manifest, true)?;
    let targeted: Faces = lookup(&mut file, &index.faces, &targets)?;
    if targeted.len() != targets.len() {
        return Ok(None);
    }
    for face in targeted.values() {
        seeds.extend(&face.ring);
    }
    let Some(region) = neighborhood(&mut file, index, object, &seeds)? else {
        return Ok(None);
    };

    let mut doc = Document::empty();
    doc.revision = manifest.revision.parse()?;
    let mesh = &mut doc.mesh;
    region.populate(mesh);
    sparse::restore(&dir, &manifest, &mut mesh.vertices)?;
    mesh.vertex_id_high_watermark = index.last_vertex;
    mesh.face_id_high_watermark = index.last_face;
    let base = dir.join(format!("objects/{object}"));
    let path = base.join("object.toml");
    check_link(&fs::symlink_metadata(dir.join("objects"))?)?;
    check_link(&fs::symlink_metadata(&base)?)?;
    check_link(&fs::symlink_metadata(&path)?)?;
    let mut summary: Value = toml::from_str(&fs::read_to_string(path)?)?;
    summary["vertices"] = json!(mesh.vertices.keys().collect::<Vec<_>>());
    mesh.objects
        .insert(object, serde_json::from_value(summary)?);
    for (&id, face) in &region.faces {
        for &component in &face.components {
            let row = mesh.components.entry(component).or_insert_with(|| {
                crate::construction::Component {
                    name: component.to_string(),
                    faces: BTreeSet::new(),
                    recipe: None,
                    uv_cap_faces: BTreeSet::new(),
                }
            });
            row.faces.insert(id);
        }
    }

    // A cut at the outer edge of the neighborhood may disconnect an otherwise
    // valid fan. Let the full document decide ambiguous cases.
    let mut receipts = Vec::new();
    let mut parents = BTreeMap::new();
    for step in args.split(|s| s == "--") {
        let previous = doc.mesh.face_id_high_watermark;
        let Ok(receipt) = operations::command(&mut doc, step) else {
            return Ok(None);
        };
        if doc.mesh.face_id_high_watermark > previous {
            let target = step[2].parse::<u64>()?;
            let patch = region
                .faces
                .get(&target)
                .ok_or("missing parent face")?
                .patch;
            for id in previous + 1..=doc.mesh.face_id_high_watermark {
                parents.insert(id, patch);
            }
        }
        receipts.push(receipt);
    }

    let Some(mut writes) = write_region(
        &mut file,
        &mut manifest,
        region,
        object,
        &doc.mesh,
        &parents,
    )?
    else {
        return Ok(None);
    };
    commit(root, expected, &doc, manifest, &dir, &mut file, &mut writes)?;
    Ok(Some(
        json!({"revision":doc.revision(),"operations":receipts,"tree_files":writes}),
    ))
}

// The editor has already executed and validated the command. Persist only
// the affected rows from that document, without executing the request again.
pub(crate) fn save_topology(
    root: &Path,
    doc: &Document,
    request: &Value,
    expected: &str,
) -> Result<bool> {
    let Some(object) = request["object"].as_u64() else {
        return Ok(false);
    };
    let (mut manifest, dir) = current(root)?;
    let Some(Root::Indexed {
        connectivity: index,
        ..
    }) = &manifest.positions
    else {
        return Ok(false);
    };
    if manifest.revision.parse::<u64>()?.checked_add(1) != Some(doc.revision()) {
        return Ok(false);
    }
    let Some(before) = doc.undo.last() else {
        return Ok(false);
    };
    let mut seeds = BTreeSet::new();
    let target = match request["command"].as_str() {
        Some("split_edge") => {
            let Some([a, b]) = request["edge"].as_array().map(Vec::as_slice) else {
                return Ok(false);
            };
            let (Some(a), Some(b)) = (a.as_u64(), b.as_u64()) else {
                return Ok(false);
            };
            seeds.extend([a, b]);
            None
        }
        Some("split_face" | "inset") => request["face"].as_u64(),
        Some("extrude") => {
            let Some([face]) = request["faces"].as_array().map(Vec::as_slice) else {
                return Ok(false);
            };
            face.as_u64()
        }
        _ => return Ok(false),
    };
    if let Some(id) = target {
        let Some(ring) = before.faces.get(&id) else {
            return Ok(false);
        };
        seeds.extend(ring);
    }
    let mut file = Log::open(&dir, &manifest, true)?;
    let Some(region) = neighborhood(&mut file, index, object, &seeds)? else {
        return Ok(false);
    };
    let mut parents = BTreeMap::new();
    if let Some(id) = target {
        let Some(face) = region.faces.get(&id) else {
            return Ok(false);
        };
        for (&added, _) in doc.mesh.faces.range((
            std::ops::Bound::Excluded(index.last_face),
            std::ops::Bound::Unbounded,
        )) {
            parents.insert(added, face.patch);
        }
    }
    let Some(mut writes) = write_region(
        &mut file,
        &mut manifest,
        region,
        object,
        &doc.mesh,
        &parents,
    )?
    else {
        return Ok(false);
    };
    commit(root, expected, doc, manifest, &dir, &mut file, &mut writes)?;
    Ok(true)
}

fn write_region(
    file: &mut Log,
    manifest: &mut Manifest,
    mut region: Neighborhood,
    object: u64,
    mesh: &Mesh,
    parents: &BTreeMap<u64, usize>,
) -> Result<Option<Writes>> {
    let Some(Root::Indexed {
        connectivity: index,
        ..
    }) = &mut manifest.positions
    else {
        return Ok(None);
    };
    let mut changed_vertices = BTreeSet::new();
    let mut changed_faces = Vec::new();
    for (&id, point) in mesh.vertices.range((
        std::ops::Bound::Excluded(index.last_vertex),
        std::ops::Bound::Unbounded,
    )) {
        region.points.insert(
            id,
            Vertex {
                object,
                point: *point,
                incident: BTreeSet::new(),
            },
        );
    }
    let components = region
        .faces
        .values()
        .flat_map(|f| f.components.iter().copied())
        .collect::<BTreeSet<_>>();
    for &id in region.faces.keys().chain(parents.keys()) {
        let Some(ring) = mesh.faces.get(&id) else {
            return Ok(None);
        };
        let old = region.faces.get(&id);
        if old.is_some_and(|face| face.ring == *ring) {
            continue;
        }
        let patch = if let Some(face) = old {
            for v in &face.ring {
                region
                    .points
                    .get_mut(v)
                    .ok_or("missing prior vertex")?
                    .incident
                    .remove(&id);
                changed_vertices.insert(*v);
            }
            face.patch
        } else {
            *parents.get(&id).ok_or("missing patch lineage")?
        };
        for v in ring {
            region
                .points
                .get_mut(v)
                .ok_or("missing updated vertex")?
                .incident
                .insert(id);
            changed_vertices.insert(*v);
        }
        let components = components
            .iter()
            .copied()
            .filter(|key| {
                mesh.components
                    .get(key)
                    .is_some_and(|c| c.faces.contains(&id))
            })
            .collect();
        changed_faces.push((
            id,
            Face {
                patch,
                ring: ring.clone(),
                components,
            },
        ));
    }
    let changes = changed_vertices
        .into_iter()
        .map(|id| (id, region.points.remove(&id).unwrap()))
        .collect::<Vec<_>>();
    if changes.iter().any(|(_, v)| v.incident.len() > 512)
        || changed_faces
            .iter()
            .any(|(_, f)| f.ring.len() > 512 || f.components.len() > 64)
    {
        return Ok(None);
    }
    if changed_faces.is_empty() {
        return Ok(None);
    }
    let start = file.active.metadata()?.len();
    let vertices = if changes.is_empty() {
        index.vertices.clone()
    } else {
        rewrite::<5, _>(file, Some(&index.vertices), 60, &changes)?
    };
    let faces = rewrite::<5, _>(file, Some(&index.faces), 60, &changed_faces)?;
    let written = file.active.metadata()?.len() - start;
    *index = Connectivity {
        vertices,
        faces,
        last_vertex: mesh.vertex_id_high_watermark,
        last_face: mesh.face_id_high_watermark,
        selection: Some(mesh.selection.clone()),
    };
    Ok(Some(Writes {
        written: 1,
        bytes_written: written as usize,
        patches_processed: Some(region.patches),
        ..Writes::default()
    }))
}
