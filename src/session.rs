use crate::{Document, base64, responses};
use serde::Serialize;
use serde_json::{Value, json};
use std::fs;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime, UNIX_EPOCH};
mod export_verify;
mod resources;
pub(crate) mod inspection_views;
mod reference_sets;
mod stages;
mod texture_files;
mod material_import;
use crate::suggestions;
use crate::mesh_tree::storage;

#[derive(Clone, Copy, PartialEq)]
enum EditMode {
    Immediate,
    DeferSave,
    PositionBatch,
}

struct TemporaryPick {
    token: String,
    revision: u64,
    field: &'static str,
    ids: Vec<u64>,
}

pub struct Session {
    picks: std::collections::VecDeque<TemporaryPick>,
    debug_session: bool,
    compress_recordings: bool,
    document: Document,
    root: PathBuf,
    id: String,
    events: Vec<Value>,
    state: Value,
    snapshot: usize,
    command_id: usize,
    workspace: Option<PathBuf>,
    _workspace_lock: Option<fs::File>,
    tree_tag: std::cell::RefCell<Option<String>>,
    saved_textures: std::cell::RefCell<texture_files::SavedTextures>,
    workflow: crate::workflow::Workflow,
    brief_edit_nudged: bool,
    construction: suggestions::Construction,
    suggested: std::collections::BTreeSet<&'static str>,
}

#[derive(Serialize)]
struct RecordedEvent<'a> {
    summary: &'a Value,
    input: &'a Value,
    output: &'a Value,
    full_output: &'a Value,
}

#[derive(Serialize)]
struct WorkspaceProject<'a> {
    version: u64,
    mesh: &'a Value,
    revision: &'a Value,
}

impl Session {
    pub fn lock_workspace(path: &Path) -> Result<fs::File, Box<dyn std::error::Error>> {
        let lock = fs::File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(path.join(".mesh-editor.lock"))?;
        lock.try_lock()
            .map_err(|error| format!("cannot lock mesh workspace {}: {error}", path.display()))?;
        Ok(lock)
    }

    pub fn create_tree(path: &Path, document: &Document) -> Result<(), Box<dyn std::error::Error>> {
        fs::create_dir_all(path.parent().unwrap_or(Path::new(".")))?;
        fs::create_dir(path)?;
        storage::publish(path, document, Self::tree_mesh(path, document)?)
    }

    pub(crate) fn tree_mesh(path: &Path, document: &Document) -> std::io::Result<Value> {
        let mut mesh = serde_json::to_value(&document.mesh)?;
        texture_files::externalize(path, &mut mesh)?;
        Ok(mesh)
    }

    pub fn create_from_document(path: &Path, document: &Document) -> std::io::Result<()> {
        let state = document.inspect();
        let project = WorkspaceProject {
            version: document.project_version(),
            mesh: &state["mesh"],
            revision: &state["revision"],
        };
        fs::create_dir_all(path.parent().unwrap_or(Path::new(".")))?;
        fs::create_dir(path)?;
        Self::store_project(path.join("project.json"), &project)
    }

    pub fn new(root: PathBuf) -> Result<Self, Box<dyn std::error::Error>> {
        Self::create(root, Document::default(), None, true, false)
    }

    pub fn open_workspace(path: PathBuf) -> Result<Self, Box<dyn std::error::Error>> {
        Self::open_with_recording_compression(path, false)
    }

    pub fn open_with_recording_compression(path: PathBuf, compress_recordings: bool) -> Result<Self, Box<dyn std::error::Error>> {
        Self::open_editor(path, true, compress_recordings)
    }

    pub fn open_editor(path: PathBuf, debug_session: bool, compress_recordings: bool) -> Result<Self, Box<dyn std::error::Error>> {
        fs::create_dir_all(&path)?;
        let workspace = fs::canonicalize(path)?;
        let lock = Self::lock_workspace(&workspace)?;
        let tree = storage::present(&workspace);
        let tag = if tree { Some(storage::tag(&workspace)?) } else { None };
        let legacy = if !tree && workspace.join("project.json").try_exists()? {
            Some(storage::source(&workspace)?)
        } else {
            None
        };
        let document = if let Some(source) = &legacy {
            Document::from_saved_value(Self::workspace_value(&workspace, source)?)?
        } else if tree {
            storage::open(&workspace)?
        } else {
            Document::empty()
        };
        let mut session = Self::create(workspace.join("sessions"), document, Some(workspace), debug_session, compress_recordings)?;
        session._workspace_lock = Some(lock);
        if tree {
            session.tree_tag.replace(tag);
        } else {
            let root = session.workspace().unwrap();
            if let Some(source) = legacy {
                storage::migrate_legacy(root, &session.document, &source)?;
            } else {
                storage::publish(root, &session.document, serde_json::to_value(&session.document.mesh)?)?;
            }
            session.tree_tag.replace(Some(storage::tag(root)?));
        }
        Ok(session)
    }

    fn create(
        root: PathBuf,
        mut document: Document,
        workspace: Option<PathBuf>,
        debug_session: bool,
        compress_recordings: bool,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let time = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let id = format!("{time}-{}", std::process::id());
        let state = document.execute(json!({"command":"inspect"}))?;
        fs::create_dir_all(workspace.as_ref().unwrap_or(&root))?;
        let workflow = crate::workflow::Workflow::open(workspace.as_ref().unwrap_or(&root))?;
        let session = Self {
            picks: Default::default(),
            debug_session,
            compress_recordings,
            document,
            root,
            id,
            events: vec![],
            state,
            snapshot: 0,
            command_id: 0,
            workspace,
            _workspace_lock: None,
            tree_tag: Default::default(),
            saved_textures: Default::default(),
            workflow,
            brief_edit_nudged: false,
            construction: Default::default(),
            suggested: Default::default(),
        };
        if session.debug_session {
            session.initialize_recording()?;
            session.write("index.json", &session.index())?;
        }
        Ok(session)
    }

    fn initialize_recording(&self) -> std::io::Result<()> {
        fs::create_dir_all(self.directory().join("events"))?;
        fs::create_dir_all(self.directory().join("states"))?;
        self.write_snapshot(0)
    }

    fn write_snapshot(&self, id: usize) -> std::io::Result<()> {
        let path = format!("states/{id}.json");
        if let Some(root) = &self.workspace && self.state.pointer("/mesh/textures").is_some() {
            let mut state = serde_json::Map::new();
            for (field, value) in self.state.as_object().into_iter().flatten() {
                let value = if field == "mesh" { self.referenced_mesh(root)? } else { value.clone() };
                state.insert(field.clone(), value);
            }
            return self.write(&path, &state);
        }
        self.write(&path, &self.state)
    }

    fn directory(&self) -> PathBuf {
        self.root.join(&self.id)
    }

    fn workflow_directory(&self) -> &std::path::Path {
        self.workspace.as_deref().unwrap_or(&self.root)
    }

    fn reference_context(&self, request: &Value) -> Result<crate::alignment::Context, String> {
        if let Some(expected) = request.get("revision") {
            let expected = expected.as_u64().ok_or("revision must be an integer")?;
            if expected != self.document.revision() {
                return Err("stale document revision; run project_reference again".into());
            }
        }
        let id = request["reference"]
            .as_str()
            .ok_or("reference resource ID is required")?;
        let resource = self.workflow.reference(id, self.workflow_directory())?;
        if let Some(expected) = request.get("alignment_version") {
            let expected = expected
                .as_u64()
                .ok_or("alignment_version must be an integer")?;
            if expected != resource["alignment_version"].as_u64().unwrap_or(0) {
                return Err("stale reference alignment; run project_reference again".into());
            }
        }
        let path = self
            .workflow_directory()
            .join(resource["path"].as_str().ok_or("missing reference path")?);
        let path = fs::canonicalize(path).map_err(|e| e.to_string())?;
        let directory = fs::canonicalize(self.workflow_directory()).map_err(|e| e.to_string())?;
        if !path.starts_with(directory) {
            return Err("reference must remain inside workspace".into());
        }
        let bytes = fs::read(path).map_err(|e| e.to_string())?;
        let mut view = resource["view"]
            .as_object()
            .cloned()
            .map(Value::Object)
            .unwrap_or_else(|| json!({}));
        let allow_overrides = matches!(
            request["command"].as_str(),
            Some("compare_reference" | "reference_view" | "fit_reference")
        );
        if allow_overrides {
            if request.get("target").is_none()
                && (request.get("yaw").is_some() || request.get("pitch").is_some())
            {
                view.as_object_mut().unwrap().remove("target");
            }
            for key in [
                "yaw",
                "pitch",
                "zoom",
                "center",
                "width",
                "height",
                "crop",
                "mode",
                "projection",
                "position",
                "target",
                "fov",
                "near",
                "lens_shift",
                "reference_opacity",
            ] {
                if let Some(value) = request.get(key) {
                    view[key] = value.clone();
                }
            }
        }
        if view.get("reference_opacity").is_some_and(|opacity| {
            !opacity.as_f64().is_some_and(|value| (0.0..=1.0).contains(&value))
        }) {
            return Err("reference_opacity must be between 0 and 1".into());
        }
        let camera = crate::projection::Camera::parse(&view)?;
        let size = crate::comparison::dimensions(&bytes)?;
        let frame = crate::comparison::Frame::new(size, &view, camera.width, camera.height)?;
        Ok(crate::alignment::Context {
            resource,
            bytes,
            view,
            camera,
            frame,
        })
    }

