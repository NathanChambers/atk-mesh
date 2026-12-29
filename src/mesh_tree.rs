use crate::{Document, session::Session};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
mod operations;
mod modeling;
mod partition;
pub mod storage;

#[derive(Clone, Copy, PartialEq)]
enum Layout {
    Json,
    Pages,
    Patches,
}

const PAGE: usize = 256;

struct Tree<'a> {
    root: &'a Path,
    before: Option<&'a crate::Mesh>,
    indexed: bool,
    layout: Layout,
    remaining: Option<BTreeSet<PathBuf>>,
    previous: Option<&'a Path>,
    writes: storage::Writes,
}

pub fn run(source: &Path, root: &Path, output: Option<&Path>) -> Result<Value> {
    let layout = if output.is_none() {
        Layout::Patches
    } else if root.join("manifest.json").try_exists()? {
        Layout::Json
    } else {
        let source = fs::read_to_string(root.join("manifest.toml"))?;
        let manifest: toml::Table = toml::from_str(source.trim_start_matches('\u{feff}'))?;
        match manifest.get("schema").and_then(toml::Value::as_integer) {
            Some(2) => Layout::Pages,
            Some(3) => Layout::Patches,
            _ => return Err("unsupported mesh tree schema".into()),
        }
    };
    process(source, root, output, layout, &[])
}

pub fn export_json(source: &Path, root: &Path) -> Result<Value> {
    process(source, root, None, Layout::Json, &[])
}

pub fn export_pages(source: &Path, root: &Path) -> Result<Value> {
    process(source, root, None, Layout::Pages, &[])
}

pub fn edit(source: &Path, root: &Path, destination: &Path, args: &[String]) -> Result<Value> {
    if args.is_empty() {
        return Err("tree edit expects commands separated by --".into());
    }
    let result = process(source, root, Some(destination), Layout::Patches, args)?;
    run(destination, &destination.join("tree"), None)?;
    Ok(result)
}

fn process(
    source: &Path,
    root: &Path,
    output: Option<&Path>,
    layout: Layout,
    args: &[String],
) -> Result<Value> {
    let text = storage::source(source)?;
    let project = Session::workspace_value(source, &text)?;
    let fingerprint = format!("{:x}", Sha256::digest(serde_json::to_vec(&project)?));
    let mut document = Document::from_saved_value(project)?;
    let revision = document.revision();
    let remaining = if output.is_some() {
        let mut files = BTreeSet::new();
        collect(root, &mut files)?;
        Some(files)
    } else {
        fs::create_dir(root)?;
        None
    };

    let mut tree = Tree {
        root,
        remaining,
        previous: None,
        writes: Default::default(),
        before: None,
        indexed: false,
        layout,
    };
    let manifest =
        json!({"schema":1,"revision":revision,"source_sha256":fingerprint,"page_size":PAGE});
    if layout == Layout::Json {
        tree.check("manifest.json", manifest)?;
    } else {
        let schema = if layout == Layout::Pages { 2 } else { 3 };
        let manifest = json!({"schema":schema,"revision":revision.to_string(),"source_sha256":fingerprint,"page_size":PAGE});
        tree.read_only("manifest.toml", toml::to_string(&manifest)?)?;
    }
    let edits = tree.objects(&document)?;
    if let Some(files) = tree.remaining {
        if let Some(path) = files.first() {
            return Err(format!("unexpected file {}", path.display()).into());
        }
    }

    if !args.is_empty() {
        if !edits.is_empty() {
            return Err("apply pending file edits before running tree commands".into());
        }
        let mut receipts = Vec::new();
        for step in args.split(|s| s == "--") {
            receipts.push(operations::command(&mut document, step)?);
        }
        save_result(source, output.ok_or("missing destination")?, &document)?;
        return Ok(json!({"revision":document.revision(),"operations":receipts,"tree":"tree"}));
    }
    let count = edits.len();
    if let Some(destination) = output {
        for edit in edits {
            document.execute_with_inspection(edit, false)?;
        }
        save_result(source, destination, &document)?;
    }
    Ok(
        json!({"revision":document.revision(),"objects":document.mesh.objects.len(),"operations":count}),
    )
}

fn save_result(source:&Path,dest:&Path,doc:&Document)->Result<()>{
    if storage::present(source){Session::create_tree(dest,doc)}else{Ok(Session::create_from_document(dest,doc)?)}
}

