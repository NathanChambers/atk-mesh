mod image_lasso;
mod opening_feature;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

mod alignment;
mod animated_glb;
mod atlas;
mod appearance_tools;
pub mod base64;
mod camera_fit;
mod cleanup;
mod panel_cut;
mod panel_fit;
mod assembly;
pub mod command_catalog;
mod families;
pub mod composition;
mod collections;
mod comparison;
mod connected;
mod constraints;
mod construction;
mod diagnostics;
mod export_groups;
mod fbx;
mod fbx_import;
mod form_guides;
mod surface_controls;
mod surface_intent;
mod surface_query;
mod layout;
mod structure;
mod guide_fit;
mod edge_flow;
pub use techniques::search as discover_techniques;
pub use suggestions::Construction;
mod techniques;
mod geometry;
mod guide_strips;
mod glb;
mod help;
mod inspection;
mod instances;
mod native_import;
mod material_handoff;
mod material_bind;
mod cage;
mod fitting;
mod grab;
mod remesh;
mod material;
mod modeling;
mod normals;
mod normal_bake;
mod objects;

mod physical_constraints;
mod texture_channels;
mod profiles;
mod projection;
mod regions;
mod render;
mod rig;
mod production;
pub mod responses;
pub mod reconstruction;
pub mod mesh_tree;
pub mod session;
mod suggestions;
mod shaping;
mod stl;
mod stretch;
mod solid;
mod subdivision;
mod landmarks;
mod selections;
mod picking;
mod sections;
mod surface;
mod surface_ops;
mod source_metrics;
mod texture_scope;
mod sweep;
mod topology;
mod transactions;
mod patches;
mod surface_build;
mod surface_region;
pub mod feedback;
mod uv;
mod vertex_colors;
mod workflow;

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ModelShader {
    SimpleLit,
    StandardPbr,
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Mesh {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) default_shader: Option<ModelShader>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) modern_material_defaults: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    rig: Option<rig::Rig>,
    #[serde(default, skip_serializing_if = "production::Motion::empty")]
    motion: production::Motion,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub constructions: BTreeMap<String, modeling::Construction>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub intersection_allowances: Vec<diagnostics::Allowance>,
    #[serde(skip)]
    defer_validation: bool,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub components: BTreeMap<u64, construction::Component>,
    #[serde(default, skip_serializing_if = "crate::construction::is_zero")]
    component_id_high_watermark: u64,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub vertex_colors: BTreeMap<u64, [f64; 3]>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub uvs: BTreeMap<u64, BTreeMap<u64, [f64; 2]>>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) projection_regions: BTreeMap<u64, [f64; 4]>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub textures: BTreeMap<String, std::sync::Arc<uv::Texture>>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub face_textures: BTreeMap<u64, String>,
    pub vertices: BTreeMap<u64, [f64; 3]>,
    pub faces: BTreeMap<u64, Vec<u64>>,
    pub selection: BTreeSet<u64>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    named_selections: BTreeMap<String, selections::Selection>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    form_guides: BTreeMap<String, form_guides::FormGuide>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    surface_controls: BTreeMap<String, surface_controls::Control>,
    #[serde(default, skip_serializing_if = "surface_intent::Library::empty")]
    surfaces: surface_intent::Library,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    structures: BTreeMap<String, structure::Model>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    landmarks: BTreeMap<String, landmarks::Landmark>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub flat_faces: BTreeSet<u64>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    panel_normals: BTreeMap<u64, Vec<[f64; 3]>>,
    #[serde(default)]
    pub objects: BTreeMap<u64, objects::MeshObject>,
    #[serde(default)]
    object_id_high_watermark: u64,
    #[serde(default)]
    pub collections: BTreeMap<u64, collections::Collection>,
    #[serde(default)]
    pub primary_collections: BTreeMap<u64, u64>,
    #[serde(default)]
    collection_id_high_watermark: u64,
    #[serde(default)]
    vertex_id_high_watermark: u64,
    #[serde(default)]
    face_id_high_watermark: u64,
}

impl Mesh {
    fn add_vertex(&mut self, point: [f64; 3]) -> Result<u64, String> {
        let maximum = self.vertices.keys().next_back().copied().unwrap_or(0);
        let id = self
            .vertex_id_high_watermark
            .max(maximum)
            .checked_add(1)
            .ok_or("vertex IDs exhausted")?;
        self.vertex_id_high_watermark = id;
        self.vertices.insert(id, point);
        Ok(id)
    }

    fn add_face(&mut self, vertices: Vec<u64>) -> Result<u64, String> {
        let maximum = self.faces.keys().next_back().copied().unwrap_or(0);
        let id = self
            .face_id_high_watermark
            .max(maximum)
            .checked_add(1)
            .ok_or("face IDs exhausted")?;
        self.face_id_high_watermark = id;
        self.faces.insert(id, vertices);
        Ok(id)
    }
}

#[derive(Clone)]
struct View {
    revision: u64,
    points: BTreeMap<u64, [f64; 3]>,
    camera: projection::Camera,
    visibility: render::CaptureVisibility,
}

pub struct Document {
    mesh: Mesh,
    revision: u64,
    undo: Vec<Mesh>,
    redo: Vec<Mesh>,
    views: BTreeMap<u64, View>,
    next_view: u64,
    transaction_preview: Option<transactions::Prepared>,
}

impl Default for Document {
    fn default() -> Self {
        Self { mesh: cube(), ..Self::empty() }
    }
}

impl Document {
    fn position_only(command: &str) -> bool {
        matches!(command, "move_vertices" | "object_move")
    }

    pub fn empty() -> Self {
        Self {
            mesh: Mesh {
                default_shader: Some(ModelShader::SimpleLit),
                modern_material_defaults: true,
                ..Mesh::default()
            },
            revision: 0,
            undo: vec![],
            redo: vec![],
            views: BTreeMap::new(),
            next_view: 1,
            transaction_preview: None,
        }
    }

    pub(crate) fn read_saved(source: &str) -> Result<Self, Box<dyn std::error::Error>> {
        let project: Value = serde_json::from_str(source.trim_start_matches('\u{feff}'))?;
        Self::from_saved_value(project)
    }

    fn from_saved_value(project: Value) -> Result<Self, Box<dyn std::error::Error>> {
        let saved_revision = project["revision"].as_u64().filter(|revision| *revision < u64::MAX);
        let mut document = Self::empty();
        document.execute_recipe_step(json!({"command":"load","project":project}))?;
        document.undo.clear();
        if let Some(revision) = saved_revision {
            document.revision = revision;
        }
        Ok(document)
    }

    pub fn saved_thumbnail(source: &str) -> Result<Vec<u8>, String> {
        let document = Self::read_saved(source).map_err(|error| error.to_string())?;
        render::thumbnail(&document.mesh)
    }