    fn compare_reference(&mut self, request: &Value) -> Result<Value, String> {
        let (source, result, capture, alignment) = self.reference_render(request)?;
        crate::comparison::compose(&source, &result, &capture, &alignment)
    }

    fn reference_render(&mut self, request: &Value) -> Result<(Vec<u8>, Value, Value, Value), String> {
        let context = self.reference_context(request)?;
        let visibility = crate::render::CaptureVisibility::parse(request, &self.document.mesh)?;
        let mut resource = context.resource.clone();
        if let Some(value) = request.get("masks") {
            reference_sets::mask_landmarks(&mut resource, value)?;
        }
        let mut omitted = 0;
        if [
            "hide_objects",
            "solo_objects",
            "hide_collections",
            "solo_collections",
        ]
        .iter()
        .any(|key| request.get(key).is_some())
        {
            let mut landmarks = vec![];
            let mut names = std::collections::BTreeSet::new();
            for landmark in crate::alignment::landmarks(&resource)? {
                let vertices = crate::alignment::vertices(&self.document.mesh, &landmark)?;
                if vertices.iter().any(|id| !visibility.includes_vertex(id)) {
                    omitted += 1;
                    continue;
                }
                names.insert(landmark.name.clone());
                landmarks.push(landmark);
            }
            let contours: Vec<_> = crate::alignment::contours(&resource)?
                .into_iter()
                .filter(|contour| contour.landmarks.iter().all(|name| names.contains(name)))
                .collect();
            resource["landmarks"] = json!(landmarks);
            resource["contours"] = json!(contours);
        }
        let mut alignment = crate::alignment::project(
            &self.document.mesh,
            &resource,
            &context.camera,
            &context.frame,
            self.document.revision(),
        )?;
        alignment["contours"] = resource
            .get("contours")
            .cloned()
            .unwrap_or_else(|| json!([]));
        alignment.as_object_mut().unwrap().remove("move_template");
        alignment["omitted_hidden_landmarks"] = json!(omitted);
        if request
            .get("layout")
            .is_some_and(|layout| !layout.is_string())
        {
            return Err("layout must be side_by_side or overlay".into());
        }
        let layout = request["layout"].as_str().unwrap_or("side_by_side");
        if !matches!(layout, "side_by_side" | "overlay") {
            return Err("layout must be side_by_side or overlay".into());
        }
        let mut capture = context.view;
        if let Some(masks) = request.get("masks") {
            capture["masks"] = masks.clone();
        }
        capture["command"] = json!("capture");
        capture["reference"] = context.resource["id"].clone();
        capture["layout"] = json!(layout);
        for key in ["reference_opacity", "subdivision", "clip", "time"] {
            if let Some(value) = request.get(key) {
                capture[key] = value.clone();
            }
        }
        for key in [
            "hide_objects",
            "solo_objects",
            "hide_collections",
            "solo_collections",
        ] {
            if let Some(value) = request.get(key) {
                capture[key] = value.clone();
            }
        }
        if layout == "overlay" {
            if capture["subdivision"]["show_cage"] == true {
                return Err("show_cage requires side_by_side for reference comparisons".into());
            }
            capture["mode"] = json!("silhouette");
            capture["clean"] = json!(true);
        }
        let result = self.document.execute(capture.clone())?;
        Ok((context.bytes, result, capture, alignment))
    }

