use super::*;
use crate::{Mesh, selections::Selection};

pub(super) fn supported(mesh: &Mesh) -> bool {
    if mesh.named_selections.iter().any(|(key, s)| key.starts_with("tree/") &&
        !matches!(s, Selection::Vertices { .. } | Selection::Weighted { .. })) {
        return false;
    }
    if mesh
        .objects
        .values()
        .any(|object| object.instance.is_some())
    {
        return false;
    }
    if mesh.rig.is_some() || !mesh.panel_normals.is_empty() || !mesh.structures.is_empty() {
        return false;
    }
    if !mesh.landmarks.is_empty() || !mesh.form_guides.is_empty() || !mesh.constructions.is_empty()
    {
        return false;
    }
    mesh.surface_controls.is_empty()
}

struct Patch {
    owned: Vec<u64>,
    shared: Vec<(u64, usize)>,
}

pub(super) struct Edit {
    pub(super) version: u64,
    pub(super) objects: usize,
    object: u64,
    patches: BTreeMap<usize, Patch>,
    files: BTreeSet<PathBuf>,
    previews: Mesh,
    original: Option<(BTreeMap<u64, [f64; 3]>, usize)>,
}

pub(super) fn update(root: &Path, args: &[String], expected: &str) -> Result<Option<Value>> {
    let mut object = None;
    let mut keys = BTreeSet::new();
    for step in args.split(|s| s == "--") {
        let [action, path, ..] = step else {
            return Ok(None);
        };
        if !matches!(action.as_str(), "move" | "resize" | "fold" | "tension")
            && !super::super::modeling::local_deform(action, &step[2..]) {
            return Ok(None);
        }
        let path = path.replace('\\', "/");
        let parts: Vec<_> = path.split('/').collect();
        let ["objects", raw, folder, name] = parts.as_slice() else {
            return Ok(None);
        };
        if !matches!(*folder, "selections" | "sections") { return Ok(None); }
        let id = raw.parse::<u64>()?;
        if object.is_some_and(|other| other != id) {
            return Ok(None);
        }
        object = Some(id);
        keys.insert(format!("tree/objects/{id}/{folder}/{name}"));
    }
    let Some((edit, mut doc)) = load(root, object.ok_or("missing object")?, keys, None)? else {
        return Ok(None);
    };
    let receipts = apply(&mut doc, args)?;
    let writes = edit.publish(root, &doc, expected)?;
    Ok(Some(
        json!({"revision":doc.revision(),"operations":receipts,"tree_files":writes}),
    ))
}

pub(crate) fn save_move(
    root: &Path,
    doc: &Document,
    request: &Value,
    expected: &str,
) -> Result<bool> {
    let Some(object) = request["object"].as_u64() else {
        return Ok(false);
    };
    let Some(offsets) = request["offsets"].as_array() else {
        return Ok(false);
    };
    let ids = offsets
        .iter()
        .filter_map(|row| row["vertex"].as_u64())
        .collect::<BTreeSet<_>>();
    if ids.len() != offsets.len() {
        return Ok(false);
    }
    let Some((edit, source)) = load(root, object, BTreeSet::new(), Some(ids))? else {
        return Ok(false);
    };
    if source.revision().checked_add(1) != Some(doc.revision()) {
        return Ok(false);
    }
    edit.publish(root, doc, expected)?;
    Ok(true)
}

