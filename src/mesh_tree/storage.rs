//! Native, self-contained mesh workspaces. Only the manifest publishes a generation.
use super::{Layout, Result, Tree, collect, operations, parse_vertices};
use crate::{Document, session::Session};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

mod local;
mod sparse;

pub const ENTRY: &str = "mesh.toml";

#[derive(Serialize, Deserialize)]
struct Manifest {
    schema: u32,
    version: u64,
    revision: String,
    generation: String,
    objects: usize,
    file_set: String,
    #[serde(default)]
    index_stamp: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    positions: Option<sparse::Root>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    rotation: Option<sparse::rotation::Rotation>,
}

pub fn present(root: &Path) -> bool {
    match fs::symlink_metadata(root.join(ENTRY)) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => false,
        _ => true,
    }
}

pub fn entry(root: &Path) -> PathBuf {
    root.join(if present(root) { ENTRY } else { "project.json" })
}

pub(super) fn check_link(meta: &fs::Metadata) -> Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if meta.file_attributes() & 0x400 != 0 {
            return Err("mesh tree reparse points are not allowed".into());
        }
    }
    if meta.is_symlink() {
        return Err("mesh tree links are not allowed".into());
    }
    Ok(())
}

fn current(root: &Path) -> Result<(Manifest, PathBuf)> {
    let path = root.join(ENTRY);
    check_link(&fs::symlink_metadata(&path)?)?;
    let manifest: Manifest = toml::from_str(&fs::read_to_string(path)?)?;
    if !matches!(manifest.schema, 4 | 5)
        || (manifest.schema == 4 && (manifest.positions.is_some() || manifest.rotation.is_some()))
        || manifest.generation.parse::<u128>()?.to_string() != manifest.generation
    {
        return Err("invalid mesh manifest or unsupported schema".into());
    }
    let dir = root.join(format!("tree-{}", manifest.generation));
    check_link(&fs::symlink_metadata(&dir)?)?;
    Ok((manifest, dir))
}

fn inventory(root: &Path, rotation: Option<sparse::rotation::Rotation>) -> Result<(BTreeSet<PathBuf>, String)> {
    let mut files = BTreeSet::new();
    collect(root, &mut files)?;
    // The secondary slot is reserved by the manifest, outside the immutable
    // base inventory, so older generations can rotate without being rebuilt.
    if let Some(state) = rotation {
        let present = files.remove(&root.join(sparse::rotation::SECOND));
        if !present && state.requires_second() {
            return Err("missing secondary sparse log".into());
        }
    }
    let mut digest = Sha256::new();
    for path in &files {
        digest.update(
            path.strip_prefix(root)?
                .to_str()
                .ok_or("invalid tree path")?
                .replace('\\', "/"),
        );
        digest.update([0]);
    }
    Ok((files, format!("{:x}", digest.finalize())))
}

pub fn tag(root: &Path) -> Result<String> {
    let (manifest, dir) = current(root)?;
    let mut hash = DefaultHasher::new();
    if manifest.schema == 4 {
        stamp(&dir)?.hash(&mut hash);
    }
    fs::read(root.join(ENTRY))?.hash(&mut hash);
    Ok(format!("W/\"{:016x}\"", hash.finish()))
}

fn stamp(dir: &Path) -> Result<String> {
    let mut hash = DefaultHasher::new();
    let mut pending = vec![dir.to_owned()];
    let mut metadata = BTreeMap::new();
    while let Some(folder) = pending.pop() {
        for item in fs::read_dir(folder)? {
            let item = item?;
            let meta = item.metadata()?;
            check_link(&meta)?;
            if meta.is_dir() {
                pending.push(item.path());
            } else {
                metadata.insert(
                    item.path().strip_prefix(dir)?.to_owned(),
                    (meta.len(), meta.modified()?),
                );
            }
        }
    }
    metadata.hash(&mut hash);
    Ok(format!("W/\"{:016x}\"", hash.finish()))
}

#[derive(Default, Serialize)]
pub(crate) struct Writes {
    written: usize,
    reused: usize,
    bytes_written: usize,
    copied: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    maintenance_bytes: Option<u64>,
    pub(super) patches_processed: Option<usize>,
    pub(super) patches_repartitioned: Option<usize>,
}