    fn review_command(&mut self, request: &Value) -> Result<Value, String> {
        let command = request["command"].as_str().unwrap_or("");
        if command == "query_reviews" {
            let name = request.get("name").map(|v| v.as_str().ok_or("name must be text")).transpose()?;
            let object = request.get("object").map(|v| v.as_u64().ok_or("object must be an ID")).transpose()?;
            let mut matches = serde_json::Map::new();
            for (key, preset) in &self.workflow.review_presets {
                if name.is_some_and(|name| name != key) {
                    continue;
                }
                if let Some(id) = object {
                    let scoped_to_object = |filters: &Value| {
                        let scope = crate::render::CaptureVisibility::object_sets(filters, &self.document.mesh);
                        scope.is_ok_and(|(solo, hidden)| solo.is_some_and(|ids| ids.contains(&id)) && !hidden.contains(&id))
                    };
                    let named_scope = preset["views"].as_array().is_some_and(|views| {
                        views.iter().filter_map(|view| view.get("visibility")).any(scoped_to_object)
                    });
                    if !scoped_to_object(&preset["visibility"]) && !named_scope {
                        continue;
                    }
                }
                matches.insert(key.clone(), preset.clone());
            }
            return crate::responses::slice(&Value::Object(matches), request);
        }
        let name = request["name"]
            .as_str()
            .filter(|name| {
                !name.trim().is_empty() && name.len() <= 256 && !name.chars().any(char::is_control)
            })
            .ok_or("name must contain 1..256 printable characters")?;
        if request.get("revision").is_some_and(|value| value.as_u64() != Some(self.document.revision())) {
            return Err("stale document revision".into());
        }
        if command == "review_define" || command == "review_update" {
            let previous = self.workflow.review_presets.get(name).cloned();
            if let Some(expected) = request.get("preset_version") {
                if expected.as_u64().is_none() || previous.as_ref().and_then(|p| p["version"].as_u64()) != expected.as_u64() {
                    return Err("stale review preset version".into());
                }
            }
            if (command == "review_define" && previous.is_some())
                || (command == "review_update" && previous.is_none())
            {
                return Err(
                    "use review_define for a new preset or review_update for an existing preset"
                        .into(),
                );
            }
            let mut preset = previous.clone().unwrap_or_else(|| json!({}));
            for key in [
                "calibration",
                "reference",
                "view",
                "crop",
                "dimensions",
                "clearances",
                "protected_volumes",
                "visibility",
                "landmark_pairs",
                "tessellation",
                "wireframe",
                "defects",
                "standard_views",
                "shading",
                "sections",
                "export",
            ] {
                if let Some(value) = request.get(key) {
                    preset[key] = value.clone();
                }
            }
            for key in ["tessellation", "wireframe", "standard_views"] {
                if preset.get(key).is_some_and(|value| !value.is_boolean()) {
                    return Err(format!("{key} must be a boolean"));
                }
            }
            if let Some(export) = preset.get("export") && !matches!(export["format"].as_str(), Some("glb" | "fbx" | "obj" | "stl")) {
                return Err("export preset requires a supported format".into());
            }
            if preset.get("defects").is_some_and(|value| !value.is_boolean() && !value.is_object()) {
                return Err("defects must be a boolean or an inspect_defects options object".into());
            }
            if let Some(named_views) = request.get("views") {
                preset["views"] = self.freeze_references(named_views)?;
                if preset.get("view").is_none() {
                    preset["view"] = preset["views"][0]["view"].clone();
                }
                if previous.is_none() {
                    for option in ["wireframe", "defects"] {
                        if preset.get(option).is_none() {
                            preset[option] = json!(false);
                        }
                    }
                }
            }
            if preset.get("calibration").is_some() {
                self.measure_scale(&preset)?;
                if preset.get("view").is_none() {
                    preset["view"] = json!({"projection":"orthographic","yaw":0,"pitch":0});
                }
            }
            if let Some(pairs) = preset.get("landmark_pairs") {
                crate::landmarks::validate_pairs(pairs)?;
            }
            let view = preset["view"]
                .as_object()
                .ok_or("view must explicitly contain fixed camera options")?;
            let mut comparison = Value::Object(view.clone());
            comparison["command"] = json!("compare_reference");
            comparison["reference"] = preset["reference"].clone();
            if let Some(crop) = preset.get("crop") {
                comparison["crop"] = crop.clone();
            }
            if preset["reference"].is_null() {
                if request.get("crop").is_some_and(|value| !value.is_null()) {
                    return Err("crop requires a reference image. Set the camera framing through view".into());
                }
                preset["view"] = crate::projection::Camera::parse(&comparison)?.metadata();
                preset.as_object_mut().unwrap().remove("crop");
                preset.as_object_mut().unwrap().remove("reference_hash");
            } else {
                let context = self.reference_context(&comparison)?;
                let mut frozen = context.camera.metadata();
                frozen["crop"] = json!(context.frame.crop);
                preset["view"] = frozen;
                preset["reference_hash"] = context.resource["content_hash"].clone();
            }
            preset["version"] = json!(
                previous
                    .as_ref()
                    .and_then(|p| p["version"].as_u64())
                    .unwrap_or(0)
                    + 1
            );
            if let Some(shading) = preset.get("shading") {
                crate::regions::inspect(&self.document.mesh, shading, self.document.revision())?;
            }
            for key in ["dimensions", "clearances", "protected_volumes", "sections"] {
                if preset
                    .get(key)
                    .is_some_and(|v| v.as_array().is_none_or(|v| v.len() > 64))
                {
                    return Err(format!("{key} must be an array with at most 64 checks"));
                }
            }
            let mut visibility = json!({});
            if let Some(value) = preset.get("visibility") {
                visibility = value.clone();
            }
            let visibility_fields = visibility
                .as_object()
                .ok_or("visibility must be an object")?;
            if visibility_fields.keys().any(|key| {
                !matches!(
                    key.as_str(),
                    "hide_objects" | "solo_objects" | "hide_collections" | "solo_collections"
                )
            }) {
                return Err("visibility only accepts hide/solo objects or collections; change camera through view".into());
            }
            crate::render::CaptureVisibility::parse(&visibility, &self.document.mesh)?;
            let mut workflow = self.workflow.clone();
            if workflow.review_presets.len() >= 64 && previous.is_none() {
                return Err("review preset budget exceeded (64)".into());
            }
            workflow
                .review_presets
                .insert(name.to_string(), preset.clone());
            workflow.save(self.workflow_directory())?;
            self.workflow = workflow;
            return Ok(
                json!({"name":name,"preset":preset,"camera_changes":"only review_update changes this preset; review_run rejects overrides"}),
            );
        }
        if command != "review_run" {
            return Err("unknown review command".into());
        }
        if request.as_object().unwrap().keys().any(|key| {
            !matches!(
                key.as_str(),
                "command" | "name" | "response" | "revision" | "preset_version" | "cli_request_id" | "compare_event" | "checkpoint" | "since" | "motion"
            )
        }) {
            return Err("review_run uses its fixed preset; change camera/crop explicitly with review_update".into());
        }
        let preset = self
            .workflow
            .review_presets
            .get(name)
            .ok_or("unknown review preset")?
            .clone();
        if let Some(expected) = request.get("preset_version") {
            if expected.as_u64() != preset["version"].as_u64() {
                return Err(
                    "review preset changed; capture a new baseline before comparing".into(),
                );
            }
        }
        let (preset, coverage) = self.review_scope(request, preset)?;
        let has_reference = !preset["reference"].is_null();
        let calibration = self.measure_scale(&preset)?;
        if has_reference {
            let id = preset["reference"].as_str().ok_or("preset reference is invalid")?;
            let reference = self.workflow.reference(id, self.workflow_directory())?;
            if reference["content_hash"] != preset["reference_hash"] {
                return Err("review reference changed; explicitly update the preset".into());
            }
        }
        let mut views = serde_json::Map::new();
        let mut base = preset["view"].clone();
        if let Some(visibility) = preset["visibility"].as_object() {
            for (key, value) in visibility {
                base[key] = value.clone();
            }
        }
        for (label, mode) in [("neutral", "shaded"), ("wireframe", "topology")] {
            if label == "neutral" && preset.get("views").is_some() {
                continue;
            }
            if label == "wireframe" && preset["wireframe"] == false {
                continue;
            }
            let mut capture = base.clone();
            capture["command"] = json!("capture");
            capture["mode"] = json!(mode);
            capture["clean"] = json!(label == "neutral" || !has_reference);
            if let Some(pairs) = preset.get("landmark_pairs") {
                capture["landmark_pairs"] = pairs.clone();
            }
            views.insert(label.into(), self.document.execute(capture)?);
        }
        if preset["tessellation"] == true {
            let mut capture = base.clone();
            capture["command"] = json!("capture");
            capture["mode"] = json!("tessellation");
            capture["clean"] = json!(true);
            views.insert("tessellation".into(), self.document.execute(capture)?);
        }
        if has_reference {
            let mut comparison = base.clone();
            comparison["command"] = json!("compare_reference");
            comparison["reference"] = preset["reference"].clone();
            comparison["layout"] = json!("overlay");
            views.insert("silhouette_overlay".into(), self.compare_reference(&comparison)?);
        }
        if preset["standard_views"] == true {
            for (label, angles) in [("front",Some((0.,0.))),("side",Some((90.,0.))),("rear",Some((180.,0.))),("top",Some((0.,90.))),("three_quarter",Some((45.,25.))),("intended",None)] {
                let mut capture = base.clone();
                capture["command"] = json!("capture");
                capture["mode"] = json!("material");
                capture["clean"] = json!(true);
                if let Some((yaw,pitch)) = angles {
                    capture["yaw"] = json!(yaw);
                    capture["pitch"] = json!(pitch);
                }
                views.insert(label.into(),self.document.execute(capture)?);
            }
        }
        let mut measurements = None;
        if let Some(cameras) = preset.get("views") {
            self.check_references(cameras)?;
            measurements = inspection_views::capture(&mut self.document, cameras, &preset, &mut views, inspection_views::Output::Inspection)?;
            let scoped = coverage.as_ref().is_some_and(|c| c["mode"] == "scoped");
            self.compare_views(cameras, &preset, &mut views, scoped)?;
        }
        let mut dimensions = vec![];
        if let Some(values) = preset["dimensions"].as_array() {
            for query in values {
                let faces = crate::diagnostics::faces(&self.document.mesh, query)?;
                let vertices = crate::construction::vertices(&self.document.mesh, &faces);
                let bounds = crate::construction::bounds(&self.document.mesh, &vertices);
                let size: Vec<_> = (0..3)
                    .map(|axis| {
                        bounds["max"][axis]
                            .as_f64()
                            .zip(bounds["min"][axis].as_f64())
                            .map(|(a, b)| a - b)
                    })
                    .collect();
                dimensions.push(json!({"name":query["name"],"bounds":bounds,"size_xyz":size}));
            }
        }
        let mut clearances = vec![];
        if let Some(values) = preset["clearances"].as_array() {
            for query in values {
                let mut result = crate::diagnostics::clearance(&self.document.mesh, query)?;
                result["name"] = query["name"].clone();
                if let Some(min) = query.get("minimum") {
                    let min = min
                        .as_f64()
                        .filter(|v| v.is_finite() && *v >= 0.0)
                        .ok_or("clearance minimum must be finite and nonnegative")?;
                    result["passes"] = json!(result["distance"].as_f64().unwrap() >= min);
                }
                clearances.push(result);
            }
        }
        let mut volumes = vec![];
        if let Some(values) = preset["protected_volumes"].as_array() {
            for query in values {
                volumes.push(crate::diagnostics::volume(&self.document.mesh, query)?);
            }
        }
        let (defects, metrics) = match measurements {
            Some(values) => values,
            None => inspection_views::geometry(&self.document, &preset)?,
        };
        let mut sections = Vec::new();
        if let Some(values) = preset["sections"].as_array() {
            for query in values {
                let mut section = crate::sections::inspect(
                    &self.document.mesh,
                    query,
                    self.document.revision(),
                )?;
                section["name"] = query["name"].clone();
                sections.push(section);
            }
        }
        let mut report = json!({"name":name,"preset_version":preset["version"],"revision":self.document.revision(),"fixed_view":preset["view"],"reference":preset["reference"],"views":views,"dimensions":dimensions,"clearances":clearances,"protected_volumes":volumes,"defects":defects});
        if let Some(scale) = calibration {
            report["calibration"] = scale;
        }
        if let Some(cameras) = preset.get("views") {
            report["fixed_views"] = cameras.clone();
            if let Some(event) = request.get("compare_event") {
                let event = event.as_u64().ok_or("compare_event must be a review event number")?;
                let path = self.directory().join("artifacts").join(format!("{event}.review.json"));
                let bytes = fs::read(path).map_err(|_| "missing review event in this session")?;
                let prior: Value = serde_json::from_slice(&bytes).map_err(|_| "invalid prior review report")?;
                for key in ["name","preset_version","fixed_views"] {
                    if prior[key] != report[key] {
                        return Err("review settings differ from the baseline event".into());
                    }
                }
                report["comparison"] = json!({"event":event,"revision":prior["revision"]});
            }
        } else if request.get("compare_event").is_some() {
            return Err("compare_event needs named views".into());
        }
        if preset.get("sections").is_some() {
            report["sections"] = json!(sections);
        }
        if let Some(shading) = preset.get("shading") {
            report["shading"] = crate::regions::inspect(&self.document.mesh, shading, self.document.revision())?;
        }
        report["source_metrics"] = metrics;
        if let Some(coverage) = coverage {
            self.compare_stage(&mut report, coverage)?;
        }
        if let Some(motion) = request.get("motion") {
            report["motion"] = self.check_motion(motion)?;
        }
        if let Some(options) = preset.get("export") {
            let (receipt, payload) = self.verify_export(&json!({"export":options}), &preset["version"])?;
            report["export_verification"] = receipt;
            if report["export_verification"]["status"]=="passed" {
                for (key,value) in payload.as_object().unwrap() {
                    if key=="obj" || key.ends_with("_base64") { report[key]=value.clone(); }
                }
            }
        }
        if let Some(stage) = request.get("checkpoint") {
            report["checkpoint"] = self.save_stage(stage, request, Some((&preset, &report)))?;
        }
        Ok(report)
    }