fn load(
    root: &Path,
    object: u64,
    keys: BTreeSet<String>,
    ids: Option<BTreeSet<u64>>,
) -> Result<Option<(Edit, Document)>> {
    let (manifest, dir) = current(root)?;
    let Some(saved) = &manifest.index_stamp else {
        return Ok(None);
    };
    let base = dir.join(format!("objects/{object}"));
    let files = if manifest.schema == 5 {
        // Managed reads skip the inventory walk. Check the accessed paths instead.
        for path in [dir.join("objects"), base.clone(), base.join("routes.tsv"), base.join("object.toml"), base.join("patches")] {
            check_link(&fs::symlink_metadata(path)?)?;
        }
        BTreeSet::new()
    } else {
        if *saved != stamp(&dir)? {
            return Ok(None);
        }
        let (files, digest) = inventory(&dir, None)?;
        if digest != manifest.file_set {
            return Err("missing or unexpected mesh tree files".into());
        }
        files
    };

    let mut doc = Document::empty();
    doc.revision = manifest.revision.parse()?;
    let mesh = &mut doc.mesh;
    let mut selected = ids.unwrap_or_default();
    let names = dir.join("named_selections.json");
    let mut previews = Mesh::default();
    if optional_file(&names)? {
        previews.named_selections = serde_json::from_slice(&fs::read(names)?)?;
    }
    for key in keys {
        let Some(selection @ (Selection::Vertices { vertices } | Selection::Weighted { vertices, .. })) =
            previews.named_selections.get(&key)
        else {
            return Ok(None);
        };
        selected.extend(vertices);
        mesh.named_selections.insert(key, selection.clone());
    }

    let indexed = sparse::connectivity::load_positions(&dir, &manifest, object, &selected, mesh)?;
    if indexed == Some(0) {
        return Ok(None);
    }
    let mut patches = BTreeMap::new();
    if indexed.is_none() {
        let routes = fs::read_to_string(base.join("routes.tsv"))?;
        let mut count = 0;
        for line in routes.lines().skip(1) {
            let mut fields = line.split('\t');
            let first = fields
                .next()
                .ok_or("missing first vertex")?
                .parse::<u64>()?;
            let last = fields.next().ok_or("missing last vertex")?.parse::<u64>()?;
            if last < first {
                return Err("invalid vertex range".into());
            }
            let hits = selected.range(first..=last).count();
            if hits == 0 {
                continue;
            }
            count += hits;
            for raw in fields.next().ok_or("missing routes")?.split_whitespace() {
                let patch = raw.parse::<usize>()?;
                if let std::collections::btree_map::Entry::Vacant(entry) = patches.entry(patch) {
                    let path = base.join(format!("patches/{patch:06}"));
                    entry.insert(read_patch(&path, mesh, manifest.schema == 5)?);
                }
            }
        }
        // Loose vertices and selections spanning objects need the full document.
        if count != selected.len() || patches.is_empty() {
            return Ok(None);
        }
    }
    let mut summary: Value = toml::from_str(&fs::read_to_string(base.join("object.toml"))?)?;
    let members: BTreeSet<_> = mesh.vertices.keys().copied().collect();
    if !selected.is_subset(&members) {
        return Err("incomplete vertex routes".into());
    }
    summary["vertices"] = json!(members);
    mesh.objects
        .insert(object, serde_json::from_value(summary)?);

    if manifest.schema == 5 {
        sparse::restore(&dir, &manifest, &mut mesh.vertices)?;
        let processed = indexed.unwrap_or(patches.len());
        let edit = Edit {
            version: manifest.version,
            objects: manifest.objects,
            object,
            patches,
            files,
            previews,
            original: Some((mesh.vertices.clone(), processed)),
        };
        return Ok(Some((edit, doc)));
    }

    let prefix = format!("tree/objects/{object}/");
    previews.named_selections.retain(|key,selection|{
        let Some(("selections"|"sections",name))=key.strip_prefix(&prefix).and_then(|s|s.split_once('/')) else {return false};
        if !operations::valid_name(name) {return false}
        matches!(selection,Selection::Vertices{vertices}|Selection::Weighted{vertices,..} if vertices.iter().any(|v|selected.contains(v)))
    });
    for key in previews.named_selections.keys() {
        let path = dir.join(&key[5..]).join("vertices.tsv");
        if !files.contains(&path) {
            return Ok(None);
        }
        let text = fs::read_to_string(path)?;
        previews.vertices.extend(parse_vertices(key, &text)?);
    }
    let edit = Edit {
        version: manifest.version,
        objects: manifest.objects,
        object,
        patches,
        files,
        previews,
        original: None,
    };
    Ok(Some((edit, doc)))
}

fn optional_file(path: &Path) -> Result<bool> {
    match fs::symlink_metadata(path) {
        Ok(meta) => {
            check_link(&meta)?;
            Ok(true)
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error.into()),
    }
}