impl Writes {
    fn reuse(&mut self, file: &Path, dest: &Path) -> std::io::Result<()> {
        if dest.try_exists()? {
            return Ok(());
        }
        fs::create_dir_all(dest.parent().unwrap())?;
        if fs::hard_link(file, dest).is_ok() {
            self.reused += 1;
        } else {
            let mut output = fs::File::create_new(dest)?;
            let bytes = std::io::copy(&mut fs::File::open(file)?, &mut output)?;
            self.copied += 1;
            self.written += 1;
            self.bytes_written += bytes as usize;
        }
        Ok(())
    }
}

impl Tree<'_> {
    pub(super) fn reuse(&mut self, file: &Path) -> Result<()> {
        let previous = self.previous.ok_or("missing active tree")?;
        let dest = self.root.join(file.strip_prefix(previous)?);
        self.writes.reuse(file, &dest)?;
        Ok(())
    }

    fn reuse_remaining(&mut self, files: &BTreeSet<PathBuf>) -> Result<()> {
        if files.len() < 32 {
            for file in files {
                self.reuse(file)?;
            }
            return Ok(());
        }

        // Edits are staged first. Workers visit disjoint paths and finish before publication.
        let previous = self.previous.ok_or("missing active tree")?;
        let root = self.root;
        let paths: Vec<_> = files.iter().collect();
        let workers = std::thread::available_parallelism().map_or(1, usize::from).min(4);
        let chunk_size = paths.len().div_ceil(workers);
        std::thread::scope(|scope| -> Result<()> {
            let mut jobs = Vec::new();
            for chunk in paths.chunks(chunk_size) {
                let job = std::thread::Builder::new().spawn_scoped(scope, move || {
                    let mut writes = Writes::default();
                    for file in chunk {
                        let relative = file.strip_prefix(previous).map_err(std::io::Error::other)?;
                        writes.reuse(file, &root.join(relative))?;
                    }
                    Ok::<_, std::io::Error>(writes)
                })?;
                jobs.push(job);
            }

            for job in jobs {
                let writes = job.join().map_err(|_| "mesh file reuse worker panicked")??;
                self.writes.written += writes.written;
                self.writes.bytes_written += writes.bytes_written;
                self.writes.reused += writes.reused;
                self.writes.copied += writes.copied;
            }
            Ok(())
        })
    }

    // The active generation must remain readable until the manifest switches.
    // Never open a linked destination for writing, even on fallback.
    pub(super) fn write(&mut self, relative: &str, bytes: &[u8]) -> Result<()> {
        use std::io::Write;
        let dest = self.root.join(relative);
        fs::create_dir_all(dest.parent().unwrap())?;
        if let Some(previous) = self.previous {
            let old = previous.join(relative);
            match fs::symlink_metadata(&old) {
                Ok(meta) => {
                    check_link(&meta)?;
                    if meta.len() == bytes.len() as u64 && fs::read(&old)? == bytes {
                        if fs::hard_link(&old, &dest).is_ok() {
                            self.writes.reused += 1;
                            return Ok(());
                        }
                        self.writes.copied += 1;
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(e.into()),
            }
        }
        fs::File::create_new(dest)?.write_all(bytes)?;
        self.writes.written += 1;
        self.writes.bytes_written += bytes.len();
        Ok(())
    }
}

fn write_fields(tree: &mut Tree<'_>, mut mesh: Value) -> Result<()> {
    let fields = mesh.as_object_mut().ok_or("missing mesh")?;
    for key in ["vertices", "faces", "objects"] {
        fields.remove(key);
    }
    let mut properties = toml::Table::new();
    for (key, value) in fields {
        if value.is_boolean() || value.is_string() || value.as_i64().is_some() {
            properties.insert(key.clone(), toml::Value::try_from(value.clone())?);
        } else if matches!(key.as_str(), "uvs" | "face_textures" | "vertex_colors") {
            let mut rows = String::from("id\tvalue\n");
            for (id, row) in value.as_object().ok_or("invalid mesh attribute")? {
                rows.push_str(&format!("{id}\t{row}\n"));
            }
            tree.write(&format!("{key}.tsv"), rows.as_bytes())?;
        } else {
            tree.write(&format!("{key}.json"), &serde_json::to_vec(value)?)?;
        }
    }
    tree.write("properties.toml", toml::to_string(&properties)?.as_bytes())?;
    Ok(())
}

fn read_field(mesh: &mut Value, path: &Path) -> Result<()> {
    let key = path
        .file_stem()
        .and_then(|v| v.to_str())
        .ok_or("invalid field")?;
    let text = fs::read_to_string(path)?;
    let value = if path.extension().is_some_and(|s| s == "tsv") {
        let mut values = serde_json::Map::new();
        let mut lines = text.lines();
        if lines.next() != Some("id\tvalue") {
            return Err("invalid attribute header".into());
        }
        for line in lines {
            let (id, item) = line.split_once('\t').ok_or("invalid attribute")?;
            if values
                .insert(id.parse::<u64>()?.to_string(), serde_json::from_str(item)?)
                .is_some()
            {
                return Err("duplicate attribute ID".into());
            }
        }
        Value::Object(values)
    } else {
        serde_json::from_str(&text)?
    };
    if mesh.get(key).is_some() {
        return Err("duplicate mesh field".into());
    }
    mesh[key] = value;
    Ok(())
}

fn read_tree(root: &Path) -> Result<Value> {
    let (manifest, dir) = current(root)?;
    let (files, digest) = inventory(&dir, manifest.rotation)?;
    if digest != manifest.file_set {
        return Err("missing or unexpected mesh tree files".into());
    }
    let mut mesh: Value = toml::from_str(&fs::read_to_string(dir.join("properties.toml"))?)?;
    let mut vertices = BTreeMap::new();
    let mut faces = BTreeMap::new();
    let mut objects = BTreeMap::new();
    let mut members: BTreeMap<u64, BTreeSet<u64>> = BTreeMap::new();
    let mut counts: BTreeMap<u64, usize> = BTreeMap::new();
    for path in files {
        let rel = path
            .strip_prefix(&dir)?
            .to_str()
            .ok_or("invalid mesh path")?
            .replace('\\', "/");
        let parts: Vec<_> = rel.split('/').collect();
        match parts.as_slice() {
            ["properties.toml"] | ["objects", "index.tsv"] => {}
            [sparse::LOG] if manifest.schema == 5 => {}
            [_] => read_field(&mut mesh, &path)?,
            ["objects", id, "object.toml"] => {
                let mut object: Value = toml::from_str(&fs::read_to_string(&path)?)?;
                let review = path.with_file_name("review.json");
                if review.is_file() {
                    object["review"] = serde_json::from_slice(&fs::read(review)?)?;
                }
                objects.insert(id.parse::<u64>()?, object);
            }
            ["objects", id, "patches", _, "vertices.tsv"] | ["objects", id, "loose", _] => {
                let group = members.entry(id.parse()?).or_default();
                for (v, p) in parse_vertices(&rel, &fs::read_to_string(path)?)? {
                    if vertices.insert(v, p).is_some() {
                        return Err(format!("duplicate vertex {v}").into());
                    }
                    group.insert(v);
                }
            }
            ["objects", id, "patches", _, "faces.tsv"] => {
                let text = fs::read_to_string(path)?;
                let mut lines = text.lines();
                if lines.next() != Some("id\tvertices") {
                    return Err("invalid face header".into());
                }
                let owner = id.parse::<u64>()?;
                for line in lines {
                    let (face, row) = line.split_once('\t').ok_or("invalid face")?;
                    let ids = row
                        .split_whitespace()
                        .map(str::parse::<u64>)
                        .collect::<std::result::Result<Vec<_>, _>>()?;
                    if ids.len() < 3 || faces.insert(face.parse::<u64>()?, (owner, ids)).is_some() {
                        return Err("invalid or duplicate face".into());
                    }
                    *counts.entry(owner).or_default() += 1;
                }
            }
            _ => {} // Neighbour links, bounds and selection previews are derived.
        }
    }
    if objects.len() != manifest.objects {
        return Err("missing object".into());
    }
    for (owner, row) in faces.values() {
        if !members
            .get(owner)
            .is_some_and(|set| row.iter().all(|v| set.contains(v)))
        {
            return Err(format!("invalid vertex reference in object {owner}").into());
        }
    }
    for (id, obj) in &mut objects {
        let ids = members.remove(id).unwrap_or_default();
        let fields = obj.as_object_mut().ok_or("invalid object")?;
        if fields.remove("vertex_count") != Some(json!(ids.len()))
            || fields.remove("face_count") != Some(json!(counts.remove(id).unwrap_or_default()))
        {
            return Err(format!("object {id} geometry count mismatch").into());
        }
        obj["vertices"] = json!(ids);
    }
    if !members.is_empty() || !counts.is_empty() {
        return Err("orphaned geometry".into());
    }
    sparse::connectivity::restore(&dir, &manifest, &mut mesh, &mut objects, &mut vertices, &mut faces)?;
    sparse::restore(&dir, &manifest, &mut vertices)?;
    mesh["vertices"] = json!(vertices);
    mesh["faces"] = json!(
        faces
            .into_iter()
            .map(|(id, (_, row))| (id, row))
            .collect::<BTreeMap<_, _>>()
    );
    mesh["objects"] = json!(objects);
    Ok(json!({"version":manifest.version,"revision":manifest.revision.parse::<u64>()?,"mesh":mesh}))
}

pub fn source(root: &Path) -> Result<String> {
    if present(root) {
        Ok(serde_json::to_string(&read_tree(root)?)?)
    } else {
        let path = root.join("project.json");
        check_link(&fs::symlink_metadata(&path)?)?;
        Ok(fs::read_to_string(path)?)
    }
}

pub(crate) fn publish(root: &Path, doc: &Document, mesh: Value) -> Result<()> {
    publish_checked(root, doc, mesh, None, 0).map(|_| ())
}

pub(crate) fn publish_checked(
    root: &Path,
    doc: &Document,
    mesh: Value,
    expected: Option<&str>,
    topology_steps: usize,
) -> Result<Writes> {
    publish_generation(root, doc, Some(mesh), expected, None, topology_steps, Creation::Native)
}

enum Creation<'a> {
    Native,
    Sparse,
    Legacy(&'a str),
}

pub(crate) fn migrate_legacy(root: &Path, doc: &Document, original: &str) -> Result<()> {
    let mesh = Session::tree_mesh(root, doc)?;
    let creation = Creation::Legacy(original);
    publish_generation(root, doc, Some(mesh), None, None, 0, creation)?;
    Ok(())
}

fn publish_generation(
    root: &Path,
    doc: &Document,
    mesh: Option<Value>,
    expected: Option<&str>,
    local: Option<&local::Edit>,
    topology_steps: usize,
    creation: Creation<'_>,
) -> Result<Writes> {
    let previous = if present(root) {
        Some(current(root)?)
    } else {
        None
    };
    let create_sparse = matches!(creation, Creation::Sparse);
    let managed = previous.as_ref().map_or(create_sparse, |(manifest, _)| manifest.schema == 5);
    let generation = SystemTime::now()
        .duration_since(UNIX_EPOCH)?
        .as_nanos()
        .to_string();
    let dir = root.join(format!("tree-{generation}"));
    fs::create_dir(&dir)?;
    let temp = dir.with_extension("tmp");
    let mut stage = Stage {
        dir: &dir,
        temp: None,
        committed: false,
    };
    let mut before = None;
    if !managed
        && topology_steps > 0
        && topology_steps <= doc.undo.len()
        && let Some((manifest, path)) = &previous
        && let Some(saved) = &manifest.index_stamp
        && manifest
            .revision
            .parse::<u64>()?
            .checked_add(topology_steps as u64)
            == Some(doc.revision())
        && *saved == stamp(path)?
        && let Some(source) = doc.undo.get(doc.undo.len() - topology_steps)
        && source
            .faces
            .keys()
            .all(|id| doc.mesh.faces.contains_key(id))
        && source
            .vertices
            .iter()
            .all(|(id, p)| doc.mesh.vertices.get(id) == Some(p))
    {
        before = Some(source);
    }
    let mut tree = Tree {
        before,
        root: &dir,
        remaining: None,
        previous: previous.as_ref().map(|(_, dir)| dir.as_path()),
        writes: Writes::default(),
        indexed: true,
        layout: Layout::Patches,
    };
    if let Some(edit) = local {
        edit.write(&mut tree, doc)?;
    } else {
        tree.objects(doc)?;
        for (id, object) in &doc.mesh.objects {
            if !object.review.is_empty() {
                tree.write(
                    &format!("objects/{id}/review.json"),
                    &serde_json::to_vec(&object.review)?,
                )?;
            }
        }
        write_fields(&mut tree, mesh.ok_or("missing full mesh")?)?;
    }
    let mut positions = None;
    let mut rotation = None;
    if managed {
        let mut log = sparse::rotation::Log::create(&dir)?;
        positions = sparse::connectivity::build(&mut log, &dir, &doc.mesh)?;
        let size = log.active.metadata()?.len();
        rotation = Some(sparse::rotation::Rotation::new(size));
        tree.writes.bytes_written += size as usize;
        tree.writes.written += 1;
    }
    let writes = tree.writes;
    let manifest = Manifest {
        schema: if managed { 5 } else { 4 },
        positions,
        rotation,
        version: local.map_or_else(|| doc.project_version(), |edit| edit.version),
        index_stamp: if local.is_some() || local::supported(&doc.mesh) {
            Some(if managed { "managed".to_owned() } else { stamp(&dir)? })
        } else {
            None
        },
        revision: doc.revision().to_string(),
        generation,
        objects: local.map_or(doc.mesh.objects.len(), |edit| edit.objects),
        file_set: inventory(&dir, rotation)?.1,
    };
    if let Some(expected) = expected {
        if tag(root)? != expected {
            return Err("mesh changed during save; reopen the workspace".into());
        }
    } else if let Creation::Legacy(original) = creation {
        if present(root) || source(root)? != original {
            return Err("workspace changed during migration, reopen before editing".into());
        }
    } else if present(root) || root.join("project.json").try_exists()? {
        return Err("cannot initialize over an existing mesh".into());
    }
    use std::io::Write;
    let mut file = fs::File::create_new(&temp)?;
    stage.temp = Some(&temp);
    file.write_all(toml::to_string(&manifest)?.as_bytes())?;
    drop(file);
    Session::replace_recording(&temp, &root.join(ENTRY))?;
    stage.committed = true;
    // Retire only a complete generation belonging to the manifest we replaced.
    // Extra files or links leave it intact for manual recovery.
    if let Some((old, path)) = previous
        && let Ok((_, digest)) = inventory(&path, old.rotation)
        && old.file_set == digest
        && path != dir
    {
        let _ = fs::remove_dir_all(path);
    }
    Ok(writes)
}

struct Stage<'a> {
    dir: &'a Path,
    temp: Option<&'a Path>,
    committed: bool,
}
impl Drop for Stage<'_> {
    fn drop(&mut self) {
        if !self.committed {
            if let Some(temp) = self.temp {
                let _ = fs::remove_file(temp);
            }
            let _ = fs::remove_dir_all(self.dir);
        }
    }
}