    fn reference_command(&mut self, request: &Value) -> Result<Value, String> {
        let context = self.reference_context(request)?;
        let id = context.resource["id"].as_str().unwrap();
        let command = request["command"].as_str().unwrap();
        if command == "reference_landmarks" && request.get("landmarks").is_none() {
            let kind = request["kind"].as_str().unwrap_or("landmarks");
            if !matches!(kind, "landmarks" | "contours") {
                return Err("kind must be landmarks or contours".into());
            }
            let offset = request
                .get("offset")
                .map(|value| value.as_u64().ok_or("offset must be an integer"))
                .transpose()?
                .unwrap_or(0) as usize;
            let limit = request
                .get("limit")
                .map(|value| {
                    value
                        .as_u64()
                        .filter(|v| (1..=64).contains(v))
                        .ok_or("limit must be 1..64")
                })
                .transpose()?
                .unwrap_or(8) as usize;
            let values = context.resource[kind]
                .as_array()
                .cloned()
                .unwrap_or_default();
            let items: Vec<_> = values.iter().skip(offset).take(limit).cloned().collect();
            let next = offset.saturating_add(items.len());
            return Ok(
                json!({"reference":id,"alignment_version":context.resource["alignment_version"].as_u64().unwrap_or(0),"kind":kind,"items":items,"total":values.len(),"next_offset":if next<values.len() {json!(next)} else {Value::Null}}),
            );
        }
        if command == "project_reference" {
            let mut resource = context.resource.clone();
            if let Some(names) = request.get("names") {
                let names: Vec<String> = serde_json::from_value(names.clone())
                    .map_err(|_| "names must be landmark names")?;
                let points = crate::alignment::landmarks(&resource)?;
                if names
                    .iter()
                    .any(|name| !points.iter().any(|point| &point.name == name))
                {
                    return Err("unknown landmark name".into());
                }
                resource["landmarks"] = json!(
                    points
                        .into_iter()
                        .filter(|point| names.contains(&point.name))
                        .collect::<Vec<_>>()
                );
            }
            let mut report = crate::alignment::project(
                &self.document.mesh,
                &resource,
                &context.camera,
                &context.frame,
                self.document.revision(),
            )?;
            let offset = request
                .get("offset")
                .map(|v| v.as_u64().ok_or("offset must be an integer"))
                .transpose()?
                .unwrap_or(0) as usize;
            let limit = request
                .get("limit")
                .map(|v| {
                    v.as_u64()
                        .filter(|v| (1..=64).contains(v))
                        .ok_or("limit must be 1..64")
                })
                .transpose()?
                .unwrap_or(16) as usize;
            let order = request.get("order").map_or(Some("registered"), Value::as_str);
            if !matches!(order, Some("registered" | "largest_error")) {
                return Err("order must be registered or largest_error".into());
            }
            let mut entries = report["landmarks"].as_array().unwrap().iter().collect::<Vec<_>>();
            if order == Some("largest_error") {
                let error = |entry: &Value| entry["error_pixels"].as_f64().unwrap_or(-1.0);
                entries.sort_by(|a, b| error(b).total_cmp(&error(a)));
            }
            let total = entries.len();
            let mut entries: Vec<_> = entries.into_iter().skip(offset).take(limit).cloned().collect();
            for entry in &mut entries {
                let entry = entry.as_object_mut().unwrap();
                entry.remove("target_canvas");
                entry.remove("projected_canvas");
            }
            let next = offset + entries.len();
            report["landmarks"] = json!(entries);
            report["total"] = json!(total);
            report["next_offset"] = if next < total {
                json!(next)
            } else {
                Value::Null
            };
            return Ok(report);
        }
        if command == "move_in_reference" {
            let revision = request["revision"]
                .as_u64()
                .ok_or("revision is required; run project_reference first")?;
            if revision != self.document.revision() {
                return Err("stale document revision; run project_reference again".into());
            }
            let version = request["alignment_version"]
                .as_u64()
                .ok_or("alignment_version is required; run project_reference first")?;
            if version != context.resource["alignment_version"].as_u64().unwrap_or(0) {
                return Err("stale reference alignment; run project_reference again".into());
            }
            let mut edit = json!({"command":"move_in_view","revision":revision,"camera":context.camera.metadata()});
            let delta = if let Some(name) = request.get("landmark") {
                if request.get("vertices").is_some() {
                    return Err("choose landmark or vertices, not both".into());
                }
                let points = crate::alignment::landmarks(&context.resource)?;
                let landmark = points
                    .iter()
                    .find(|landmark| Some(landmark.name.as_str()) == name.as_str())
                    .ok_or("unknown landmark")?;
                let anchor = crate::alignment::anchor(&self.document.mesh, landmark)?
                    .ok_or("landmark is unbound; register vertices or object")?;
                let projected = context.camera.project(anchor)?;
                let pixel = context.frame.to_image([projected[0], projected[1]]);
                edit["vertices"] =
                    json!(crate::alignment::vertices(&self.document.mesh, landmark)?);
                if let Some(object) = landmark.object {
                    edit["object"] = json!(object);
                }
                request
                    .get("delta_pixels")
                    .map(crate::projection::pair)
                    .unwrap_or(Ok([
                        landmark.pixel[0] - pixel[0],
                        landmark.pixel[1] - pixel[1],
                    ]))?
            } else {
                if let Some(vertices) = request.get("vertices") {
                    edit["vertices"] = vertices.clone();
                }
                crate::projection::pair(&request["delta_pixels"])?
            };
            if let Some(object) = request.get("object") {
                edit["object"] = object.clone();
            }
            edit["delta_pixels"] = json!([
                delta[0] * context.frame.scale,
                delta[1] * context.frame.scale
            ]);
            let mut result = self.document.execute(edit)?;
            result["operation"]["reference_delta_pixels"] = json!(delta);
            result["operation"]["reference"] = json!(id);
            return Ok(result);
        }
        let mut workflow = self.workflow.clone();
        let mut result = if command == "reference_landmarks" {
            let size = crate::comparison::dimensions(&context.bytes)?;
            crate::alignment::validate(request, &self.document.mesh, size)?;
            workflow.update_reference(id, None, Some(request))?
        } else if command == "reference_view" {
            workflow.update_reference(id, Some(context.view), None)?
        } else if command == "fit_reference" {
            let before = crate::alignment::project(
                &self.document.mesh,
                &context.resource,
                &context.camera,
                &context.frame,
                self.document.revision(),
            )?;
            let fitted = crate::alignment::fit(
                &self.document.mesh,
                &context.resource,
                request,
                &context.camera,
                &context.frame,
            )?;
            let camera = crate::projection::Camera::parse(&fitted)?;
            let after = crate::alignment::project(
                &self.document.mesh,
                &context.resource,
                &camera,
                &context.frame,
                self.document.revision(),
            )?;
            let mut view = context.view;
            view.as_object_mut().unwrap().remove("target");
            for key in [
                "yaw",
                "pitch",
                "zoom",
                "center",
                "width",
                "height",
                "projection",
                "position",
                "fov",
                "near",
                "lens_shift",
            ] {
                if let Some(value) = fitted.get(key) {
                    view[key] = value.clone();
                }
            }
            let preview = request.get("preview").map_or(Ok(false), |v| v.as_bool().ok_or("preview must be boolean"))?;
            let mut result = if preview {
                json!({"preview":true, "reference":id, "alignment_version":context.resource["alignment_version"].as_u64().unwrap_or(0)})
            } else {
                workflow.update_reference(id, Some(view), None)?
            };
            result["camera"] = camera.metadata();
            result["residuals"] = reference_sets::residuals(&after, request.get("names"), request.get("uncertainty_px"))?;
            result["camera_only"] = json!(true);
            result["before_rms_error_pixels"] = before["rms_error_pixels"].clone();
            result["after_rms_error_pixels"] = after["rms_error_pixels"].clone();
            result["fit_names"] = request["names"].clone();
            result["fit_diagnostics"] = fitted["fit_diagnostics"].clone();
            result["note"] = json!(if camera.perspective() {
                "Local perspective camera fit: position,yaw,pitch and vertical fov. Residuals cover all projectable bound landmarks; image agreement does not establish hidden geometry."
            } else {
                "Uniform scale and framing only; yaw/pitch remain explicit. Residuals cover all bound landmarks; image agreement does not establish depth."
            });
            result
        } else {
            return Err("unknown reference command".into());
        };
        if result["preview"] != true {
            workflow.save(self.workflow_directory())?;
            self.workflow = workflow;
        }
        result["revision"] = json!(self.document.revision());
        Ok(result)
    }

    fn write(&self, path: &str, value: &impl Serialize) -> std::io::Result<()> {
        let mut destination = self.directory().join(path);
        if self.compress_recordings && (path.starts_with("states/") || path.starts_with("events/")) {
            destination.set_extension("json.gz");
        }
        Self::write_json(destination, value)
    }

    fn write_json(destination: PathBuf, value: &impl Serialize) -> std::io::Result<()> {
        let temporary = destination.with_extension("tmp");
        {
            let mut writer = BufWriter::new(fs::File::create(&temporary)?);
            if destination.extension().is_some_and(|ext| ext == "gz") {
                let mut gzip = flate2::write::GzEncoder::new(&mut writer, flate2::Compression::fast());
                {
                    let mut buffered = BufWriter::new(&mut gzip);
                    serde_json::to_writer(&mut buffered, value)?;
                    buffered.flush()?;
                }
                gzip.finish()?;
            } else {
                serde_json::to_writer(&mut writer, value)?;
            }
            writer.flush()?;
        }
        Self::replace_recording(&temporary, &destination)
    }