    pub fn workspace_thumbnail(project: Value) -> Result<Vec<u8>, String> {
        let document = Self::from_saved_value(project).map_err(|error| error.to_string())?;
        render::thumbnail(&document.mesh)
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub(crate) fn project_version(&self) -> u64 {
        if self.mesh.modern_material_defaults { return 9; }
        if self.mesh.textures.values().any(|texture| texture.paint.is_some()) {
            return 8;
        }
        if self.mesh.rig.is_some() {
            return 7;
        }
        if !self.mesh.components.is_empty()
            || self.mesh.component_id_high_watermark != 0
            || !self.mesh.intersection_allowances.is_empty()
            || !self.mesh.constructions.is_empty()
        {
            return 6;
        }
        if self
            .mesh
            .textures
            .values()
            .any(|texture| texture.paint.is_some() || !texture.maps.is_empty())
        {
            return 4;
        }
        let no_appearance = self.mesh.uvs.is_empty()
            && self.mesh.textures.is_empty()
            && self.mesh.face_textures.is_empty()
            && self.mesh.vertex_colors.is_empty();
        if no_appearance { 2 } else { 3 }
    }

    pub fn execute(&mut self, request: Value) -> Result<Value, String> {
        self.execute_with_inspection(request, true)
    }

    /// Apply a recipe step with normal validation and history, skipping the unused inspection.
    pub fn execute_recipe_step(&mut self, request: Value) -> Result<(), String> {
        self.execute_with_inspection(request, false)?;
        Ok(())
    }

    fn execute_with_inspection(&mut self, request: Value, inspect: bool) -> Result<Value, String> {
        self.execute_step(request, inspect, false)
    }

    fn execute_step(&mut self, mut request: Value, inspect: bool, intermediate: bool) -> Result<Value, String> {
        if families::is_family(&request) {
            return families::execute(self, request);
        }
        selections::expand(&self.mesh, &mut request)?;
        let request = modeling::resolve_request(&self.mesh, request)?;
        let request = self.collection_request(request)?;
        let command = request["command"].as_str().ok_or("command is required")?;
        command_catalog::validate_chart_selector(command, &request)?;
        if let Some(expected) = request["revision"].as_u64()
            && expected != self.revision
        {
            return Err("stale document revision".into());
        }

        match command {
            help::COMMAND => help::execute(&request, &self.mesh, self.revision),
            "transaction" => transactions::execute(self, &request),
            "inspect" => {
                let mut result = self.inspect();
                result["source_metrics"] = source_metrics::inspect(&self.mesh, &request)?;
                if let Some(limits) = request.get("constraints") {
                    if ["objects", "faces", "region"].iter().any(|key| request.get(key).is_some()) {
                        return Err("constraint checks accept the whole mesh or one object".into());
                    }
                    let object = request["object"].as_u64();
                    let checks = source_metrics::constraints(&self.mesh, object, limits, &result["source_metrics"])?;
                    result["constraint_results"] = json!(checks);
                }
                Ok(result)
            }
            "query_components" => construction::query(&self.mesh, &request, self.revision),
            "query_constructions" => responses::slice(&json!(self.mesh.constructions), &request),
            "surface_region" => surface_region::inspect(&self.mesh, &request, self.revision),
            "query_boundaries" => {
                surface_ops::query_boundaries(&self.mesh, &request, self.revision)
            }
            "inspect_defects" => diagnostics::inspect(&self.mesh, &request, self.revision),
            "measure_clearance" => diagnostics::clearance(&self.mesh, &request),
            "inspect_fit" => fitting::inspect(&self.mesh, &request, self.revision),
            "inspect_volume" => diagnostics::volume(&self.mesh, &request),
            "query_uv" => uv::query(&self.mesh, &request, self.revision),
            "query_texture_faces" => texture_scope::query(&self.mesh, &request, self.revision),
            "query_vertex_colors" => vertex_colors::query(&self.mesh, &request, self.revision),
            "material_handoff" => material_handoff::query(&self.mesh, &request, self.revision),
            "inspect_uv" => uv::inspect(&self.mesh, &request, self.revision),
            "capture_uv" => uv::capture(&self.mesh, &request, self.revision),
            "texture_export" => uv::export_texture(&self.mesh, &request),
            "bake_surface_map" => normal_bake::export(&self.mesh, &request, self.revision),
            "query_mesh" => responses::query_mesh(&self.mesh, &request, self.revision),
            "import_fbx" if request["mode"]=="inspect" => fbx_import::import(&mut self.mesh,&request),
            "query_rig" if request["kind"]=="roles" => rig::study::characterize(self.mesh.rig.as_ref().ok_or("missing rig")?),
            "query_rig" => Ok(rig::query(&self.mesh, &request)),
            "query_animation" => rig::query_animation(&self.mesh, &request, self.revision),
            "animation_sample" => rig::sample_query(&self.mesh, &request, self.revision),
            "query_instance" => instances::query(&self.mesh, &request, self.revision),
            "query_neighborhood" => inspection::nearby(&self.mesh, &request, self.revision),
            "inspect_region" => objects::region(&self.mesh, &request, self.revision),
            "inspect_profile" => profiles::inspect(&self.mesh, &request, self.revision),
            "inspect_loop" => shaping::inspect_loop(&self.mesh, &request),
            "query_form_guides" => form_guides::query(&self.mesh, &request, self.revision),
            "query_surface_controls" => surface_controls::query(&self.mesh, &request, self.revision),
            "inspect_continuity" => surface_controls::continuity(&self.mesh, &request, self.revision),
            "probe_surface" => surface_query::query(&self.mesh,&request,self.revision),
            "inspect_structure" | "preview_structure" => structure::query(&self.mesh, &request, self.revision),
            "inspect_topology" | "query_surfaces" => surface_intent::query(&self.mesh,&request,self.revision),
            "query_surface_deviation" => guide_fit::query(&self.mesh, &request, self.revision),
            "inspect_surface_bends" => {
                let (mut report, _) = subdivision::continuity::evaluate(&self.mesh, &request)?;
                report["revision"] = json!(self.revision);
                Ok(report)
            }
            "inspect_edge_flow" | "select_guide_band" => edge_flow::inspect(&self.mesh, &request, self.revision),
            "remesh_surface" if request.get("preview").is_some() => {
                let preview = request["preview"].as_bool().ok_or("preview must be boolean")?;
                let mut apply = request.clone();
                apply.as_object_mut().unwrap().remove("preview");
                if !preview {
                    return self.execute(apply);
                }
                apply["revision"] = json!(self.revision);
                let mut scratch = Self { mesh: self.mesh.clone(), revision: self.revision, ..Self::empty() };
                let mut report = scratch.execute(apply.clone())?;
                report["revision"] = json!(self.revision);
                report["apply"] = apply;
                Ok(report)
            }
            "preview_patch" => {
                let mut preview = edge_flow::route(&mut self.mesh.clone(), &request)?;
                preview["revision"] = json!(self.revision);
                if let Some(apply) = preview.get_mut("apply") {
                    apply["revision"] = json!(self.revision);
                }
                Ok(preview)
            }
            "query_selections" => selections::query(&self.mesh, &request, self.revision),
            "query_landmarks" => landmarks::query(&self.mesh, &request, self.revision),
            "inspect_section" => sections::inspect(&self.mesh, &request, self.revision),
            "inspect_shading" => regions::inspect(&self.mesh, &request, self.revision),
            "inspect_patch" => {
                if request.get("view_id").is_none() && request.get("rect").is_none() {
                    if request.get("plane").is_some() || request.get("patch_base").is_some() {
                        return Err("plane and patch_base require a view rectangle".into());
                    }
                    return patches::inspect(&self.mesh, &request, self.revision);
                }
                if ["object", "face", "faces", "region"].iter().any(|key| request.get(*key).is_some()) {
                    return Err("inspect_patch takes either a view rectangle or a mesh patch, not both".into());
                }
                let id = request["view_id"].as_u64().ok_or("view_id is required")?;
                let view = self.views.get(&id).ok_or("unknown or expired view")?;
                if view.revision != self.revision {
                    return Err("stale view: capture again".into());
                }
                let mut result = render::inspect_patch_view(&self.mesh, view, &request)?;
                result["source_view_id"] = json!(id);
                Ok(result)
            }
            "pick" => {
                let id = request["view_id"].as_u64().ok_or("view_id is required")?;
                let view = self.views.get(&id).ok_or("unknown or expired view")?;
                if view.revision != self.revision {
                    return Err("stale view: capture again".into());
                }
                picking::preview(&self.mesh, view, &request)
            }
            "inspect_lasso" => {
                let id = request["view_id"].as_u64().ok_or("view_id is required")?;
                let view = self.views.get(&id).ok_or("unknown or expired view")?;
                if view.revision != self.revision {
                    return Err("stale view: capture again".into());
                }
                let mut result = render::lasso_preview(&self.mesh, view, &request)?;
                result["view_id"] = json!(id);
                result["revision"] = json!(self.revision);
                Ok(result)
            }
            "inspect_opening" => {
                let id = request["view_id"].as_u64().ok_or("view_id is required")?;
                let view = self.views.get(&id).ok_or("unknown or expired view")?;
                if view.revision != self.revision {
                    return Err("stale view: capture again".into());
                }
                let mut result = opening_feature::inspect(&self.mesh, view, &request, self.revision)?;
                result["view_id"] = json!(id);
                result["camera"] = view.camera.metadata();
                result["visibility"] = view.visibility.metadata();
                Ok(result)
            }
            "capture" => self.capture(&request),
            "capture_views" => session::inspection_views::batch(self, &request),
            "export" => {
                if self.mesh.faces.is_empty() {
                    return Err("cannot export an empty scene; create or import geometry first".into());
                }
                let format = request["format"].as_str().unwrap_or("obj");
                let merge = request.get("merge").map(|value| value.as_str().ok_or("merge must be all or collection")).transpose()?;
                if merge.is_some() && !matches!(format, "glb" | "obj" | "fbx") {
                    return Err("export merge requires GLB, OBJ or FBX".into());
                }
                let filtered = ["solo_objects", "hide_objects", "solo_collections", "hide_collections"].iter().any(|key| request.get(key).is_some());
                if filtered && format != "glb" {
                    return Err("export visibility filters currently require format glb".into());
                }
                let visibility = render::CaptureVisibility::parse(&request, &self.mesh)?;
                let mut result = match format {
                    "obj" => json!({"obj": self.export_obj(&visibility, merge)?}),
                    "fbx" => {
                        json!({"fbx_base64": base64::encode(&fbx::export(&self.mesh, &visibility, merge)?),"format":"fbx","version":7400,"unit":"meter","up_axis":"Y"})
                    }
                    "glb" => {
                        let compact = request["compact_vertices"].as_bool().unwrap_or(false);
                        json!({"glb_base64": base64::encode(&animated_glb::export(&self.mesh, &visibility, merge, compact)?),"format":"glb","version":2,"unit":"meter","up_axis":"Y"})
                    }
                    "stl" => {
                        json!({"stl_base64": base64::encode(&stl::export(&self.mesh)?),"format":"stl","unit":"millimeter","up_axis":"Z"})
                    }
                    _ => return Err("unsupported export format".into()),
                };
                let mut warnings = Vec::new();
                if format == "stl" {
                    warnings.push("STL contains triangle geometry only. Import using millimeters.");
                } else if self.mesh.face_textures.keys().any(|face| {
                    visibility.includes_vertex(&self.mesh.faces[face][0]) && (format != "glb" || !uv::complete(&self.mesh, *face))
                }) {
                    warnings.push("Some assigned textures could not be bound. GLB needs complete face UVs. For other formats, export images with texture_export and bind them in the consuming application.");
                }
                if format == "glb" && self.mesh.face_textures.iter().any(|(face, name)| {
                    let texture = &self.mesh.textures[name];
                    visibility.includes_vertex(&self.mesh.faces[face][0]) && texture.maps.keys().any(|key| texture.alpha_cutoff.is_some() || matches!(key.as_str(), "height" | "specular"))
                }) {
                    warnings.push("Height, specular and cutout detail maps remain available through texture_export.");
                }
                if self.mesh.rig.is_some() && format != "glb" {
                    warnings.push("Export contains rest geometry. Bones, skin weights and clips remain in the native project.");
                }
                if !warnings.is_empty() {
                    result["warnings"] = json!(warnings);
                }
                Ok(result)
            }
            "save" => Ok(json!({"version": self.project_version(), "mesh": self.mesh})),
            "undo" | "redo" => {
                let (source, destination) = if command == "undo" {
                    (&mut self.undo, &mut self.redo)
                } else {
                    (&mut self.redo, &mut self.undo)
                };
                let previous = source.pop().ok_or("history is empty")?;
                destination.push(std::mem::replace(&mut self.mesh, previous));
                self.transaction_preview = None;
                self.revision += 1;
                Ok(self.inspect())
            }
            _ => {
                // The transaction owns rollback. Independent additions already register
                // their component and object, and projections only write UV data.
                if intermediate && self.mesh.defer_validation && transactions::independent(&request) {
                    let operation = self.edit(command, &request)?;
                    if command != "uv_project" {
                        objects::reconcile(&mut self.mesh)?;
                    }
                    self.revision += 1;
                    return Ok(json!({"operation":operation}));
                }
                let previous = self.mesh.clone();
                let operation = match self.edit(command, &request) {
                    Ok(operation) => operation,
                    Err(error) => {
                        self.mesh = previous;
                        return Err(error);
                    }
                };
                if !Self::position_only(command) && !matches!(command, "load" | "cube" | "object_separate_faces") {
                    // Deletion cannot introduce vertices or faces to inherit.
                    if command != "object_delete" {
                        objects::inherit(&previous, &mut self.mesh);
                    }
                    self.mesh
                        .flat_faces
                        .retain(|id| self.mesh.faces.contains_key(id));
                }
                if command != "load" {
                    uv::reconcile(&mut self.mesh);
                    if !Self::position_only(command) && !matches!(command, "object_delete" | "replace_patch" | "regenerate_feature" | "reroute_edge_flow") {
                        construction::inherit(&previous, &mut self.mesh);
                    }
                    construction::reconcile(&mut self.mesh);
                }
                let mut invalidated = Vec::new();
                let validation = objects::reconcile(&mut self.mesh)
                    .and_then(|()| objects::check_scope(&previous, &self.mesh, &request))
                    .and_then(|()| instances::finish(&previous, &mut self.mesh, &request))
                    .and_then(|()| {
                        if command != "load" {
                            uv::reconcile(&mut self.mesh);
                            rig::reconcile(&mut self.mesh);
                            panel_cut::reconcile(&previous, &mut self.mesh);
                        }
                        Ok(())
                    })
                    .and_then(|()| objects::reconcile(&mut self.mesh))
                    .and_then(|()| collections::validate(&self.mesh))
                    .and_then(|()| construction::validate(&self.mesh))
                    .and_then(|()| modeling::validate(&self.mesh))
                    .and_then(|()| {
                        let strict = matches!(command, "load" | "selection_define");
                        invalidated = selections::reconcile(&mut self.mesh, strict)?;
                        Ok(())
                    })
                    .and_then(|()| landmarks::validate(&self.mesh))
                    .and_then(|()| form_guides::validate(&self.mesh))
                    .and_then(|()| panel_cut::validate_normals(&self.mesh))
                    .and_then(|()| self.mesh.surfaces.validate())
                    .and_then(|()| structure::validate(&self.mesh))
                    .and_then(|()| validate_edit(&self.mesh, &previous));
                if let Err(error) = validation {
                    self.mesh = previous;
                    return Err(error);
                }
                self.undo.push(previous);
                if self.undo.len() > 100 {
                    self.undo.remove(0);
                }
                self.redo.clear();
                self.transaction_preview = None;
                self.revision += 1;
                // A transaction reports its final inspection and only consumes each step's operation.
                let mut result = if !inspect || self.mesh.defer_validation {
                    json!({})
                } else if request["suggestions"] != false && matches!(command, "surface_add" | "object_create_box" | "object_add_box" | "quad_strip") {
                    let object = operation.as_ref().and_then(|op| op["object"].as_u64());
                    self.inspect_with_joint(object)
                } else {
                    self.inspect()
                };
                if command == "form_guide_set" && request["suggestions"] != false
                    && !self.mesh.defer_validation && let Some(hint) = suggestions::guides(&self.mesh)
                {
                    result["suggestion"] = hint;
                }
                if let Some(operation) = operation {
                    result["operation"] = operation;
                }
                if !invalidated.is_empty() {
                    result["operation"]["invalidated_selections"] = json!(invalidated);
                }
                Ok(result)
            }
        }
    }

    fn collection_request(&self, mut request: Value) -> Result<Value, String> {
        let Some(collection) = request.get("collection") else {
            return Ok(request);
        };
        let command = request["command"].as_str().unwrap_or("");
        if command.starts_with("collection_")
            || command == "select_collection"
            || command == "query_mesh"
            || matches!(command, "object_move" | "object_rotate" | "object_scale" | "shade_smooth")
        {
            return Ok(request);
        }
        let members = collections::members(&self.mesh, collection)?;
        if !matches!(command, "inspect_region" | "select" | "move_in_view") {
            return Err("collection targeting is supported by query_mesh, inspect_region, select, move_in_view; use select_collection before selection-based edits".into());
        }
        if request.get("object").is_some()
            || request.get("vertices").is_some()
            || request.get("faces").is_some()
        {
            return Err("collection cannot be combined with object, vertices or faces".into());
        }
        let vertices: BTreeSet<u64> = members
            .iter()
            .flat_map(|id| self.mesh.objects[id].vertices.iter().copied())
            .collect();
        request["vertices"] = json!(vertices);
        Ok(request)
    }

    fn edit(&mut self, command: &str, request: &Value) -> Result<Option<Value>, String> {
        if matches!(command, "rig_set" | "rig_clear" | "rig_display_tails_set" | "rig_rotation_limits_set" | "skin_weights_set" | "animation_set" | "animation_update" | "animation_remove" | "animation_track_set" | "animation_track_remove" | "animation_keys_edit" | "animation_ik_bake") {
            return rig::edit(&mut self.mesh, command, request).map(Some);
        }
        if command != "load" && command != "cube" {
            self.mesh.vertex_id_high_watermark = self
                .mesh
                .vertex_id_high_watermark
                .max(*self.mesh.vertices.keys().next_back().unwrap_or(&0));
            self.mesh.face_id_high_watermark = self
                .mesh
                .face_id_high_watermark
                .max(*self.mesh.faces.keys().next_back().unwrap_or(&0));
            self.mesh.object_id_high_watermark = self
                .mesh
                .object_id_high_watermark
                .max(*self.mesh.objects.keys().next_back().unwrap_or(&0));
        }
        if matches!(
            command,
            "region_define"
                | "region_remove"
                | "select_region"
                | "select_related"
                | "construction_define"
                | "construction_apply"
                | "regenerate_component"
        ) {
            return modeling::edit(&mut self.mesh, command, request).map(Some);
        }
        if matches!(command, "selection_define" | "selection_remove") {
            return selections::edit(&mut self.mesh, command, request).map(Some);
        }
        if command == "assembly" {
            return assembly::edit(&mut self.mesh, request).map(Some);
        }
        if command == "surface_control" {
            return surface_controls::edit(&mut self.mesh, request).map(Some);
        }
        if matches!(command, "form_guide_set" | "form_guide_remove") {
            return surface_controls::guide_edit(&mut self.mesh, command, request).map(Some);
        }
        if matches!(command, "landmark_set" | "landmark_remove") {
            return landmarks::edit(&mut self.mesh, command, request).map(Some);
        }
        if construction::generator(command) {
            return construction::generate(&mut self.mesh, command, request).map(Some);
        }
        if command == "texture_bake_normals" {
            return texture_channels::bake_normals(&mut self.mesh,request).map(Some);
        }
        if matches!(
            command,
            "uv_project" | "vertex_color_gradient" | "vertex_color_shade"
        ) {
            return appearance_tools::edit(&mut self.mesh, command, request).map(Some);
        }
        if command == "vertex_color_space" {
            return vertex_colors::set_space(&mut self.mesh, request).map(Some);
        }
        if matches!(command, "vertex_color_set" | "vertex_color_clear") {
            return vertex_colors::edit(&mut self.mesh, command, request).map(Some);
        }
        if matches!(
            command,
            "uv_set"
                | "uv_clear"
                | "uv_transform"
                | "texture_define"
                | "texture_settings"
                | "texture_assign"
                | "texture_assign_many"
                | "texture_remove"
        ) {
            return uv::edit(&mut self.mesh, command, request).map(Some);
        }
        if command.starts_with("collection_") || command == "select_collection" {
            return collections::edit(&mut self.mesh, command, request).map(Some);
        }
        if let Some(collection) = request.get("collection")
            && matches!(command, "object_move" | "object_rotate" | "object_scale" | "shade_smooth")
        {
            if command == "object_move" && request.get("align").is_some() {
                return Err("bounds alignment requires a single object".into());
            }
            if request.get("object").is_some() {
                return Err("use collection or object, not both".into());
            }
            let members = collections::members(&self.mesh, collection)?;
            if members.is_empty() {
                return Err("collection is empty".into());
            }
            for id in &members {
                let mut scoped = request.clone();
                scoped.as_object_mut().unwrap().remove("collection");
                scoped["object"] = json!(id);
                if command == "shade_smooth" {
                    shaping::edit(&mut self.mesh, command, &scoped)?;
                } else {
                    objects::edit(&mut self.mesh, command, &scoped)?;
                }
            }
            return Ok(Some(
                json!({"collection":collection,"object_count":members.len()}),
            ));
        }
        match command {
            "intersection_allow" => {
                if request.get("faces").is_some() == request.get("regions").is_some() {
                    return Err("provide exactly one of faces or regions".into());
                }
                let mut faces = None;
                let mut regions = None;
                if let Some(value) = request.get("faces") {
                    let mut pair: [u64; 2] = serde_json::from_value(value.clone())
                        .map_err(|_| "faces must contain two face IDs")?;
                    pair.sort();
                    if pair[0] == pair[1] || pair.iter().any(|id| !self.mesh.faces.contains_key(id))
                    {
                        return Err("provide two distinct existing faces".into());
                    }
                    faces = Some(pair);
                }
                if let Some(value) = request.get("regions") {
                    let names: [String; 2] = serde_json::from_value(value.clone())
                        .map_err(|_| "regions must contain two region names")?;
                    let mut pair = [
                        construction::named(&self.mesh, &names[0])?,
                        construction::named(&self.mesh, &names[1])?,
                    ];
                    pair.sort();
                    if pair[0] == pair[1] {
                        return Err("provide two distinct regions".into());
                    }
                    regions = Some(pair);
                }
                let reason = request["reason"]
                    .as_str()
                    .filter(|v| !v.trim().is_empty())
                    .ok_or("specific reason is required")?
                    .to_string();
                self.mesh
                    .intersection_allowances
                    .retain(|allowance| allowance.faces != faces || allowance.regions != regions);
                self.mesh
                    .intersection_allowances
                    .push(diagnostics::Allowance {
                        faces,
                        regions,
                        reason,
                    });
                return Ok(Some(
                    json!({"faces":faces,"regions":regions,"intentional":true}),
                ));
            }
            "bridge_loops" | "create_face" | "dissolve_edges" | "dissolve_region" => {
                return surface_ops::edit(&mut self.mesh, command, request).map(Some);
            }
            "bevel_edges" => return connected::bevel(&mut self.mesh, request).map(Some),
            "mold_panel" => return shaping::molded::create(&mut self.mesh, request).map(Some),
            "material_bind" => return material_bind::bind(&mut self.mesh, request).map(Some),
            "remesh_surface" => return remesh::remesh(&mut self.mesh, request).map(Some),
            "fit_surface" => return fitting::fit(&mut self.mesh, request).map(Some),
            "define_structure" | "build_structure" | "regenerate_structure" | "forget_structure" => return structure::edit(&mut self.mesh, command, request).map(Some),
            "freeze_surface" | "conform_surface" | "optimize_surface" | "regenerate_feature" | "forget_surface" => return surface_intent::edit(&mut self.mesh,command,request).map(Some),
            "fit_form_guides" => return guide_fit::fit(&mut self.mesh, request).map(Some),
            "align_to_guide" => return edge_flow::align(&mut self.mesh, request).map(Some),
            "reroute_edge_flow" => return edge_flow::route(&mut self.mesh, request).map(Some),
            "sculpt_profile" => return edge_flow::profile::apply(&mut self.mesh, request).map(Some),
            "sculpt_grab" => return grab::apply(&mut self.mesh, request).map(Some),
            "fair_surface" => return subdivision::continuity::fair(&mut self.mesh, request).map(Some),
            "move_vertices" => return surface::move_vertices(&mut self.mesh, request).map(Some),
            "rake_opening" => return opening_feature::rake(&mut self.mesh, request).map(Some),
            "shape_region" => return surface::shape_region(&mut self.mesh, request).map(Some),
            "shape_section" => return sections::shape(&mut self.mesh, request).map(Some),
            "sculpt_stroke" => return surface::sculpt_stroke(&mut self.mesh, request).map(Some),
            "relax_surface" => return surface::relax(&mut self.mesh, request).map(Some),
            "improve_triangulation" => return surface::improve(&mut self.mesh, request).map(Some),
            "weld_coincident" => {
                return cleanup::weld_coincident(&mut self.mesh, request).map(Some);
            }
            "object_separate_faces" if request.get("panel").is_some() => return panel_cut::cut(&mut self.mesh, request).map(Some),
            "object_separate_faces" => return cleanup::separate(&mut self.mesh, request).map(Some),
            "production_edit" => return production::edit(&mut self.mesh, request["op"].as_str().ok_or("missing operation")?, &request["options"]).map(Some),
            "object_join" => return cleanup::join(&mut self.mesh, request).map(Some),
            "delete_faces" => return cleanup::delete_faces(&mut self.mesh, request).map(Some),
            "uv_unwrap" | "uv_pack" => return atlas::edit(&mut self.mesh, request, command == "uv_pack").map(Some),
            "import_mesh" => return native_import::import(&mut self.mesh, request).map(Some),
            "import_glb" => return glb::import(&mut self.mesh, request).map(Some),
            "stretch_band" => return stretch::edit(&mut self.mesh, request).map(Some),
            "import_fbx" | "import_obj" => return fbx_import::import(&mut self.mesh, request).map(Some),
            "move_in_view" => {
                let camera = if let Some(id) = request.get("view_id") {
                    let view = self
                        .views
                        .get(&id.as_u64().ok_or("view_id must be an ID")?)
                        .ok_or("unknown or expired view")?;
                    if view.revision != self.revision {
                        return Err("stale view: capture again".into());
                    }
                    view.camera.clone()
                } else {
                    projection::Camera::parse(
                        request
                            .get("camera")
                            .ok_or("camera or view_id is required")?,
                    )?
                };
                let delta = projection::pair(&request["delta_pixels"])?;
                let vertices: BTreeSet<u64> = request
                    .get("vertices")
                    .map(|value| serde_json::from_value(value.clone()).map_err(|e| e.to_string()))
                    .transpose()?
                    .unwrap_or_else(|| self.mesh.selection.clone());
                if vertices.is_empty() {
                    return Err("selection is empty".into());
                }
                if vertices
                    .iter()
                    .any(|id| !self.mesh.vertices.contains_key(id))
                {
                    return Err("unknown vertex".into());
                }
                let anchor = request
                    .get("anchor")
                    .map(vector)
                    .transpose()?
                    .unwrap_or_else(|| {
                        std::array::from_fn(|axis| {
                            vertices
                                .iter()
                                .map(|id| self.mesh.vertices[id][axis] / vertices.len() as f64)
                                .sum()
                        })
                    });
                let displacement = camera.displacement(delta, anchor)?;
                for id in &vertices {
                    let point = self.mesh.vertices.get_mut(id).unwrap();
                    for axis in 0..3 {
                        point[axis] += displacement[axis];
                    }
                }
                return Ok(Some(
                    json!({"vertices":vertices,"delta_pixels":delta,"displacement":displacement,"depth_preserved":true,"anchor":anchor}),
                ));
            }
            "cube" => {
                let shader = self.mesh.default_shader;
                let defaults = self.mesh.modern_material_defaults;
                self.mesh = cube();
                self.mesh.default_shader = shader;
                self.mesh.modern_material_defaults = defaults;
            }
            "load" => {
                if request["project"]["version"] != 1
                    && request["project"]["version"] != 2
                    && request["project"]["version"] != 3
                    && request["project"]["version"] != 4
                    && request["project"]["version"] != 5
                    && request["project"]["version"] != 6
                    && request["project"]["version"] != 7
                    && request["project"]["version"] != 8
                    && request["project"]["version"] != 9
                {
                    return Err("unsupported project version".into());
                }
                self.mesh = serde_json::from_value(request["project"]["mesh"].clone())
                    .map_err(|e| e.to_string())?;
                self.mesh.modern_material_defaults = request["project"]["version"] == 9;
                if self.mesh.modern_material_defaults {
                    for texture in self.mesh.textures.values_mut() {
                        let texture = std::sync::Arc::make_mut(texture);
                        texture.filter.get_or_insert(uv::Filter::Linear);
                    }
                }
                if request["project"]["version"] == 1 {
                    objects::initialize(&mut self.mesh);
                }
                uv::validate(&self.mesh, None)?;
                vertex_colors::validate(&self.mesh)?;
            }
            "select" => {
                let ids: BTreeSet<u64> = serde_json::from_value(request["vertices"].clone())
                    .map_err(|e| e.to_string())?;
                if ids.iter().any(|id| !self.mesh.vertices.contains_key(id)) {
                    return Err("unknown vertex".into());
                }
                self.mesh.selection = ids;
            }
            "select_box" => {
                let matches = if request.get("footprint").is_some() {
                    surface::select_footprint(&self.mesh, request)?
                } else {
                    let min = vector(&request["min"])?;
                    let max = vector(&request["max"])?;
                    self.mesh.vertices.iter()
                        .filter(|(_, p)| (0..3).all(|i| p[i] >= min[i] && p[i] <= max[i]))
                        .map(|(id, _)| *id)
                        .collect::<BTreeSet<u64>>()
                };
                let mode = request.get("mode").map_or(Some("replace"), Value::as_str);
                self.mesh.selection = match mode {
                    Some("replace") => matches,
                    Some("add") => self.mesh.selection.union(&matches).copied().collect(),
                    Some("subtract") => self.mesh.selection.difference(&matches).copied().collect(),
                    Some("intersect") => self.mesh.selection.intersection(&matches).copied().collect(),
                    _ => return Err("selection mode must be replace, add, subtract or intersect".into()),
                };
            }
            "select_image" => {
                let id = request["view_id"].as_u64().ok_or("view_id is required")?;
                let view = self.views.get(&id).ok_or("unknown or expired view")?;
                if view.revision != self.revision {
                    return Err("stale view: capture again".into());
                }
                self.mesh.selection = picking::rectangle_vertices(&self.mesh, view, request, None)?;
            }
            "move" | "scale" | "rotate" => {
                let explicit: Option<BTreeSet<u64>> = request.get("vertices").cloned().map(serde_json::from_value).transpose().map_err(|_| "vertices must be vertex IDs")?;
                let selection = explicit.as_ref().unwrap_or(&self.mesh.selection);
                if selection.is_empty() {
                    return Err("selection is empty".into());
                }
                if selection.iter().any(|id| !self.mesh.vertices.contains_key(id)) {
                    return Err("unknown vertex".into());
                }
                let amount = vector(&request["value"])?;
                let mut center = [0.0; 3];
                if command == "scale" && request.get("pivot").is_some() {
                    center = vector(&request["pivot"])?;
                } else {
                    for id in selection {
                        for (i, value) in center.iter_mut().enumerate() {
                            *value += self.mesh.vertices[id][i] / selection.len() as f64;
                        }
                    }
                }
                for id in selection {
                    let point = self.mesh.vertices.get_mut(id).unwrap();
                    if command == "move" {
                        for i in 0..3 {
                            point[i] += amount[i];
                        }
                    }
                    if command == "scale" {
                        for i in 0..3 {
                            point[i] = center[i] + (point[i] - center[i]) * amount[i];
                        }
                    }
                    if command == "rotate" {
                        let mut local = [
                            point[0] - center[0],
                            point[1] - center[1],
                            point[2] - center[2],
                        ];
                        for (axis, angle) in amount.iter().enumerate() {
                            let a = (axis + 1) % 3;
                            let b = (axis + 2) % 3;
                            let (sin, cos) = angle.to_radians().sin_cos();
                            let first = local[a] * cos - local[b] * sin;
                            local[b] = local[a] * sin + local[b] * cos;
                            local[a] = first;
                        }
                        for i in 0..3 {
                            point[i] = center[i] + local[i];
                        }
                    }
                }
            }
            "insert_edge_loop" | "extrude_cage" | "mirror_weld" => {
                return cage::edit(&mut self.mesh, request, command).map(Some);
            }
            "extrude" => {
                if request.get("faces").is_some() {
                    return topology::edit(&mut self.mesh, command, request).map(Some);
                }
                let face_id = request["face"].as_u64().ok_or("face is required")?;
                let face = self.mesh.faces.get(&face_id).ok_or("unknown face")?.clone();
                let offset = match (request.get("value"), request.get("distance")) {
                    (Some(value), None) => vector(value)?,
                    (None, Some(distance)) => {
                        let distance = distance.as_f64()
                            .filter(|value| value.is_finite() && *value != 0.0)
                            .ok_or("extrude distance must be finite and nonzero")?;
                        let normal = normals::face(&self.mesh, &face);
                        if normal == [0.0; 3] {
                            return Err("cannot extrude by distance without a face normal".into());
                        }
                        normal.map(|component| component * distance)
                    }
                    _ => return Err("extrude requires either value or distance".into()),
                };
                let mut cap = vec![];
                for id in &face {
                    let p = self.mesh.vertices[id];
                    let next_vertex = self.mesh.add_vertex([
                        p[0] + offset[0],
                        p[1] + offset[1],
                        p[2] + offset[2],
                    ])?;
                    cap.push(next_vertex);
                }
                self.mesh.faces.insert(face_id, cap.clone());
                for i in 0..face.len() {
                    let j = (i + 1) % face.len();
                    self.mesh.add_face(vec![face[i], face[j], cap[j], cap[i]])?;
                }
                self.mesh.selection = cap.into_iter().collect();
            }
            "weld" | "split_edge" | "split_vertices" | "split_face" | "inset" | "bevel_vertex"
            | "bridge_faces" | "thicken" => {
                let operation = topology::edit(&mut self.mesh, command, request)?;
                return Ok(Some(operation));
            }
            "object_create_box"
            | "object_add_box"
            | "object_delete"
            | "object_delete_components"
            | "object_set_origin"
            | "object_move"
            | "object_scale"
            | "object_rotate"
            | "object_rename"
            | "object_instance"
            | "object_link_instance"
            | "object_make_unique"
            | "object_duplicate"
            | "select_object" => {
                return objects::edit(&mut self.mesh, command, request).map(Some);
            }
            "object_profile" => return profiles::create(&mut self.mesh, request).map(Some),
            "extend_boundary" => return surface_build::extend(&mut self.mesh, request).map(Some),
            "profile_perimeter" => return surface_region::build(&mut self.mesh, request).map(Some),
            "extract_surface" if request["region"].is_object() || request.get("outline").is_some() => return surface_region::build(&mut self.mesh, request).map(Some),
            "extract_surface" => return surface_build::extract(&mut self.mesh, request).map(Some),
            "surface_add" => return patches::add_surface(&mut self.mesh, request).map(Some),
            "replace_patch" => return patches::replace(&mut self.mesh, request).map(Some),
            "shade_region" | "retriangulate_region" | "inset_region" => {
                return regions::edit(&mut self.mesh, command, request).map(Some);
            }
            "taper" | "sweep" | "revolve" | "extrude_polygon" | "bisect_plane" | "triangulate"
            | "select_loop" | "radial_offset" | "radial_profile" | "shade_smooth" => {
                return shaping::edit(&mut self.mesh, command, request).map(Some);
            }
            _ => return Err(format!("unknown command: {command}")),
        }
        Ok(None)
    }

    fn inspect(&self) -> Value {
        self.inspect_with_joint(None)
    }

    fn inspect_with_joint(&self, object: Option<u64>) -> Value {
        let mut adjacency: BTreeMap<u64, BTreeSet<u64>> = self
            .mesh
            .vertices
            .keys()
            .map(|id| (*id, BTreeSet::new()))
            .collect();
        let mut edges = BTreeMap::<(u64, u64), usize>::new();
        for face in self.mesh.faces.values() {
            for i in 0..face.len() {
                let a = face[i];
                let b = face[(i + 1) % face.len()];
                adjacency.get_mut(&a).unwrap().insert(b);
                adjacency.get_mut(&b).unwrap().insert(a);
                *edges.entry((a.min(b), a.max(b))).or_default() += 1;
            }
        }
        let mut topology = if object.is_some() {
            diagnostics::topology(&self.mesh)
        } else {
            diagnostics::topology_summary(&self.mesh)
        };
        let suggestion = object.and_then(|id| suggestions::joint(&topology, id));
        topology.as_object_mut().unwrap().remove("components");
        topology.as_object_mut().unwrap().remove("edge_findings");
        let branching_count = topology["branching_boundary_vertices"]
            .as_array()
            .unwrap()
            .len();
        topology["branching_boundary_vertex_count"] = json!(branching_count);
        topology
            .as_object_mut()
            .unwrap()
            .remove("branching_boundary_vertices");
        let mut result = json!({"topology":topology,"geometry":{"self_intersections":"not_checked","inter_object_intersections":"not_checked","duplicate_surfaces":"not_checked","coplanar_overlaps":"not_checked"},"revision": self.revision, "mesh": self.mesh, "adjacency": adjacency, "edges": edges.keys().collect::<Vec<_>>(), "validation": {"boundary_edges": edges.values().filter(|n| **n == 1).count(), "non_manifold_edges": edges.values().filter(|n| **n > 2).count(), "self_intersections_checked": false}, "history": {"undo": self.undo.len(), "redo": self.redo.len()}});
        if let Some(value) = suggestion {
            result["suggestion"] = value;
        }
        result
    }

    fn render_view(&self, request: &Value) -> Result<(Value, View), String> {
        self.render_mesh_view(&self.mesh, request)
    }

    fn render_mesh_view(&self, mesh: &Mesh, request: &Value) -> Result<(Value, View), String> {
        let options = render::Options::parse(request)?;
        let view = View::project(mesh, request, self.revision)?;
        let mut result = render::capture(mesh, &view, &options)?;
        result["visibility"] = view.visibility.metadata();
        result["revision"] = json!(self.revision);
        result["width"] = json!(options.width);
        result["height"] = json!(options.height);
        result["camera"] = view.camera.metadata();
        result["objects"] = json!(mesh.objects);
        Ok((result, view))
    }

    fn capture(&mut self, request: &Value) -> Result<Value, String> {
        if request.get("sheet").is_some() {
            return rig::review::sheet(self, request);
        }
        let mut preview = None;
        let mut render_request = request.clone();
        if let Some(subdivision) = request.get("subdivision") {
            let mut settings = subdivision.as_object().cloned().ok_or("subdivision must be an object")?;
            if settings.contains_key("object") || request.get("solo_objects").is_some() || request.get("hide_objects").is_some()
                || request.get("solo_collections").is_some() || request.get("hide_collections").is_some()
            {
                return Err("subdivision previews render only the generated surface".into());
            }
            settings.entry("name").or_insert(json!("Subdivision preview"));
            let mut mesh = self.mesh.clone();
            let result = subdivision::generate(&mut mesh, &Value::Object(settings))?;
            render_request["solo_objects"] = json!([result["object"]]);
            preview = Some((mesh, result));
        }

        if request.get("clip").is_some() || request.get("time").is_some() {
            let name = request["clip"].as_str().ok_or("pose capture requires a clip name")?;
            let time = request["time"].as_f64().filter(|time| time.is_finite())
                .ok_or("pose capture requires a finite time in seconds")?;
            let mesh = preview.as_ref().map_or(&self.mesh, |(mesh, _)| mesh);
            let (posed, sampled_time) = if mesh.motion.clips.contains_key(name) { production::pose(mesh,name,time)? } else { rig::sample_pose(mesh, name, time)? };
            if let Some(mut bounds) = render::FrameBounds::animation(&render_request)? {
                bounds.include_pose(&posed, &posed.vertices, &render_request)?;
                bounds.fit(&mut render_request)?;
            }
            let (mut result, view) = self.render_mesh_view(&posed, &render_request)?;
            if let Some((_, subdivision)) = &preview {
                self.overlay_preview_cage(&posed, &view, request, subdivision, &mut result)?;
            }
            form_guides::overlay(&self.mesh, request, &view.camera, &mut result)?;
            landmarks::overlay(&posed, request, &view.camera, &mut result)?;
            result["animation"] = json!({"clip": name,"time": time,"sampled_time": sampled_time});
            if let Some((_, subdivision)) = preview {
                result["subdivision"] = subdivision;
            }
            return Ok(result);
        }

        if request.get("fit").is_some() {
            let mesh = preview.as_ref().map_or(&self.mesh, |(mesh, _)| mesh);
            if let Some(mut bounds) = render::FrameBounds::animation(&render_request)? {
                bounds.include_pose(mesh, &mesh.vertices, &render_request)?;
                if bounds.has_extent() {
                    bounds.fit(&mut render_request)?;
                }
            }
        }
        if let Some((mesh, subdivision)) = preview {
            let (mut result, view) = self.render_mesh_view(&mesh, &render_request)?;
            self.overlay_preview_cage(&mesh, &view, request, &subdivision, &mut result)?;
            form_guides::overlay(&self.mesh, request, &view.camera, &mut result)?;
            landmarks::overlay(&mesh, request, &view.camera, &mut result)?;
            result["subdivision"] = subdivision;
            return Ok(result);
        }

        let (result, view) = self.render_static(&render_request)?;
        Ok(self.remember_view(result, view))
    }

    fn render_static(&self, request: &Value) -> Result<(Value, View), String> {
        let (mut result, view) = self.render_view(request)?;
        form_guides::overlay(&self.mesh, request, &view.camera, &mut result)?;
        landmarks::overlay(&self.mesh, request, &view.camera, &mut result)?;
        Ok((result, view))
    }

    fn remember_view(&mut self, mut result: Value, view: View) -> Value {
        let id = self.next_view;
        self.next_view += 1;
        self.views.insert(id, view);
        if self.views.len() > 32 {
            let oldest = *self.views.keys().next().unwrap();
            self.views.remove(&oldest);
        }
        result["view_id"] = json!(id);
        result
    }

    fn overlay_preview_cage(&self, mesh: &Mesh, view: &View, request: &Value, subdivision: &Value, result: &mut Value) -> Result<(), String> {
        let show = request["subdivision"].get("show_cage").map_or(Some(false), Value::as_bool)
            .ok_or("show_cage must be a boolean")?;
        if !show {
            return Ok(());
        }

        let source = subdivision["source"].as_u64().ok_or("missing cage source")?;
        comparison::overlay_cage(mesh, source, &view.camera, result)?;
        // The SVG still describes the underlying render only.
        result.as_object_mut().unwrap().remove("svg");
        Ok(())
    }

    fn export_obj(
        &self,
        visibility: &render::CaptureVisibility,
        merge: Option<&str>,
    ) -> Result<String, String> {
        let groups = export_groups::groups(&self.mesh, visibility, merge)?;
        let mut output = String::new();
        let mut indices = BTreeMap::new();
        for (index, (id, p)) in self.mesh.vertices.iter().enumerate() {
            indices.insert(id, index + 1);
            output.push_str(&format!("v {} {} {}\n", p[0], p[1], p[2]));
            if let Some(color) = self.mesh.vertex_colors.get(id) {
                output.pop();
                output.push_str(&format!(" {} {} {}\n", color[0], color[1], color[2]));
            }
        }
        let mut uv_indices = BTreeMap::new();
        for (face, values) in &self.mesh.uvs {
            for (vertex, uv) in values {
                uv_indices.insert((*face, *vertex), uv_indices.len() + 1);
                output.push_str(&format!("vt {} {}\n", uv[0], uv[1]));
            }
        }
        let mut normal_indices = BTreeMap::new();
        if merge.is_some() {
            for (face, values) in normals::corners(&self.mesh) {
                for (corner, normal) in values.iter().enumerate() {
                    normal_indices.insert((face, corner), normal_indices.len() + 1);
                    output.push_str(&format!("vn {} {} {}\n", normal[0], normal[1], normal[2]));
                }
            }
        }
        let mut previous_material = None;
        for group in groups {
            let vertices = group.vertices();
            output.push_str(&format!(
                "o {}\n",
                group.name.replace(char::is_whitespace, "_")
            ));
            if group.grouped {
                output.push_str(&format!("# sourcePivots {}\n", group.pivots()));
            }
            for face in self
                .mesh
                .faces
                .iter()
                .filter(|(_, face)| vertices.contains(&face[0]))
            {
                let (face_id, face) = face;
                let material = self.mesh.face_textures.get(face_id);
                if merge.is_some() && material != previous_material {
                    let name = export_groups::obj_material_name(material.map(String::as_str));
                    output.push_str(&format!("usemtl {name}\n"));
                    previous_material = material;
                }
                output.push('f');
                for (corner, id) in face.iter().enumerate() {
                    output.push_str(&format!(" {}", indices[id]));
                    if let Some(uv) = uv_indices.get(&(*face_id, *id)) {
                        output.push_str(&format!("/{uv}"));
                    } else if merge.is_some() {
                        output.push('/');
                    }
                    if let Some(normal) = normal_indices.get(&(*face_id, corner)) {
                        output.push_str(&format!("/{normal}"));
                    }
                }
                output.push('\n');
            }
        }
        Ok(output)
    }

}

fn vector(value: &Value) -> Result<[f64; 3], String> {
    let result: [f64; 3] =
        serde_json::from_value(value.clone()).map_err(|_| "value must contain three numbers")?;
    if result.iter().any(|v| !v.is_finite()) {
        return Err("numbers must be finite".into());
    }
    Ok(result)
}

fn cube() -> Mesh {
    let points = [
        [-1., -1., -1.],
        [1., -1., -1.],
        [1., 1., -1.],
        [-1., 1., -1.],
        [-1., -1., 1.],
        [1., -1., 1.],
        [1., 1., 1.],
        [-1., 1., 1.],
    ];
    let faces = [
        vec![1, 4, 3, 2],
        vec![5, 6, 7, 8],
        vec![1, 2, 6, 5],
        vec![4, 8, 7, 3],
        vec![1, 5, 8, 4],
        vec![2, 3, 7, 6],
    ];
    let mut mesh = Mesh {
        default_shader: Some(ModelShader::SimpleLit),
        modern_material_defaults: true,
        motion: Default::default(),
        rig: None,
        constructions: BTreeMap::new(),
        named_selections: BTreeMap::new(),
        landmarks: BTreeMap::new(),
        form_guides: BTreeMap::new(),
        surface_controls: BTreeMap::new(),
        surfaces: Default::default(),
        structures: Default::default(),
        intersection_allowances: vec![],
        defer_validation: false,
        components: BTreeMap::new(),
        component_id_high_watermark: 0,
        vertex_colors: BTreeMap::new(),
        uvs: BTreeMap::new(),
        projection_regions: BTreeMap::new(),
        textures: BTreeMap::new(),
        face_textures: BTreeMap::new(),
        vertices: points
            .into_iter()
            .enumerate()
            .map(|(i, p)| (i as u64 + 1, p))
            .collect(),
        faces: faces
            .into_iter()
            .enumerate()
            .map(|(i, f)| (i as u64 + 1, f))
            .collect(),
        selection: BTreeSet::new(),
        flat_faces: BTreeSet::new(),
        panel_normals: BTreeMap::new(),
        objects: BTreeMap::new(),
        object_id_high_watermark: 0,
        collections: BTreeMap::new(),
        primary_collections: BTreeMap::new(),
        collection_id_high_watermark: 0,
        vertex_id_high_watermark: 8,
        face_id_high_watermark: 6,
    };
    objects::initialize(&mut mesh);
    mesh
}

fn face_is_degenerate(mesh: &Mesh, face: &[u64]) -> bool {
    let origin = mesh.vertices[&face[0]];
    let mut area = [0.0; 3];
    let mut scale_squared = 0.0_f64;
    for vertex in face {
        let point = mesh.vertices[vertex];
        let distance_squared: f64 = (0..3)
            .map(|axis| (point[axis] - origin[axis]).powi(2))
            .sum();
        scale_squared = scale_squared.max(distance_squared);
    }
    for i in 1..face.len() - 1 {
        let a = mesh.vertices[&face[i]];
        let b = mesh.vertices[&face[i + 1]];
        for (axis, component) in area.iter_mut().enumerate() {
            let j = (axis + 1) % 3;
            let k = (axis + 2) % 3;
            *component += (a[j] - origin[j]) * (b[k] - origin[k])
                - (a[k] - origin[k]) * (b[j] - origin[j]);
        }
    }
    let area_squared = area.iter().map(|v| v * v).sum::<f64>();
    !area_squared.is_finite()
        || scale_squared == 0.0
        || area_squared <= scale_squared.powi(2) * 1e-24
}

fn validate(mesh: &Mesh) -> Result<(), String> {
    validate_changes(mesh, None)
}

fn validate_edit(mesh: &Mesh, previous: &Mesh) -> Result<(), String> {
    // Steps inside a transaction can start from textures that were never validated.
    if mesh.defer_validation {
        return validate(mesh);
    }

    validate_changes(mesh, Some(previous))
}

fn validate_changes(mesh: &Mesh, previous: Option<&Mesh>) -> Result<(), String> {
    production::validate(mesh)?;
    rig::validate(mesh)?;
    vertex_colors::validate(mesh)?;
    uv::validate(mesh, previous)?;
    if mesh
        .flat_faces
        .iter()
        .any(|id| !mesh.faces.contains_key(id))
    {
        return Err("flat shading references an unknown face".into());
    }
    if !mesh.defer_validation && mesh.vertices.is_empty() != mesh.faces.is_empty() {
        return Err("a nonempty scene must contain vertices and faces".into());
    }
    if mesh.vertices.values().flatten().any(|v| !v.is_finite()) {
        return Err("non-finite vertex".into());
    }
    if mesh
        .selection
        .iter()
        .any(|id| !mesh.vertices.contains_key(id))
    {
        return Err("invalid selection".into());
    }
    for face in mesh.faces.values() {
        let unique: BTreeSet<_> = face.iter().collect();
        if face.len() < 3
            || unique.len() != face.len()
            || face.iter().any(|id| !mesh.vertices.contains_key(id))
        {
            return Err("invalid face references".into());
        }
        if face_is_degenerate(mesh, face) {
            return Err("edit would create a degenerate face".into());
        }
    }
    Ok(())
}

fn visible(id: u64, view: &View, mesh: &Mesh) -> bool {
    point_visible(view.points[&id], view, mesh)
}

fn point_visible(p: [f64; 3], view: &View, mesh: &Mesh) -> bool {
    front_hit(p, view, mesh).is_none_or(|(_, depth)| depth <= p[2] + 1e-7)
}

fn projected_depth(p: [f64; 3], [a, b, c]: [[f64; 3]; 3]) -> Option<f64> {
    let denominator = (b[1] - c[1]) * (a[0] - c[0]) + (c[0] - b[0]) * (a[1] - c[1]);
    if denominator.abs() < 1e-10 {
        return None;
    }
    let u =
        ((b[1] - c[1]) * (p[0] - c[0]) + (c[0] - b[0]) * (p[1] - c[1])) / denominator;
    let v =
        ((c[1] - a[1]) * (p[0] - c[0]) + (a[0] - c[0]) * (p[1] - c[1])) / denominator;
    let w = 1.0 - u - v;
    if u >= -1e-8 && v >= -1e-8 && w >= -1e-8 {
        let depth = u * a[2] + v * b[2] + w * c[2];
        return Some(depth);
    }
    None
}

fn front_hit(p: [f64; 3], view: &View, mesh: &Mesh) -> Option<(u64, f64)> {
    let mut hit = None;
    for (&id, face) in &mesh.faces {
        if !view.visibility.includes_vertex(&face[0]) {
            continue;
        }
        for [i0, i1, i2] in normals::triangles(mesh, face) {
            let triangles = view.camera.clip_triangle([
                mesh.vertices[&face[i0]],
                mesh.vertices[&face[i1]],
                mesh.vertices[&face[i2]],
            ]);
            for triangle in triangles {
                let Ok(a) = view.camera.raster_point(triangle[0].position) else {
                    continue;
                };
                let Ok(b) = view.camera.raster_point(triangle[1].position) else {
                    continue;
                };
                let Ok(c) = view.camera.raster_point(triangle[2].position) else {
                    continue;
                };
                if let Some(depth) = projected_depth(p, [a, b, c]) {
                    if hit.is_none_or(|(_, old)| depth > old) {
                        hit = Some((id, depth));
                    }
                }
            }
        }
    }
    hit
}

pub mod viewer_context;