pub fn open(root: &Path) -> Result<Document> {
    let project = if present(root) {
        let mut project = read_tree(root)?;
        Session::expand_textures(root, &mut project)?;
        project
    } else {
        Session::workspace_value(root, &source(root)?)?
    };
    Document::from_saved_value(project)
}

fn apply(doc: &mut Document, args: &[String]) -> Result<Vec<Value>> {
    let mut receipts = Vec::new();
    if !args.is_empty() {
        for step in args.split(|s| s == "--") {
            receipts.push(operations::command(doc, step)?);
        }
    }
    Ok(receipts)
}

pub fn update(root: &Path, args: &[String]) -> Result<Value> {
    if !present(root) || args.is_empty() {
        return Err("tree update requires a native workspace and operations".into());
    }
    let _lock = Session::lock_workspace(root)?;
    let expected = tag(root)?;
    if args.iter().any(|a| a == "--preview") {
        let mut doc = open(root)?;
        let filtered: Vec<_> = args.iter().filter(|a| *a != "--preview").cloned().collect();
        if filtered.is_empty() {
            return Err("preview requires an operation".into());
        }
        let receipts = apply(&mut doc, &filtered)?;
        return Ok(json!({"published":false,"operations":receipts}));
    }
    if operations::topology_action(&args[0])
        && let Some(result) = sparse::connectivity::update(root, args, &expected)?
    {
        return Ok(result);
    }
    if let Some(result) = local::update(root, args, &expected)? {
        return Ok(result);
    }
    let mut doc = open(root)?;
    let initial = doc.revision();
    let receipts = apply(&mut doc, args)?;
    if initial == doc.revision()
        && args
            .split(|x| x == "--")
            .all(|step| step[0].starts_with("inspect-") || step[0]=="clip-sample")
    {
        return Ok(json!({"published":false,"operations":receipts}));
    }
    let mesh = Session::tree_mesh(root, &doc)?;
    let topology = args
        .split(|s| s == "--")
        .all(|step| operations::topology_action(&step[0]));
    let steps = if topology { receipts.len() } else { 0 };
    let writes = publish_checked(root, &doc, mesh, Some(&expected), steps)?;
    Ok(json!({"revision":doc.revision(),"operations":receipts,"tree_files":writes}))
}