    #[cfg(windows)]
    pub(crate) fn replace_recording(temporary: &Path, destination: &Path) -> std::io::Result<()> {
        // A short-lived handle without delete sharing can block an atomic replacement.
        for delay_ms in [20, 40, 80, 160] {
            match fs::rename(temporary, destination) {
                Err(error) if matches!(error.raw_os_error(), Some(5 | 32 | 33)) => {
                    std::thread::sleep(std::time::Duration::from_millis(delay_ms));
                }
                result => return result,
            }
        }
        fs::rename(temporary, destination)
    }

    #[cfg(not(windows))]
    pub(crate) fn replace_recording(temporary: &Path, destination: &Path) -> std::io::Result<()> {
        fs::rename(temporary, destination)
    }

    fn save_edit(&self, root: &Path, request: Option<&Value>) -> std::io::Result<()> {
        let mut tag = self.tree_tag.borrow_mut();
        let err = |e: Box<dyn std::error::Error>| std::io::Error::other(e.to_string());
        if tag.as_ref() != Some(&storage::tag(root).map_err(err)?) {
            return Err(std::io::Error::other("workspace changed externally, reopen before saving"));
        }
        if let Some(edit) = request
            && edit["command"] == "move_vertices"
            && storage::save_move(root, &self.document, edit, tag.as_deref().unwrap()).map_err(err)?
        {
            *tag = Some(storage::tag(root).map_err(err)?);
            return Ok(());
        }
        let command = request.and_then(|edit| edit["command"].as_str());
        if let Some(edit) = request
            && matches!(command, Some("split_edge" | "split_face" | "inset" | "extrude"))
            && storage::save_topology(root, &self.document, edit, tag.as_deref().unwrap()).map_err(err)?
        {
            *tag = Some(storage::tag(root).map_err(err)?);
            return Ok(());
        }
        let mesh = self.referenced_mesh(root)?;
        let topology = matches!(command, Some("split_edge" | "split_face" | "inset" | "extrude" | "split_vertices"));
        storage::publish_checked(root, &self.document, mesh, tag.as_deref(), usize::from(topology)).map_err(err)?;
        *tag = Some(storage::tag(root).map_err(err)?);
        Ok(())
    }

    fn referenced_mesh(&self, root: &Path) -> std::io::Result<Value> {
        let mut saved = self.saved_textures.borrow_mut();
        saved.externalize(root, &self.state["mesh"], &self.document.mesh.textures)
    }

    pub(crate) fn expand_textures(root: &Path, project: &mut Value) -> std::io::Result<()> {
        texture_files::expand(root, project)
    }

    pub fn workspace_value(root: &Path, source: &str) -> std::io::Result<Value> {
        let mut project = serde_json::from_str(source.trim_start_matches('\u{feff}'))?;
        texture_files::expand(root, &mut project)?;
        Ok(project)
    }

    pub fn workspace_texture(root: &Path, relative: &str) -> std::io::Result<fs::File> {
        texture_files::check_path(root, relative)?;
        let path = root.join(relative);
        let meta = fs::metadata(&path)?;
        if !meta.is_file() || meta.len() > crate::uv::MAX_TEXTURE_PNG_BYTES as u64 {
            return Err(std::io::Error::other("invalid workspace texture"));
        }
        fs::File::open(path)
    }

    fn store_project(path: PathBuf, project: &WorkspaceProject<'_>) -> std::io::Result<()> {
        if project.mesh.get("textures").is_none() {
            return Self::write_json(path, project);
        }
        let mut mesh = project.mesh.clone();
        texture_files::externalize(path.parent().unwrap(), &mut mesh)?;
        Self::write_json(path, &WorkspaceProject { mesh: &mesh, ..*project })
    }

    pub fn state(&self) -> Value {
        self.state.clone()
    }

    pub fn revision(&self) -> u64 {
        self.document.revision()
    }

    pub fn workspace(&self) -> Option<&std::path::Path> {
        self.workspace.as_deref()
    }

    fn index(&self) -> Value {
        json!({"id":self.id,"events":self.events,"initial_snapshot":0})
    }

    fn query_record(&self, request: &Value) -> Result<Value, String> {
        let session = request["session"].as_str().ok_or("session is required")?;
        let event = request["event"].as_u64().ok_or("event is required")?;
        let path = request["path"]
            .as_str()
            .ok_or("path must be a JSON pointer relative to the original result")?;
        let record = self.read(&format!("/sessions/{session}/events/{event}"))?;
        let value = record["full_output"]["result"]
            .pointer(path)
            .ok_or("result path not found")?;
        let mut result = responses::slice(value, request)?;
        result["source_revision"] = record["summary"]["revision_after"].clone();
        result["revision"] = self.state["revision"].clone();
        result["source"] = json!({"session":session,"event":event,"path":path});
        Ok(result)
    }

    fn artifacts(&self, result: &mut Value, command: &str, event: usize) -> Result<(), String> {
        let mut artifacts = serde_json::Map::new();
        let mut write = |kind: &str, extension: &str, bytes: Vec<u8>| -> Result<(), String> {
            let directory = self.directory().join("artifacts");
            fs::create_dir_all(&directory).map_err(|e| e.to_string())?;
            let path = directory.join(format!("{event}.{extension}"));
            fs::write(&path, &bytes).map_err(|e| e.to_string())?;
            let path = fs::canonicalize(path).map_err(|e| e.to_string())?;
            artifacts.insert(kind.into(), json!({"path":path,"bytes":bytes.len()}));
            Ok(())
        };
        for (field, extension, encoded) in [
            ("png_base64", "png", true),
            ("webp_base64", "webp", true),
            ("fbx_base64", "fbx", true),
            ("glb_base64", "glb", true),
            ("stl_base64", "stl", true),
            ("svg", "svg", false),
            ("obj", "obj", false),
        ] {
            if let Some(value) = result.get(field).and_then(Value::as_str) {
                let bytes = if encoded {
                    base64::decode(value)?
                } else {
                    value.as_bytes().to_vec()
                };
                write(extension, extension, bytes)?;
            }
            result.as_object_mut().unwrap().remove(field);
        }
        for key in ["views", "preview_views"] {
            if let Some(views) = result.get_mut(key).and_then(Value::as_object_mut) {
                for (label, view) in views {
                    if let Some(encoded) = view["png_base64"].as_str() {
                        write(label, &format!("{label}.png"), base64::decode(encoded)?)?;
                    }
                    view.as_object_mut().unwrap().remove("png_base64");
                    view.as_object_mut().unwrap().remove("svg");
                }
            }
        }
        if command == "review_run" && result["fixed_views"].is_array() {
            let page = reference_sets::page(result, event);
            write("comparison", "review.html", page.into_bytes())?;
        }
        if matches!(command,"review_run" | "export_verify" | "capture_views") {
            write(
                "report",
                "review.json",
                serde_json::to_vec_pretty(result).map_err(|e| e.to_string())?,
            )?;
        }
        if command == "save" {
            write(
                "project",
                "json",
                serde_json::to_vec(result).map_err(|e| e.to_string())?,
            )?;
            *result = json!({"version":result["version"]});
        }
        if !artifacts.is_empty() {
            result["artifacts"] = Value::Object(artifacts);
        }
        Ok(())
    }

    fn import_texture(&mut self, request: &Value) -> Result<Value, String> {
        let path = request["path"].as_str().ok_or("path is required")?;
        let directory =
            fs::canonicalize(self.workflow_directory()).map_err(|error| error.to_string())?;
        let path = fs::canonicalize(directory.join(path)).map_err(|error| error.to_string())?;
        if !path.starts_with(&directory) {
            return Err("texture PNG must remain inside workspace".into());
        }
        if fs::metadata(&path)
            .map_err(|error| error.to_string())?
            .len()
            > crate::uv::MAX_TEXTURE_PNG_BYTES as u64
        {
            return Err("texture PNG must not exceed 80 MiB".into());
        }
        let bytes = fs::read(path).map_err(|error| error.to_string())?;
        let mut texture = crate::uv::import_png(&bytes)?;
        let replace_stack = request.get("replace_stack").map_or(Ok(false), |v| v.as_bool().ok_or("replace_stack must be boolean"))?;
        if !replace_stack && let Some(previous) = request["name"].as_str().and_then(|name| self.document.mesh.textures.get(name)) {
            if previous.paint.is_some() {
                return Err("Export legacy layers with material_source before replacing this texture. Use a fresh name or explicitly discard with replace_stack".into());
            }
            if !previous.maps.is_empty() && (texture.width,texture.height)!=(previous.width,previous.height) {
                return Err("import dimensions differ from existing channels".into());
            }
            texture.maps.clone_from(&previous.maps);
            if request.get("opacity").is_none() && request.get("alpha_cutoff").is_none() {
                texture.opacity = previous.opacity;
                texture.alpha_cutoff = previous.alpha_cutoff;
            }
        }
        let mut edit = serde_json::to_value(texture).map_err(|error| error.to_string())?;
        for property in ["filter", "double_sided"] {
            edit.as_object_mut().unwrap().remove(property);
            if let Some(value) = request.get(property) { edit[property] = value.clone(); }
        }
        if let Some(opacity) = request.get("opacity") {
            edit["opacity"] = opacity.clone();
        }
        if let Some(cutoff) = request.get("alpha_cutoff") {
            edit["alpha_cutoff"] = cutoff.clone();
        }
        edit["command"] = json!("texture_define");
        edit["name"] = request["name"].clone();
        if let Some(revision) = request.get("revision") {
            edit["revision"] = revision.clone();
        }
        if let Some(object) = request.get("object") {
            edit["object"] = object.clone();
        }
        self.document.execute(edit)
    }