fn read_patch(path: &Path, mesh: &mut Mesh, managed: bool) -> Result<Patch> {
    if managed {
        check_link(&fs::symlink_metadata(path)?)?;
        check_link(&fs::symlink_metadata(path.join("vertices.tsv"))?)?;
        check_link(&fs::symlink_metadata(path.join("faces.tsv"))?)?;
    }
    let text = fs::read_to_string(path.join("vertices.tsv"))?;
    let rows = parse_vertices("vertices", &text)?;
    let owned = rows.iter().map(|row| row.0).collect();
    mesh.vertices.extend(rows);
    let mut shared = Vec::new();
    let file = path.join("shared.tsv");
    if optional_file(&file)? {
        let text = fs::read_to_string(file)?;
        for line in text.lines().skip(1) {
            let mut fields = line.split('\t');
            let id = fields.next().ok_or("missing shared vertex")?.parse()?;
            let mut point = [0.; 3];
            for x in &mut point {
                *x = fields.next().ok_or("missing coordinate")?.parse()?;
            }
            let owner = fields.next().ok_or("missing owner")?.parse()?;
            shared.push((id, owner));
            mesh.vertices.insert(id, point);
        }
    }
    let faces = fs::read_to_string(path.join("faces.tsv"))?;
    for row in faces.lines().skip(1) {
        let (id, vertices) = row.split_once('\t').ok_or("invalid face")?;
        let ring = vertices
            .split_whitespace()
            .map(str::parse::<u64>)
            .collect::<std::result::Result<Vec<_>, _>>()?;
        if ring.len() < 3 || ring.iter().any(|v| !mesh.vertices.contains_key(v)) {
            return Err("invalid patch references".into());
        }
        mesh.faces.insert(id.parse()?, ring);
    }
    Ok(Patch { owned, shared })
}

impl Edit {
    fn publish(&self, root: &Path, doc: &Document, expected: &str) -> Result<Writes> {
        if let Some((original, processed)) = &self.original {
            return sparse::publish(root, expected, doc, original, *processed);
        }
        publish_generation(root, doc, None, Some(expected), Some(self), 0, Creation::Native)
    }

    pub(super) fn write(&self, tree: &mut Tree<'_>, doc: &Document) -> Result<()> {
        let previous = tree.previous.ok_or("missing active tree")?;
        tree.writes.patches_processed = Some(self.patches.len());
        let base = format!("objects/{}", self.object);
        let index = format!("{base}/patches.tsv");
        let text = fs::read_to_string(previous.join(&index))?;
        let mut rows = String::new();
        for (i, line) in text.lines().enumerate() {
            let mut fields: Vec<_> = line.split('\t').collect();
            if i > 0
                && let Some(patch) = self.patches.get(&fields[0].parse::<usize>()?)
            {
                let path = format!(
                    "{base}/patches/{}",
                    fields[0].parse::<usize>().map(|id| format!("{id:06}"))?
                );
                let bounds = patch.write(tree, &path, &doc.mesh)?;
                if fields.len() != 11 {
                    return Err("invalid patch index".into());
                }
                fields.splice(4..10, bounds.iter().map(String::as_str));
                rows.push_str(&fields.join("\t"));
            } else {
                rows.push_str(line);
            }
            rows.push('\n');
        }
        tree.write(&index, rows.as_bytes())?;

        let mut previews = self.previews.clone();
        for (id, point) in &mut previews.vertices {
            if let Some(position) = doc.mesh.vertices.get(id) {
                *point = *position;
            }
        }
        let members = previews.vertices.keys().copied().collect();
        tree.selections(&base, &previews, &members)?;

        tree.reuse_remaining(&self.files)
    }
}

impl Patch {
    fn write(&self, tree: &mut Tree<'_>, path: &str, mesh: &Mesh) -> Result<Vec<String>> {
        let mut vertices = String::from("id\tx\ty\tz\n");
        for id in &self.owned {
            let [x, y, z] = mesh.vertices[id];
            vertices.push_str(&format!("{id}\t{x}\t{y}\t{z}\n"));
        }
        tree.write(&format!("{path}/vertices.tsv"), vertices.as_bytes())?;
        if !self.shared.is_empty() {
            let mut rows = String::from("id\tx\ty\tz\towner\n");
            for (id, owner) in &self.shared {
                let [x, y, z] = mesh.vertices[id];
                rows.push_str(&format!("{id}\t{x}\t{y}\t{z}\t{owner:06}\n"));
            }
            tree.write(&format!("{path}/shared.tsv"), rows.as_bytes())?;
        }
        let mut ids = self.owned.clone();
        ids.extend(self.shared.iter().map(|row| row.0));
        let bounds = operations::bounds(mesh, &ids);
        Ok(bounds
            .into_iter()
            .flatten()
            .map(|x| x.to_string())
            .collect())
    }
}