pub(crate) use local::save_move;
pub(crate) use sparse::connectivity::save_topology;

pub fn create_sparse(root: &Path, dest: &Path) -> Result<Value> {
    let doc = open(root)?;
    fs::create_dir_all(dest.parent().unwrap_or(Path::new(".")))?;
    fs::create_dir(dest)?;
    let mesh = Session::tree_mesh(dest, &doc)?;
    publish_generation(dest, &doc, Some(mesh), None, None, 0, Creation::Sparse)?;
    Ok(json!({"revision":doc.revision(),"objects":doc.mesh.objects.len(),"schema":5}))
}

pub fn lod(master: &Document, dest: &Path, target: usize, reunwrap: bool, protect: &[u64]) -> Result<Value> {
    let mut doc = Document {
        mesh: master.mesh.clone(),
        revision: master.revision(),
        ..Document::empty()
    };
    if reunwrap {
        if !doc.mesh.face_textures.is_empty() {
            return Err("reunwrap before binding textures".into());
        }
        doc.mesh.uvs.clear();
        doc.mesh.projection_regions.clear();
    }
    let mut args = vec!["decimate".into(),"objects".into(),"--target".into(),target.to_string()];
    if !protect.is_empty() {
        args.extend(["--protect".into(), serde_json::to_string(protect)?]);
    }
    if reunwrap {
        args.extend(["--","uv-unwrap","objects","--resolution","2048","--padding","4"].map(String::from));
    }
    let receipts = apply(&mut doc, &args)?;
    Session::create_tree(dest, &doc)?;
    Ok(json!({"revision":doc.revision(),"objects":doc.mesh.objects.len(),"operations":receipts}))
}