    fn import_native(&mut self, request: &Value) -> Result<Value, String> {
        if request.get("session").is_none() {
            return self.import_file(request, "native mesh");
        }
        if request.get("path").is_some() {
            return Err("provide exactly one native mesh path or session".into());
        }
        let name = request["session"].as_str().ok_or("session must be a workspace name")?;
        if name.trim().is_empty() || name.contains(['/', '\\', ':']) || name.ends_with(['.', ' ']) || name.chars().any(char::is_control) {
            return Err("invalid mesh session".into());
        }
        let root = self.workflow_directory().canonicalize().map_err(|e| e.to_string())?;
        let base = root.parent().filter(|path| path.ends_with(".mesh/workspaces"))
            .ok_or("session import requires a managed .mesh/workspaces destination")?;
        let source = base.join(name).canonicalize().map_err(|e| e.to_string())?;
        if source.parent() != Some(base) {
            return Err("source must be a sibling Mesh workspace".into());
        }
        if source == root {
            return Err("cannot import the current workspace into itself".into());
        }

        let mut edit = request.clone();
        edit.as_object_mut().unwrap().remove("session");
        edit["path"] = json!(source);
        self.document.execute(edit)
    }

    fn import_file(&mut self, request: &Value, format: &str) -> Result<Value, String> {
        let path = request["path"].as_str().ok_or("path is required")?;
        let directory = fs::canonicalize(self.workflow_directory()).map_err(|e| e.to_string())?;
        let path = fs::canonicalize(directory.join(path)).map_err(|e| e.to_string())?;
        if !path.starts_with(&directory) {
            return Err(format!("{format} must remain inside workspace"));
        }
        if path == directory {
            return Err("cannot import the current workspace into itself".into());
        }
        let mut edit = request.clone();
        edit["path"] = json!(path);
        self.document.execute(edit)
    }

    /// Set an offline build's brief without reopening the mesh or creating a debug recording.
    pub fn save_build_intent(root: &Path, description: &str) -> Result<(), Box<dyn std::error::Error>> {
        let _lock = Self::lock_workspace(root)?;
        let mut workflow = crate::workflow::Workflow::open(root)?;
        workflow.set_intent(root, description)?;
        Ok(())
    }

    fn intent(&mut self, request: &Value) -> Result<Value, String> {
        if let Some(value) = request.get("description") {
            let text = value.as_str().ok_or("intent description must be text")?.trim();
            let mut workflow = self.workflow.clone();
            workflow.set_intent(self.workflow_directory(), text)?;
            self.workflow = workflow;
        }
        Ok(json!({"description": self.workflow.intent}))
    }

    fn visual_brief(&mut self, request: &Value) -> Result<Value, String> {
        use crate::workflow::visual_brief;
        let action = request.get("action").map_or(Some("status"), Value::as_str)
            .ok_or("visual_brief action must be text")?;
        let revision = self.document.revision();
        if action == "status" {
            return Ok(self.workflow.visual_brief.status(revision));
        }
        let id = visual_brief::id(request)?;
        let mut workflow = self.workflow.clone();
        match action {
            "set" => {
                let requirement = serde_json::from_value(request["requirement"].clone())
                    .map_err(|e| format!("invalid visual requirement: {e}"))?;
                workflow.visual_brief.set(id.into(), requirement)?;
            }
            "remove" => workflow.visual_brief.remove(id)?,
            "review" => {
                let mut observation: visual_brief::Observation = serde_json::from_value(request["observation"].clone())
                    .map_err(|e| format!("invalid visual observation: {e}"))?;
                let evidence = &observation.evidence;
                let record = self.read(&format!("/sessions/{}/events/{}", evidence.session, evidence.event))?;
                let summary = &record["summary"];
                if summary["ok"] != true || !matches!(summary["command"].as_str(), Some("capture" | "compare_reference" | "review_run")) {
                    return Err("visual evidence must be a successful capture, comparison or review run".into());
                }
                if summary["revision_after"].as_u64() != Some(revision) {
                    return Err("visual evidence is stale; capture the current mesh again".into());
                }
                observation.revision = revision;
                workflow.visual_brief.review(id, observation)?;
            }
            _ => return Err("unknown visual_brief action; use status, set, review or remove".into()),
        }
        workflow.save(self.workflow_directory())?;
        self.workflow = workflow;
        Ok(self.workflow.visual_brief.status(revision))
    }

    pub fn execute(&mut self, request: Value) -> Value {
        self.execute_bound(request, None, EditMode::Immediate)
    }

    pub fn execute_step(&mut self, request: Value, bindings: &mut crate::composition::Bindings) -> Value {
        self.batch_step(request, bindings, false)
    }

    pub fn preview_spatial(&self) -> Value {
        crate::diagnostics::preview_spatial(&self.document.mesh, self.revision())
    }

    pub fn batch_summary(&self) -> Value {
        let mesh = &self.document.mesh;
        json!({
            "revision": self.revision(),
            "counts": {"objects":mesh.objects.len(),"vertices":mesh.vertices.len(),"faces":mesh.faces.len()},
            "validation": self.state["validation"]
        })
    }

    pub fn supports_summary(step: &Value) -> bool {
        if step.get("response").is_some() {
            return false;
        }
        matches!(step["command"].as_str(), Some("object_duplicate" | "vertex_color_set" | "query_mesh" | "collection_create" | "collection_update" | "collection_delete")) || Self::supports_preview_summary(step)
    }

    pub fn supports_preview_summary(step: &Value) -> bool {
        if step.get("response").is_some() {
            return false;
        }
        matches!(step["command"].as_str(), Some("object_delete" | "solid_boolean" | "revolve" | "sweep" | "mold_panel" | "extrude_polygon" | "object_profile" | "object_instance" | "object_move" | "object_rotate" | "object_scale" | "object_create_box" | "object_add_box" | "uv_project" | "texture_assign" | "texture_assign_many" | "material_import"))
    }

    pub fn run_summary_edits(&mut self, commands: &[Value]) -> Option<Value> {
        if self.debug_session || commands.iter().any(|step| !Self::supports_summary(step) || step["command"] == "query_mesh" || step.get("as").is_some()) {
            return None;
        }
        let before = self.revision();
        let mut output = json!({"ok":true,"completed":commands.len()});
        let bindings = crate::composition::Bindings::default();
        for (index, step) in commands.iter().enumerate() {
            let mut request = step.clone();
            let result = bindings.prepare(&mut request).and_then(|_| {
                if request["command"] == "material_import" {
                    return self.import_material(&request, false);
                }
                self.document.execute_with_inspection(request, false)
            });
            self.command_id += 1;
            if let Err(error) = result {
                output = json!({"ok":false,"completed":index,"failed_command":index+1,"error":error});
                break;
            }
            self.construction.observe(step);
        }

        if before != self.revision() {
            self.picks.clear();
            self.state = self.document.execute(json!({"command":"inspect"})).expect("inspect is read-only");
        }
        Some(output)
    }

    pub fn flush_batch(&self) -> std::io::Result<()> {
        if !self.debug_session && let Some(workspace) = &self.workspace {
            self.save_edit(workspace, None)?;
        }
        Ok(())
    }

    pub fn batch_step(&mut self, mut request: Value, bindings: &mut crate::composition::Bindings, defer_save: bool) -> Value {
        let name = match bindings.prepare(&mut request) {
            Ok(name) => name,
            Err(error) => return json!({"ok":false,"error":error}),
        };
        let mode = if defer_save { EditMode::DeferSave } else { EditMode::Immediate };
        self.execute_bound(request, name.map(|name| (bindings, name)), mode)
    }

    // Only compact, unbound position edits can reuse the topology from the start of the batch.
    pub fn run_position_edits(&mut self, commands: &[Value]) -> Option<Value> {
        if self.debug_session {
            return None;
        }
        for step in commands {
            if !Document::position_only(step["command"].as_str()?) {
                return None;
            }
            if step.get("as").is_some() || step.get("response").is_some_and(|v| v != "compact") {
                return None;
            }
        }

        let before = self.revision();
        let bindings = crate::composition::Bindings::default();
        let mut replies = Vec::with_capacity(commands.len());
        let mut output = json!({"ok":true});
        for step in commands {
            let mut request = step.clone();
            let reply = match bindings.prepare(&mut request) {
                Ok(_) => self.execute_bound(request, None, EditMode::PositionBatch),
                Err(error) => json!({"ok":false,"error":error}),
            };
            let failed = reply["ok"] != true;
            replies.push(reply);
            if failed {
                output["ok"] = json!(false);
                output["failed_command"] = json!(replies.len());
                break;
            }
        }

        // A failed batch still publishes its successful prefix.
        if self.revision() != before {
            self.state = self.document.execute(json!({"command":"inspect"})).expect("inspect is read-only");
        }
        output["replies"] = Value::Array(replies);
        Some(output)
    }