fn collect(dir: &Path, files: &mut BTreeSet<PathBuf>) -> Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        storage::check_link(&entry.metadata()?)?;
        let kind = entry.file_type()?;
        let path = entry.path();
        if kind.is_file() {
            files.insert(path);
        } else if kind.is_dir() {
            collect(&path, files)?;
        } else {
            return Err(format!("unsupported entry {}", path.display()).into());
        }
    }
    Ok(())
}

impl Tree<'_> {
    fn exchange(&mut self, relative: &str, expected: String) -> Result<Option<String>> {
        let path = self.root.join(relative);
        if let Some(files) = &mut self.remaining {
            if !files.remove(&path) {
                return Err(format!("missing {relative}").into());
            }

            let text = fs::read_to_string(path)?;
            let read = text.trim_start_matches('\u{feff}').replace("\r\n", "\n");
            return Ok(
                (read.trim_end_matches('\n') != expected.trim_end_matches('\n')).then_some(read),
            );
        }

        self.write(relative, expected.as_bytes())?;
        Ok(None)
    }

    fn read_only(&mut self, path: &str, text: String) -> Result<()> {
        if self.exchange(path, text)?.is_some() {
            return Err(format!("{path} changed or source is stale, export a new tree").into());
        }
        Ok(())
    }

    fn file(&mut self, relative: &str, value: &Value) -> Result<Option<Value>> {
        let text = if let Some(rows) = value.as_array() {
            let lines: Vec<String> = rows.iter().map(Value::to_string).collect();
            format!("[\n  {}\n]", lines.join(",\n  "))
        } else {
            serde_json::to_string_pretty(value)?
        };
        let Some(input) = self.exchange(relative, format!("{text}\n"))? else {
            return Ok(None);
        };
        let read: Value =
            serde_json::from_str(&input).map_err(|error| format!("{relative}: {error}"))?;
        Ok((read != *value).then_some(read))
    }

    fn check(&mut self, relative: &str, value: Value) -> Result<()> {
        if self.file(relative, &value)?.is_some() {
            return Err(format!("{relative} changed or source is stale, export a new tree").into());
        }
        Ok(())
    }

    fn properties(&mut self, path: &str, mut expected: Value) -> Result<Option<Value>> {
        let text = toml::to_string(&expected)?;
        let Some(input) = self.exchange(path, text)? else {
            return Ok(None);
        };
        let mut actual: Value =
            toml::from_str(&input).map_err(|error| format!("{path}: {error}"))?;
        let name = actual["name"].take();
        let original = expected["name"].take();
        if actual != expected {
            return Err(format!("{path}: only name is editable").into());
        }
        Ok((name != original).then_some(name))
    }

    fn objects(&mut self, document: &Document) -> Result<Vec<Value>> {
        let mesh = &document.mesh;
        let mut edits = Vec::new();
        let mut owners = BTreeMap::new();
        for (&id, object) in &mesh.objects {
            for &vertex in &object.vertices {
                owners.insert(vertex, id);
            }
        }

        let mut faces = BTreeMap::new();
        for (&face, vertices) in &mesh.faces {
            let owner = owners.get(&vertices[0]).ok_or("face has no owner")?;
            faces
                .entry(*owner)
                .or_insert_with(Vec::new)
                .push((face, vertices));
        }

        let mut index = Vec::new();
        let mut table = String::from("id\tname\tvertices\tfaces\n");
        for (&id, object) in &mesh.objects {
            let dir = format!("objects/{id}");
            let polygons = faces.remove(&id).unwrap_or_default();
            let mut summary = serde_json::to_value(object)?;
            summary.as_object_mut().unwrap().remove("vertices");
            summary["vertex_count"] = json!(object.vertices.len());
            summary["face_count"] = json!(polygons.len());
            let name = if self.layout == Layout::Json {
                index.push(json!({"id":id,"name":object.name,"vertices":object.vertices.len(),"faces":polygons.len()}));
                summary.as_object_mut().unwrap().remove("name");
                self.check(&format!("{dir}/summary.json"), summary)?;
                self.file(&format!("{dir}/name.json"), &json!(object.name))?
            } else {
                let label = object
                    .name
                    .replace('\\', "\\\\")
                    .replace('\t', "\\t")
                    .replace('\r', "\\r")
                    .replace('\n', "\\n");
                table.push_str(&format!(
                    "{id}\t{label}\t{}\t{}\n",
                    object.vertices.len(),
                    polygons.len()
                ));
                summary.as_object_mut().unwrap().remove("review");
                let path = format!("{dir}/object.toml");
                self.properties(&path, summary)?
            };
            if let Some(name) = name {
                let name = name.as_str().ok_or("expected a string for name")?;
                edits.push(json!({"command":"object_rename","object":id,"name":name}));
            }

            let pages = if self.layout == Layout::Patches {
                self.selections(&dir, mesh, &object.vertices)?;
                self.patches(&dir, mesh, &object.vertices, &polygons)?
            } else {
                for (page, rows) in polygons.chunks(PAGE).enumerate() {
                    if self.layout == Layout::Json {
                        self.check(&format!("{dir}/faces/{page:06}.json"), json!(rows))?;
                        continue;
                    }

                    let mut text = String::from("id\tvertices\n");
                    for (face, points) in rows {
                        let ids: Vec<_> = points.iter().map(u64::to_string).collect();
                        text.push_str(&format!("{face}\t{}\n", ids.join(" ")));
                    }
                    self.read_only(&format!("{dir}/faces/{page:06}.tsv"), text)?;
                }

                let ids: Vec<_> = object.vertices.iter().copied().collect();
                ids.chunks(PAGE)
                    .enumerate()
                    .map(|(page, rows)| (format!("{dir}/vertices/{page:06}"), rows.to_vec()))
                    .collect()
            };

            let mut offsets = Vec::new();
            for (path, ids) in pages {
                let vertices: Vec<_> = ids.iter().map(|&v| (v, mesh.vertices[&v])).collect();
                let rows = vertices.as_slice();
                let changed: Vec<(u64, [f64; 3])> = if self.layout == Layout::Json {
                    let Some(value) = self.file(&format!("{path}.json"), &json!(rows))? else {
                        continue;
                    };
                    serde_json::from_value(value).map_err(|error| format!("{path}: {error}"))?
                } else {
                    let mut text = String::from("id\tx\ty\tz\n");
                    for (key, [x, y, z]) in rows {
                        text.push_str(&format!("{key}\t{x}\t{y}\t{z}\n"));
                    }
                    let Some(input) = self.exchange(&format!("{path}.tsv"), text)? else {
                        continue;
                    };
                    parse_vertices(&path, &input)?
                };
                if changed.len() != rows.len() {
                    return Err(format!("{path}: vertex count changed").into());
                }

                for (&(vertex, before), (key, after)) in rows.iter().zip(changed) {
                    if vertex != key {
                        return Err(format!("{path}: vertex IDs or order changed").into());
                    }

                    if before != after {
                        let delta: [f64; 3] = std::array::from_fn(|i| after[i] - before[i]);
                        offsets.push(json!({"vertex":vertex,"delta":delta}));
                    }
                }
            }

            if offsets.len() > 16_384 {
                return Err(format!("{dir}: edit at most 16384 positions per object").into());
            }

            if !offsets.is_empty() {
                edits.push(json!({"command":"move_vertices","object":id,"offsets":offsets,"validate_faces":true}));
            }
        }
        if self.layout == Layout::Json {
            self.check("objects/index.json", Value::Array(index))?;
        } else {
            self.read_only("objects/index.tsv", table)?;
        }
        Ok(edits)
    }
}

fn parse_vertices(path: &str, text: &str) -> Result<Vec<(u64, [f64; 3])>> {
    let mut lines = text.lines();
    if lines.next() != Some("id\tx\ty\tz") {
        return Err(format!("{path}.tsv: expected tab-separated id, x, y, z").into());
    }

    let mut rows = Vec::new();
    for (index, line) in lines.enumerate() {
        let error = || {
            format!(
                "{path}.tsv line {}: expected vertex ID and three finite coordinates",
                index + 2
            )
        };
        let mut fields = line.split('\t');
        let id = fields
            .next()
            .and_then(|field| field.parse().ok())
            .ok_or_else(error)?;
        let mut point = [0.0; 3];
        for coordinate in &mut point {
            *coordinate = fields
                .next()
                .and_then(|field| field.parse::<f64>().ok())
                .filter(|v| v.is_finite())
                .ok_or_else(error)?;
        }
        if fields.next().is_some() {
            return Err(error().into());
        }
        rows.push((id, point));
    }
    Ok(rows)
}