pub fn revise(root: &Path, dest: &Path, args: &[String]) -> Result<Value> {
    let mut doc = open(root)?;
    let receipts = apply(&mut doc, args)?;
    Session::create_tree(dest, &doc)?;
    Ok(json!({"revision":doc.revision(),"objects":doc.mesh.objects.len(),"operations":receipts}))
}
pub fn branch(root: &Path, dest: &Path) -> Result<Value> {
    let _lock = Session::lock_workspace(root)?;
    let parent = json!({"root":root.canonicalize()?,"tag":tag(root)?});
    let result = revise(root, dest, &[])?;
    fs::write(dest.join("branch.json"), serde_json::to_vec(&parent)?)?;
    Ok(result)
}

pub fn promote(candidate: &Path, root: &Path) -> Result<Value> {
    let parent: Value = serde_json::from_slice(&fs::read(candidate.join("branch.json"))?)?;
    if parent["root"] != json!(root.canonicalize()?) {
        return Err("branch belongs to another workspace".into());
    }
    let _lock = Session::lock_workspace(root)?;
    let _candidate = Session::lock_workspace(candidate)?;
    let expected = tag(root)?;
    if parent["tag"] != expected {
        return Err("parent changed since branching".into());
    }
    let mut doc = open(candidate)?;
    doc.revision = doc
        .revision()
        .max(open(root)?.revision())
        .checked_add(1)
        .ok_or("revision overflow")?;
    let mesh = Session::tree_mesh(root, &doc)?;
    let writes = publish_checked(root, &doc, mesh, Some(&expected), 0)?;
    Ok(json!({"revision":doc.revision(),"tree_files":writes}))
}

pub fn compare(root: &Path, candidates: &[String]) -> Result<Value> {
    if candidates.is_empty() {
        return Err("compare needs a candidate".into());
    }
    let base = open(root)?.mesh;
    let mut rows = vec![];
    for path in candidates {
        let other = open(Path::new(path))?.mesh;
        let mut max = 0.0_f64;
        let mut sum = 0.0;
        let mut shared = 0;
        let mut moved = 0;
        for (id, p) in &base.vertices {
            if let Some(q) = other.vertices.get(id) {
                let d = crate::geometry::length(crate::geometry::sub(*p, *q));
                max = max.max(d);
                sum += d * d;
                shared += 1;
                if d > 0.0 {
                    moved += 1;
                }
            }
        }
        rows.push(json!({"candidate":path,"shared":shared,"moved":moved,"added":other.vertices.len()-shared,"removed":base.vertices.len()-shared,
            "faces":other.faces.len(),"base_faces":base.faces.len(),"max":max,"rms":(sum/shared.max(1) as f64).sqrt()}));
    }
    Ok(json!(rows))
}