    fn position_result(&mut self, request: &Value) -> Result<Value, String> {
        let mut result = self.document.execute_with_inspection(request.clone(), false)?;
        let mesh = &self.document.mesh;
        for field in ["topology", "validation", "geometry"] {
            result[field] = self.state[field].clone();
        }
        result["revision"] = json!(self.revision());
        result["history"] = json!({"undo":self.document.undo.len(),"redo":self.document.redo.len()});
        result["counts"] = json!({"vertices":mesh.vertices.len(),"faces":mesh.faces.len(),"objects":mesh.objects.len(),"collections":mesh.collections.len()});
        result["selection"] = json!(mesh.selection);
        Ok(result)
    }

    fn remember_pick(&mut self, result: &mut Value) {
        let apply = &result["apply"];
        let field = if apply.get("faces").is_some() { "faces" } else { "vertices" };
        let Some(values) = apply[field].as_array() else { return };
        if values.len() <= 8 {
            return;
        }

        let Some(ids) = values.iter().map(Value::as_u64).collect::<Option<Vec<_>>>() else { return };
        let token = format!("{}-{}", self.id, self.command_id);
        let revision = self.revision();
        if self.picks.len() >= 8 {
            self.picks.pop_front();
        }

        result["pick_ref"] = json!(token);
        self.picks.push_back(TemporaryPick { token, revision, field, ids });
    }

    fn resolve_pick(&self, request: &mut Value) -> Result<(), String> {
        if !matches!(request["command"].as_str(), Some("select" | "selection_define")) {
            return Ok(());
        }

        for field in ["vertices", "faces"] {
            let Some(token) = request[field].get("pick") else { continue };
            let pick = self.picks.iter().find(|entry| token == &entry.token);
            let Some(pick) = pick else {
                return Err("expired or unknown pick reference; capture and pick again".into());
            };
            if pick.revision != self.revision() {
                return Err("stale pick reference; capture and pick again".into());
            }

            if field != pick.field || request[field].as_object().unwrap().len() != 1 {
                return Err("use the pick reference in its original selection field".into());
            }

            request[field] = json!(pick.ids);
        }
        Ok(())
    }

    fn execute_bound(&mut self, mut request: Value, binding: Option<(&mut crate::composition::Bindings, String)>, mode: EditMode) -> Value {
        if let Err(error) = self.resolve_pick(&mut request) {
            return json!({"ok":false,"error":error});
        }
        let started = Instant::now();
        let before_revision = json!(self.revision());
        let result = if request
            .get("response")
            .is_some_and(|v| v != "compact" && v != "full")
        {
            Err("response must be compact or full".into())
        } else if request["command"] == crate::help::COMMAND {
            crate::help::execute(&request, &self.document.mesh, self.document.revision())
        } else if request["command"]=="animation_set" && request["transfer"].get("path").is_some(){
            (||{
                let spec=&request["transfer"];
                let source=crate::rig::study::read_reference(self.workflow_directory(),spec["path"].as_str().ok_or("workspace reference path required")?)?;
                let mut edit=request.clone();
                edit["clip"]=crate::rig::study::transfer(&source,self.document.mesh.rig.as_ref().ok_or("missing rig")?,&self.document.mesh.vertices,spec)?;
                edit.as_object_mut().unwrap().remove("transfer");
                self.document.execute(edit)
            })()
        } else if request["command"]=="query_animation" && request["kind"]=="analysis" && request.get("path").is_some(){
            (||{
                let source=crate::rig::study::read_reference(self.workflow_directory(),request["path"].as_str().ok_or("reference path required")?)?;
                crate::rig::study::analyze(self.document.mesh.rig.as_ref().ok_or("missing rig")?,request["clip"].as_str().ok_or("clip required")?,&request,Some(&source))
            })()
        } else if request["command"] == "model_stage" {
            self.model_stage(&request)
        } else if request["command"] == "intent" {
            self.intent(&request)
        } else if request["command"] == "visual_brief" {
            self.visual_brief(&request)
        } else if request["command"] == "export_verify" {
            if request.get("path").is_none() {Err("export_verify requires a workspace file path".into())}
            else {self.verify_export(&request,&Value::Null).map(|(receipt,_)|receipt)}
        } else if request["command"] == "query_mesh" && request["kind"] == "objects" && request["if_revision"].as_u64() == Some(self.revision()) {
            Ok(json!({"unchanged":true,"revision":self.revision()}))
        } else if request["command"] == "material_source" {
            self.material_source(&request)
        } else if request["command"] == "material_import" {
            self.import_material(&request, true)
        } else if request["command"] == "texture_import" {
            self.import_texture(&request)
        } else if request["command"] == "import_mesh" {
            self.import_native(&request)
        } else if request["command"] == "import_glb" {
            self.import_file(&request, "GLB")
        } else if request["command"] == "import_obj" {
            self.import_file(&request, "OBJ")
        } else if request["command"] == "import_fbx" {
            self.import_file(&request, "FBX")
        } else if request["command"] == "query_record" {
            self.query_record(&request)
        } else if request["command"] == "compare_reference" {
            self.compare_reference(&request)
        } else if matches!(
            request["command"].as_str(),
            Some("review_define" | "review_update" | "review_run" | "query_reviews")
        ) {
            self.review_command(&request)
        } else if matches!(
            request["command"].as_str(),
            Some(
                "reference_landmarks"
                    | "reference_view"
                    | "project_reference"
                    | "fit_reference"
                    | "move_in_reference"
            )
        ) {
            self.reference_command(&request)
        } else if matches!(request["command"].as_str(), Some("resource_add" | "query_resources")) {
            self.execute_resources(&request)
        } else if mode == EditMode::PositionBatch {
            self.position_result(&request)
        } else {
            self.document.execute(request.clone())
        };
        let duration = started.elapsed().as_secs_f64() * 1000.0;
        let state_changed = before_revision.as_u64() != Some(self.document.revision());
        if state_changed {
            self.picks.clear();
        }
        let changed = if state_changed && mode == EditMode::PositionBatch {
            !self.brief_edit_nudged && self.state["mesh"] != json!(self.document.mesh)
        } else if state_changed {
            // Ordinary edits already computed the full inspection. Transaction and workflow
            // replies can have different shapes and still need a fresh snapshot.
            let snapshot = result.as_ref().ok().and_then(|value| {
                if value["revision"].as_u64() != Some(self.document.revision()) {
                    return None;
                }
                let fields = self.state.as_object()?.keys();
                fields.map(|k| Some((k.clone(), value.get(k)?.clone()))).collect::<Option<serde_json::Map<_, _>>>()
            });
            let state = match snapshot {
                Some(fields) => Value::Object(fields),
                None => self.document.execute(json!({"command":"inspect"})).expect("inspect is read-only"),
            };
            let changed = self.state["mesh"] != state["mesh"];
            self.state = state;
            changed
        } else {
            false
        };
        self.command_id += 1;
        let id = self.command_id;
        let full = match result {
            Ok(value) => json!({"ok":true,"result":value}),
            Err(error) => json!({"ok":false,"error":error}),
        };
        if let Some((bindings, name)) = binding && full["ok"] == true {
            bindings.record(name, &full["result"]);
        }
        let mut output = full.clone();
        if request["command"] == "pick" && output["ok"] == true {
            self.remember_pick(&mut output["result"]);
        }
        let checkpoint = matches!(request["command"].as_str(), Some("inspect" | "review_run" | "export" | "export_verify"));
        let initial_edit = changed && !self.brief_edit_nudged;
        if initial_edit {
            self.brief_edit_nudged = true;
        }

        if request["response"] != "full" && output["ok"] == true {
            let command = request["command"].as_str().unwrap_or("");
            let result = &mut output["result"];
            if let Err(error) = self.artifacts(result, command, id) {
                output["artifact_error"] = json!(error);
            }
            let paged_query = (command == "import_fbx" && request["mode"] == "inspect")
                || command == "project_reference"
                || command == "query_rig"
                || command == "query_animation"
                || command == "animation_sample"
                || command == "query_uv"
                || command == "query_texture_faces"
                || command == "query_vertex_colors"
                || command == "inspect_fit"
                || command == "material_handoff"
                || command == "inspect_uv"
                || command == crate::help::COMMAND
                || command == "query_neighborhood"
                || command == "query_mesh"
                || command == "query_components"
                || command == "query_constructions"
                || command == "surface_region"
                || command == "query_boundaries"
                || command == "inspect_defects"
                || command == "query_reviews"
                || command == "model_stage"
                || command == "intent"
                || command == "visual_brief"
                || command == "query_instance"
                || command == "query_record"
                || matches!(command, "resource_add" | "query_resources");
            if !paged_query {
                let result = output["result"].take();
                output["result"] = if mode == EditMode::PositionBatch {
                    responses::compact_fields(result, "/mesh/selection")
                } else {
                    responses::compact(result)
                };
                if command=="review_run" && let Some(coverage)=full["result"].get("coverage") {
                    output["result"]["coverage"]=coverage.clone();
                }
                if command=="review_run" && let Some(receipt)=full["result"].get("export_verification") {
                    output["result"]["export_verification"]=json!({"status":receipt["status"],"artifact_hash":receipt["artifact_hash"],"bytes":receipt["bytes"],"format":receipt["format"]});
                }
            }
        }
        let resume = request["command"] == "query_mesh" && request["kind"] == "objects"
            && !self.brief_edit_nudged && request["offset"].as_u64().unwrap_or(0) == 0;
        if full["ok"] == true && (checkpoint || resume)
            && let Some(intent) = &self.workflow.intent
            && let Some(fields) = output["result"].as_object_mut()
        {
            fields.insert("modelling_intent".into(), json!(intent));
        }
        if full["ok"] == true && (checkpoint || initial_edit)
            && (self.workflow.intent.is_none() || !self.workflow.visual_brief.is_empty())
        {
            if let Some(advice) = self.workflow.visual_brief.advice(self.document.revision()) {
                output["result"]["brief_advice"] = advice;
            }
        }
        if output["ok"] == true && request["suggestions"] != false {
            if (request["command"] == "intent" || resume)
                && let Some(description) = &self.workflow.intent
                && let Some(advice) = suggestions::brief(description, &mut self.suggested)
            {
                output["result"]["suggestion"] = advice;
            } else if full["result"]["suggestion"].is_object() {
                let hint = &full["result"]["suggestion"]["request"];
                let kind = match hint["intent"].as_str() {
                    Some("Volume first") => "volume",
                    Some("Intersecting profiles") => "profiles",
                    Some("Density transition") => "density",
                    Some("Surface refinement") => "curvature",
                    _ => "section",
                };
                if !self.suggested.insert(kind) {
                    output["result"].as_object_mut().unwrap().remove("suggestion");
                }
            } else if let Some((kind, suggestion)) = suggestions::for_result(&self.document.mesh, &request, &full["result"], &self.suggested) {
                self.suggested.insert(kind);
                output["result"]["suggestion"] = suggestion;
            }
        }
        if output["ok"] == true && request["suggestions"] != false
            && (request["command"] != "transaction" || full["result"]["committed"] == true)
            && self.construction.observe(&request)
        {
            self.construction.suggest_for_document(&mut output["result"], &mut self.suggested, self.workflow.intent.as_deref(), &self.document);
        }
        let evidence = full["ok"] == true && matches!(request["command"].as_str(), Some("capture" | "compare_reference" | "review_run" | "export_verify" | "export"));
        let mut project_saved = self.workspace.as_ref().filter(|_| state_changed).map(|_| false);
        let persistence = (|| -> std::io::Result<()> {
            if state_changed && (mode == EditMode::Immediate || self.debug_session) && let Some(workspace) = &self.workspace {
                let edit = (full["ok"] == true).then_some(&request);
                self.save_edit(workspace, edit)?;
                project_saved = Some(true);
            }
            if !self.debug_session && !evidence {
                return Ok(());
            }

            if !self.debug_session && self.events.is_empty() {
                self.initialize_recording()?;
            } else if state_changed || !self.debug_session {
                self.write_snapshot(id)?;
                self.snapshot = id;
            }

            let trace = json!({"session":self.id,"event":id,"record":format!("/sessions/{}/events/{id}",self.id)});
            output["trace"] = trace;
            let summary = json!({"id":id,"command":request["command"],"ok":full["ok"],"timestamp_ms":SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis(),"duration_ms":duration,"request_bytes":request.to_string().len(),"response_bytes":output.to_string().len(),"full_response_bytes":full.to_string().len(),"revision_before":before_revision,"revision_after":self.state["revision"],"changed":changed,"snapshot":self.snapshot});
            let event = RecordedEvent {
                summary: &summary,
                input: &request,
                output: &output,
                full_output: &full,
            };
            self.write(&format!("events/{id}.json"), &event)?;
            self.events.push(summary);
            if let Err(error) = self.write("index.json", &self.index()) {
                self.events.pop();
                return Err(error);
            }
            Ok(())
        })();
        if let Err(error) = persistence {
            output.as_object_mut().unwrap().remove("trace");
            output["recording_error"] = json!(error.to_string());
            output["persistence"] = json!({
                "revision": self.state["revision"],
                "revision_changed_in_memory": state_changed,
                "project_saved": project_saved
            });
        }
        output
    }

    pub fn read(&self, route: &str) -> Result<Value, String> {
        let active = (self.debug_session || !self.events.is_empty()).then_some((self.id.as_str(), !self.events.is_empty()));
        Self::read_recordings(&self.root, self.workspace(), active, route)
    }

    pub fn read_saved_recordings(workspace: &Path, route: &str) -> Result<Value, String> {
        let root = workspace.join("sessions");
        let root = match fs::canonicalize(&root) {
            Ok(resolved) if resolved.starts_with(workspace) => resolved,
            Ok(_) => return Err("recordings directory resolves outside the workspace".into()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => root,
            Err(error) => return Err(error.to_string()),
        };
        Self::read_recordings(&root, Some(workspace), None, route)
    }

    fn read_recordings(
        root: &Path,
        workspace: Option<&Path>,
        active: Option<(&str, bool)>,
        route: &str,
    ) -> Result<Value, String> {
        if route == "/sessions/workspace" {
            let listing = Self::read_recordings(root, workspace, active, "/sessions")?;
            let mut events = vec![];
            let mut initial_session = listing["current"].as_str();
            for id in listing["sessions"].as_array().unwrap().iter().rev() {
                let id = id.as_str().unwrap();
                let index =
                    Self::read_recordings(root, workspace, active, &format!("/sessions/{id}"))?;
                for event in index["events"].as_array().ok_or("invalid session index")? {
                    if events.is_empty() {
                        initial_session = Some(id);
                    }
                    let mut event = event.clone();
                    event["session"] = json!(id);
                    event["source_event"] = event["id"].clone();
                    event["id"] = json!(events.len() + 1);
                    events.push(event);
                }
            }
            return Ok(json!({"id":"workspace","initial_session":initial_session,"events":events}));
        }
        if route == "/sessions" {
            let entries = match fs::read_dir(root) {
                Ok(entries) => Some(entries),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound && active.is_none() => {
                    None
                }
                Err(error) => return Err(error.to_string()),
            };
            let mut ids: Vec<String> = entries
                .into_iter()
                .flatten()
                .filter_map(Result::ok)
                .filter(|entry| entry.path().join("index.json").is_file())
                .filter_map(|entry| entry.file_name().into_string().ok())
                .filter(|id| Self::valid_session_id(id))
                .collect();
            ids.sort();
            ids.reverse();
            let current = active
                .map(|(id, _)| id)
                .or_else(|| ids.first().map(String::as_str));
            let preferred = if !active.is_some_and(|(_, has_events)| has_events) {
                ids.iter()
                    .find(|id| {
                        let index = Self::read_recording_file(
                            root,
                            root.join(id).join("index.json"),
                            active.is_none(),
                        )
                        .ok();
                        index
                            .and_then(|value| {
                                value["events"].as_array().map(|events| !events.is_empty())
                            })
                            .unwrap_or(false)
                    })
                    .map(String::as_str)
                    .or(current)
            } else {
                current
            };
            return Ok(
                json!({"current":current,"preferred":preferred,"sessions":ids,"workspace":workspace,"timeline":current.map(|_| "workspace")}),
            );
        }
        let parts: Vec<_> = route.trim_start_matches('/').split('/').collect();
        let path = match parts.as_slice() {
            ["sessions", id] if Self::valid_session_id(id) => root.join(id).join("index.json"),
            ["sessions", id, kind, number]
                if (*kind == "events" || *kind == "states")
                    && Self::valid_session_id(id)
                    && number.parse::<usize>().is_ok() =>
            {
                root.join(id).join(kind).join(format!("{number}.json"))
            }
            _ => return Err("unknown session route".into()),
        };
        let mut record = Self::read_recording_file(root, path, active.is_none())?;
        if let Some(directory) = workspace && parts.get(2) == Some(&"states") {
            texture_files::expand(directory, &mut record).map_err(|e| e.to_string())?;
        }
        Ok(record)
    }

    fn read_recording_file(root: &Path, path: PathBuf, read_only: bool) -> Result<Value, String> {
        let compressed = path.with_extension("json.gz");
        let path = if !path.exists() && compressed.is_file() { compressed } else { path };
        let path = if read_only {
            let resolved = fs::canonicalize(path).map_err(|error| error.to_string())?;
            if !resolved.starts_with(root) {
                return Err("recording resolves outside the workspace recordings directory".into());
            }
            resolved
        } else {
            path
        };
        if path.extension().is_some_and(|ext| ext == "gz") {
            let file = fs::File::open(path).map_err(|e| e.to_string())?;
            let gzip = flate2::read::GzDecoder::new(file);
            return serde_json::from_reader(std::io::BufReader::new(gzip)).map_err(|e| e.to_string());
        }
        let bytes = fs::read(path).map_err(|error| error.to_string())?;
        serde_json::from_slice(&bytes).map_err(|error| error.to_string())
    }

    fn valid_session_id(id: &str) -> bool {
        !id.is_empty() && id.bytes().all(|byte| byte.is_ascii_digit() || byte == b'-')
    }
}
