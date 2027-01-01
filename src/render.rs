#[path = "patch_context.rs"]
mod patch_context;
#[path = "studio_review.rs"]
mod studio_review;

use crate::{Mesh, View, base64, projected_depth};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Shaded,
    Topology,
    Tessellation,
    Normals,
    ReflectionStripes,
    Depth,
    Silhouette,
    FaceIds,
    ObjectIds,
    CollectionIds,
    Orientation,
    UvChecker,
    Textured,
    Material,
    VertexColors,
    Curvature,
    LitVertexColors,
}

pub(super) struct Options {
    pub width: usize,
    pub height: usize,
    mode: Mode,
    pub clean: bool,
    depth_range: Option<[f64; 2]>,
    review: bool,
    thin_feature_pixels: f64,
    studio: crate::material::Studio,
}

impl Options {
    pub fn parse(request: &Value) -> Result<Self, String> {
        let dimension = |key: &str, default: usize| -> Result<usize, String> {
            match request.get(key) {
                Some(value) => value
                    .as_u64()
                    .filter(|value| (64..=4096).contains(value))
                    .map(|value| value as usize)
                    .ok_or_else(|| format!("{key} must be an integer from 64 to 4096")),
                None => Ok(default),
            }
        };
        let width = dimension("width", 800)?;
        let height = dimension("height", 600)?;
        if width * height > 4_194_304 {
            return Err("capture must not exceed 4194304 pixels".into());
        }
        let mode = match request.get("mode").and_then(Value::as_str).unwrap_or("shaded") {
            "shaded" => Mode::Shaded,
            "topology" => Mode::Topology,
            "tessellation" => Mode::Tessellation,
            "normals" => Mode::Normals,
            "reflection_stripes" => Mode::ReflectionStripes,
            "depth" => Mode::Depth,
            "silhouette" => Mode::Silhouette,
            "face_ids" => Mode::FaceIds,
            "object_ids" => Mode::ObjectIds,
            "collection_ids" => Mode::CollectionIds,
            "orientation" => Mode::Orientation,
            "uv_checker" => Mode::UvChecker,
            "textured" => Mode::Textured,
            "material" => Mode::Material,
            "lit_vertex_colors" => Mode::LitVertexColors,
            "vertex_colors" => Mode::VertexColors,
            "curvature" => Mode::Curvature,
            _ => return Err("unknown render mode: use shaded, topology, tessellation, normals, curvature, reflection_stripes, depth, silhouette, face_ids, object_ids, collection_ids, orientation, uv_checker, textured, material, lit_vertex_colors or vertex_colors".into()),
        };
        if request.get("mode").is_some_and(|value| !value.is_string()) {
            return Err("mode must be a string".into());
        }

        let clean = match request.get("clean") {
            Some(value) => value.as_bool().ok_or("clean must be a boolean")?,
            None => true,
        };
        if !clean && !matches!(mode, Mode::Shaded | Mode::Topology) {
            return Err("annotations are only available in shaded and topology modes".into());
        }

        let depth_range = match request.get("depth_range") {
            Some(value) => {
                let range: [f64; 2] = serde_json::from_value(value.clone())
                    .map_err(|_| "depth_range must be [far_z, near_z]")?;
                if range.iter().any(|v| !v.is_finite()) || range[0] >= range[1] {
                    return Err("depth_range must contain finite increasing values".into());
                }
                Some(range)
            }
            None => None,
        };
        let thin_feature_pixels = request.get("thin_feature_pixels").map(|value| {
            value.as_f64().filter(|v| v.is_finite() && *v > 0.0).ok_or("thin_feature_pixels must be finite and positive")
        }).transpose()?.unwrap_or(2.0);
        Ok(Self {
            review: match request.get("review") {
                None => false,
                Some(value) if value == "studio" && mode == Mode::Material && clean => true,
                _ => return Err("review requires studio with mode material and clean true".into()),
            },
            thin_feature_pixels,
            studio: crate::material::Studio::parse(request)?,
            width,
            height,
            mode,
            clean,
            depth_range,
        })
    }

    pub fn name(&self) -> &'static str {
        match self.mode {
            Mode::Shaded => "shaded",
            Mode::Topology => "topology",
            Mode::Tessellation => "tessellation",
            Mode::Normals => "normals",
            Mode::ReflectionStripes => "reflection_stripes",
            Mode::Depth => "depth",
            Mode::Silhouette => "silhouette",
            Mode::FaceIds => "face_ids",
            Mode::ObjectIds => "object_ids",
            Mode::CollectionIds => "collection_ids",
            Mode::Orientation => "orientation",
            Mode::UvChecker => "uv_checker",
            Mode::Textured => "textured",
            Mode::Material => "material",
            Mode::LitVertexColors => "lit_vertex_colors",
            Mode::VertexColors => "vertex_colors",
            Mode::Curvature => "curvature",
        }
    }
}

#[derive(Clone)]
struct Canvas {
    width: usize,
    height: usize,
    pixels: Vec<u8>,
    depths: Vec<f64>,
    face_ids: Vec<u64>,
    occupied: Vec<bool>,
}

#[derive(Clone)]
pub(crate) struct CaptureVisibility {
    vertices: BTreeSet<u64>,
    solo: Option<BTreeSet<u64>>,
    hidden: BTreeSet<u64>,
    visible_count: usize,
    total_count: usize,
}

impl CaptureVisibility {
    pub(crate) fn object_sets(request: &Value, mesh: &Mesh) -> Result<(Option<BTreeSet<u64>>, BTreeSet<u64>), String> {
        let ids = |key: &str| -> Result<Option<BTreeSet<u64>>, String> {
            let Some(value) = request.get(key) else {
                return Ok(None);
            };
            let values: Vec<u64> = serde_json::from_value(value.clone())
                .map_err(|_| format!("{key} must be an array of object IDs"))?;
            for id in &values {
                if !mesh.objects.contains_key(id) {
                    return Err(format!("unknown capture object {id} in {key}"));
                }
            }
            Ok(Some(values.into_iter().collect()))
        };
        let mut solo = ids("solo_objects")?;
        let mut hidden = ids("hide_objects")?.unwrap_or_default();
        for (key, is_solo) in [("solo_collections", true), ("hide_collections", false)] {
            let Some(value) = request.get(key) else {
                continue;
            };
            let collections: Vec<u64> = serde_json::from_value(value.clone())
                .map_err(|_| format!("{key} must be an array of collection IDs"))?;
            let mut objects = BTreeSet::new();
            for id in collections {
                objects.extend(crate::collections::members(mesh, &json!(id))?);
            }
            if is_solo {
                solo = Some(match solo {
                    Some(existing) => existing.intersection(&objects).copied().collect(),
                    None => objects,
                });
            } else {
                hidden.extend(objects);
            }
        }
        Ok((solo, hidden))
    }

    pub fn parse(request: &Value, mesh: &Mesh) -> Result<Self, String> {
        let (solo, hidden) = Self::object_sets(request, mesh)?;
        let mut vertices = BTreeSet::new();
        let mut visible_count = 0;
        for (id, object) in &mesh.objects {
            let visible =
                !hidden.contains(id) && solo.as_ref().is_none_or(|objects| objects.contains(id));
            if visible {
                visible_count += 1;
            }
            let keep_vertices = if solo.is_some() { visible } else { !visible };
            if keep_vertices {
                vertices.extend(&object.vertices);
            }
        }
        Ok(Self {
            vertices,
            solo,
            hidden,
            visible_count,
            total_count: mesh.objects.len(),
        })
    }

    pub fn includes_vertex(&self, id: &u64) -> bool {
        if self.solo.is_some() {
            self.vertices.contains(id)
        } else {
            !self.vertices.contains(id)
        }
    }

    pub fn metadata(&self) -> Value {
        json!({"solo_objects":self.solo,"hide_objects":self.hidden,"visible_object_count":self.visible_count,"total_object_count":self.total_count})
    }
}

pub(super) fn capture(mesh: &Mesh, view: &View, options: &Options) -> Result<Value, String> {
    capture_image(mesh, view, options, None, None, None, None)
}

pub(crate) fn capture_depths(mesh: &Mesh, view: &View, options: &Options) -> Result<Vec<f64>, String> {
    let mut depths = Vec::new();
    capture_image(mesh, view, options, Some(&mut depths), None, None, None)?;
    Ok(depths)
}

pub(super) fn thumbnail(mesh: &Mesh) -> Result<Vec<u8>, String> {
    if mesh.faces.is_empty() {
        return Err("saved mesh has no faces to preview".into());
    }

    for (yaw, pitch) in [(45.0, 35.264389682754654), (-45.0, 35.264389682754654), (0.0, 0.0)] {
        let mut request = json!({"width":224,"height":168,"yaw":yaw,"pitch":pitch});
        let camera = crate::projection::Camera::parse(&request)?;
        fit_thumbnail_camera(mesh, &camera, &mut request)?;

        let options = Options::parse(&request)?;
        let view = View::project(mesh, &request, 0)?;
        let mut png = Vec::new();
        capture_image(mesh, &view, &options, None, Some(&mut png), None, None)?;
        if !png.is_empty() {
            return Ok(png);
        }
    }

    Err("saved mesh has no visible faces to preview".into())
}

fn fit_thumbnail_camera(mesh: &Mesh, camera: &crate::projection::Camera, request: &mut Value) -> Result<(), String> {
    let mut bounds = FrameBounds::new(camera.clone());
    bounds.include(mesh.faces.values().flatten().map(|id| mesh.vertices[id]));
    bounds.fit(request)
}

pub(crate) struct FrameBounds {
    camera: crate::projection::Camera,
    anchor: Option<[f64; 3]>,
    lower: [f64; 2],
    upper: [f64; 2],
}

impl FrameBounds {
    fn new(camera: crate::projection::Camera) -> Self {
        Self { camera, anchor: None, lower: [f64::INFINITY; 2], upper: [f64::NEG_INFINITY; 2] }
    }

    pub(crate) fn animation(request: &Value) -> Result<Option<Self>, String> {
        let manual = request.get("center").is_some() || request.get("zoom").is_some();
        let fit = request.get("fit").map(|v| v.as_bool().ok_or("fit must be boolean")).transpose()?.unwrap_or(!manual);
        if !fit || request["projection"] == "perspective" {
            return Ok(None);
        }
        Ok(Some(Self::new(crate::projection::Camera::parse(request)?)))
    }

    fn include(&mut self, points: impl Iterator<Item = [f64; 3]>) {
        for point in points {
            let anchor = *self.anchor.get_or_insert(point);
            let offset = std::array::from_fn(|axis| point[axis] - anchor[axis]);
            let projected = [dot(offset, self.camera.right), dot(offset, self.camera.up)];
            for axis in 0..2 {
                self.lower[axis] = self.lower[axis].min(projected[axis]);
                self.upper[axis] = self.upper[axis].max(projected[axis]);
            }
        }
    }

    pub(crate) fn include_pose(&mut self, mesh: &Mesh, vertices: &BTreeMap<u64, [f64; 3]>, request: &Value) -> Result<(), String> {
        let visible = CaptureVisibility::parse(request, mesh)?;
        self.include(vertices.iter().filter(|(id, _)| visible.includes_vertex(id)).map(|(_, point)| *point));
        Ok(())
    }

    pub(crate) fn has_extent(&self) -> bool {
        self.upper[0] > self.lower[0] || self.upper[1] > self.lower[1]
    }

    pub(crate) fn fit(self, request: &mut Value) -> Result<(), String> {
        let Self { camera, anchor, lower, upper } = self;
        let anchor = anchor.ok_or("no visible vertices to frame")?;

        let scale = (camera.width as f64 / 800.0).min(camera.height as f64 / 600.0);
        let pixels_per_unit = (camera.width as f64 / (upper[0] - lower[0]))
            .min(camera.height as f64 / (upper[1] - lower[1])) * 0.84;
        let zoom = pixels_per_unit / scale;
        if !zoom.is_finite() || zoom <= 0.0 {
            return Err("visible geometry has no finite projected extent".into());
        }

        let x = lower[0].midpoint(upper[0]);
        let y = lower[1].midpoint(upper[1]);
        let center: [f64; 3] = std::array::from_fn(|axis| anchor[axis] + x * camera.right[axis] + y * camera.up[axis]);
        request["center"] = json!(center);
        request["zoom"] = json!(zoom);
        Ok(())
    }
}

pub(super) fn inspect_patch_view(mesh: &Mesh, view: &View, request: &Value) -> Result<Value, String> {
    let rect = patch_context::Rect::parse(&request["rect"], view.camera.width, view.camera.height)?;
    let mode = match request.get("patch_base").map(Value::as_str) {
        None | Some(Some("clay")) => "clay",
        Some(Some("vertex_colors")) => "vertex_colors",
        Some(Some("material")) => "material",
        _ => return Err("patch_base must be clay, vertex_colors or material".into()),
    };
    let plane = request.get("plane").map(|value| patch_context::PlaneCheck::parse(mesh, value)).transpose()?;
    let options = Options::parse(&json!({"width":view.camera.width,"height":view.camera.height,"mode":if mode == "clay" { "shaded" } else { mode }}))?;
    let mut result = capture_image(mesh, view, &options, None, None, Some((rect, plane.as_ref())), None)?;
    if request.get("patch_base").is_some() {
        result["patch_base"] = json!(mode);
    }
    Ok(result)
}

pub(super) fn opening_preview(mesh: &Mesh, view: &View, plan: &crate::opening_feature::Plan) -> Result<Value, String> {
    let request = json!({"width":view.camera.width,"height":view.camera.height,"mode":"shaded","clean":true});
    let options = Options::parse(&request)?;
    capture_image(mesh, view, &options, None, None, None, Some(ImageOverlay::Opening(plan)))
}

enum ImageOverlay<'a> {
    Pick(&'a crate::picking::Overlay<'a>),
    Opening(&'a crate::opening_feature::Plan),
    Lasso(&'a crate::image_lasso::Lasso),
    Measure(&'a crate::image_lasso::Lasso),
}

mod pick;
pub(super) use pick::preview as pick_preview;

pub(super) fn lasso_faces(mesh: &Mesh, view: &View, lasso: &crate::image_lasso::Lasso) -> Result<BTreeSet<u64>, String> {
    let options = Options::parse(&json!({"width":view.camera.width,"height":view.camera.height}))?;
    let ids = capture_image(mesh, view, &options, None, None, None, Some(ImageOverlay::Measure(lasso)))?;
    serde_json::from_value(ids).map_err(|e| e.to_string())
}

pub(super) fn lasso_preview(mesh: &Mesh, view: &View, request: &Value) -> Result<Value, String> {
    let options = Options::parse(&json!({"width": view.camera.width, "height": view.camera.height, "mode": "shaded", "clean": true}))?;
    let lasso = crate::image_lasso::Lasso::parse(mesh, request, options.width, options.height)?;
    let mut result = capture_image(mesh, view, &options, None, None, None, Some(ImageOverlay::Lasso(&lasso)))?;
    result["camera"] = view.camera.metadata();
    result["visibility"] = view.visibility.metadata();
    Ok(result)
}

struct VertexMarker {
    id: u64,
    point: [f64; 3],
    hidden: bool,
}

fn hide_occluded_markers(markers: &mut [VertexMarker], triangle: [[f64; 3]; 3]) {
    let [a, b, c] = triangle;
    let left = a[0].min(b[0]).min(c[0]);
    let right = a[0].max(b[0]).max(c[0]);
    // Allow both other barycentric weights to reach the negative hit tolerance.
    let padding = (right - left) * 2e-8 + 1e-7;
    let start = markers.partition_point(|marker| marker.point[0] < left - padding);
    for marker in &mut markers[start..] {
        if marker.point[0] > right + padding {
            break;
        }
        if marker.hidden {
            continue;
        }

        if let Some(depth) = projected_depth(marker.point, triangle) {
            marker.hidden = depth > marker.point[2] + 1e-7;
        }
    }
}

fn capture_image(mesh: &Mesh, view: &View, options: &Options, depths: Option<&mut Vec<f64>>, thumbnail: Option<&mut Vec<u8>>, context: Option<(patch_context::Rect, Option<&patch_context::PlaneCheck>)>, overlay: Option<ImageOverlay<'_>>) -> Result<Value, String> {
    let width = options.width;
    let height = options.height;
    let background = match options.mode {
        Mode::Depth | Mode::FaceIds | Mode::ObjectIds | Mode::CollectionIds => [0, 0, 0],
        Mode::Normals => [32, 32, 32],
        Mode::Silhouette => [255, 255, 255],
        _ => [232, 232, 232],
    };
    let mut canvas = Canvas {
        width,
        height,
        pixels: background.repeat(width * height),
        depths: vec![f64::NEG_INFINITY; width * height],
        face_ids: vec![0; width * height],
        occupied: vec![false; width * height],
    };
    let rig = if options.review {
        studio_review::Rig::new(mesh, view, options.studio.light)?
    } else {
        None
    };
    let mut transparent: Option<Canvas> = None;
    let blend = matches!(options.mode, Mode::Material | Mode::LitVertexColors | Mode::Textured);
    let minimum = view
        .points
        .values()
        .map(|p| view.camera.linear_depth(p[2]))
        .fold(f64::INFINITY, f64::min);
    let mut maximum = view
        .points
        .values()
        .map(|p| view.camera.linear_depth(p[2]))
        .fold(f64::NEG_INFINITY, f64::max);
    if view.camera.perspective()
        && mesh
            .faces
            .values()
            .filter(|face| view.visibility.includes_vertex(&face[0]))
            .any(|face| {
                (0..face.len()).any(|index| {
                    view.camera.contains(mesh.vertices[&face[index]])
                        != view
                            .camera
                            .contains(mesh.vertices[&face[(index + 1) % face.len()]])
                })
            })
    {
        maximum = view.camera.near_depth();
    }
    let range = options.depth_range.unwrap_or(if minimum.is_finite() {
        [minimum, maximum]
    } else {
        [0.0, 0.0]
    });
    let mut palette = BTreeMap::new();
    let mut used_colors = BTreeSet::new();
    let mut object_palette = BTreeMap::new();
    let mut object_colors = BTreeMap::new();
    let mut owners = BTreeMap::new();
    if matches!(options.mode, Mode::ObjectIds | Mode::CollectionIds) {
        let mut used = BTreeSet::new();
        for (index, (id, object)) in mesh.objects.iter().enumerate() {
            let color = categorical_color(index, &mut used)?;
            object_colors.insert(*id, color);
            object_palette.insert(
                format!("#{:02x}{:02x}{:02x}", color[0], color[1], color[2]),
                *id,
            );
            for vertex in &object.vertices {
                owners.insert(*vertex, *id);
            }
        }
    }
    let collection_palette = if options.mode == Mode::CollectionIds {
        Some(crate::collections::colors(mesh)?)
    } else {
        None
    };
    let corner_normals = crate::normals::corners(mesh);
    let curvature = (options.mode == Mode::Curvature).then(|| crate::appearance_tools::curvature_colors(mesh));
    let vertex_colors = curvature.as_ref().unwrap_or(&mesh.vertex_colors);
    let mut linear_vertices = BTreeSet::new();
    if matches!(options.mode, Mode::VertexColors | Mode::LitVertexColors | Mode::Textured | Mode::Material) {
        for object in mesh.objects.values() {
            if object.vertex_color_space == crate::objects::VertexColorSpace::Linear {
                linear_vertices.extend(object.vertices.iter().copied());
            }
        }
    }
    let materials: BTreeMap<_, _> = if options.mode == Mode::Material {
        mesh.textures
            .iter()
            .map(|(name, texture)| Ok((name.clone(), crate::material::Prepared::new(texture)?)))
            .collect::<Result<_, String>>()?
    } else {
        BTreeMap::new()
    };
    let textures: BTreeMap<_, _> = if options.mode == Mode::Textured {
        mesh.textures
            .iter()
            .map(|(name, texture)| Ok((name.clone(), crate::uv::pixels(texture)?)))
            .collect::<Result<_, String>>()?
    } else {
        BTreeMap::new()
    };
    let mut markers = Vec::new();
    if !options.clean {
        for (&id, &point) in &view.points {
            if point[0] >= 0.0 && point[0] < width as f64 && point[1] >= 0.0 && point[1] < height as f64 {
                markers.push(VertexMarker { id, point, hidden: false });
            }
        }
        markers.sort_unstable_by(|a, b| a.point[0].total_cmp(&b.point[0]));
    }

    let mut edges = BTreeMap::<(u64, u64), Vec<u64>>::new();
    let mut triangle_count = 0;
    let mut nonplanar_count = 0;
    let mut nonplanar_sample = Vec::new();
    for (index, (id, face)) in mesh.faces.iter().enumerate() {
        let complete_uv = crate::uv::complete(mesh, *id);
        let linear_paint = linear_vertices.contains(&face[0]);
        let texture = if options.mode == Mode::Textured {
            mesh.face_textures
                .get(id)
                .map(|name| (&mesh.textures[name], &textures[name]))
        } else {
            None
        };
        let normal = face_normal(mesh, face);
        let material = mesh
            .face_textures
            .get(id)
            .and_then(|name| materials.get(name));
        let center = std::array::from_fn(|axis| {
            face.iter()
                .map(|id| mesh.vertices[id][axis] / face.len() as f64)
                .sum()
        });
        let toward_camera = view.camera.toward(center);
        let face_color = if options.mode == Mode::CollectionIds {
            mesh.primary_collections
                .get(&owners[&face[0]])
                .map(|id| collection_palette.as_ref().unwrap().colors[id])
                .unwrap_or([128, 128, 128])
        } else if options.mode == Mode::ObjectIds {
            object_colors[&owners[&face[0]]]
        } else {
            categorical_color(index, &mut used_colors)?
        };
        if options.mode == Mode::FaceIds {
            palette.insert(
                format!(
                    "#{:02x}{:02x}{:02x}",
                    face_color[0], face_color[1], face_color[2]
                ),
                *id,
            );
        }
        if !view.visibility.includes_vertex(&face[0]) {
            continue;
        }

        if options.mode == Mode::Tessellation && face.len() > 3 {
            let origin = mesh.vertices[&face[0]];
            let mut scale: f64 = 0.0;
            let mut deviation: f64 = 0.0;
            for vertex in face {
                let position = mesh.vertices[vertex];
                let offset = std::array::from_fn(|axis| position[axis] - origin[axis]);
                scale = scale.max(offset[0].hypot(offset[1]).hypot(offset[2]));
                deviation = deviation.max(dot(offset, normal).abs());
            }
            if deviation > scale * 1e-6 {
                nonplanar_count += 1;
                if nonplanar_sample.len() < 8 {
                    nonplanar_sample.push(*id);
                }
            }
        }
        let opacity = mesh.face_textures.get(id).and_then(|name| mesh.textures[name].opacity);
        let target = if blend && opacity.is_some() {
            if opacity == Some(0.0) {
                continue;
            }
            transparent.get_or_insert_with(|| canvas.clone())
        } else {
            &mut canvas
        };
        for [i0, i1, i2] in crate::normals::triangles(mesh, face) {
            if options.mode == Mode::Tessellation {
                triangle_count += 1;
                let triangle_edges = [(i0, i1), (i1, i2), (i2, i0)];
                for (start, end) in triangle_edges {
                    let a = face[start];
                    let b = face[end];
                    let incident = edges.entry((a.min(b), a.max(b))).or_default();
                    if incident.last() != Some(id) {
                        incident.push(*id);
                    }
                }
            }
            let triangle_normal = if matches!(options.mode, Mode::Material | Mode::LitVertexColors | Mode::Orientation) {
                crate::normals::face(mesh, &[face[i0], face[i1], face[i2]])
            } else { normal };
            let back_facing = dot(triangle_normal, view.camera.toward(mesh.vertices[&face[i0]])) < 0.0;
            if options.mode == Mode::Material && back_facing && material.is_some_and(|m| !m.double_sided) { continue; }
            let tangent_frame = if options.mode == Mode::Material && complete_uv {
                crate::material::frame(
                    [
                        mesh.vertices[&face[i0]],
                        mesh.vertices[&face[i1]],
                        mesh.vertices[&face[i2]],
                    ],
                    [
                        mesh.uvs[id][&face[i0]],
                        mesh.uvs[id][&face[i1]],
                        mesh.uvs[id][&face[i2]],
                    ],
                )
            } else {
                None
            };
            let original = [mesh.vertices[&face[i0]], mesh.vertices[&face[i1]], mesh.vertices[&face[i2]]];
            let triangles = view.camera.clip_triangle(original);
            let normals = [
                corner_normals[id][i0],
                corner_normals[id][i1],
                corner_normals[id][i2],
            ];
            for triangle in triangles {
                let points = [
                    view.camera.raster_point(triangle[0].position)?,
                    view.camera.raster_point(triangle[1].position)?,
                    view.camera.raster_point(triangle[2].position)?,
                ];
                if !markers.is_empty() {
                    hide_occluded_markers(&mut markers, points);
                }
                let vertices = [face[i0], face[i1], face[i2]];
                let colors = vertices.map(|v| vertex_colors.get(&v).copied().unwrap_or([1.0; 3]));
                let coords = if complete_uv {
                    vertices.map(|v| mesh.uvs[id][&v])
                } else {
                    [[0.0; 2]; 3]
                };
                let gradients = if material.is_some() && complete_uv {
                    let uv = triangle.map(|corner| std::array::from_fn(|axis| (0..3).map(|i| coords[i][axis] * corner.weights[i]).sum()));
                    Some(crate::material::Gradients::new(points, uv, view.camera.perspective()))
                } else { None };
                target.triangle(points, *id, |depth, mut weights| {
                    if view.camera.perspective() {
                        weights =
                            std::array::from_fn(|index| weights[index] * points[index][2] / depth);
                    }
                    let original_weights: [f64; 3] = std::array::from_fn(|axis| {
                        (0..3)
                            .map(|index| weights[index] * triangle[index].weights[axis])
                            .sum()
                    });
                    if matches!(
                        options.mode,
                        Mode::UvChecker | Mode::Textured | Mode::VertexColors | Mode::Curvature | Mode::LitVertexColors | Mode::Material
                    ) {
                        let paint: [f64; 3] = std::array::from_fn(|axis| {
                            (0..3)
                                .map(|corner| {
                                    colors[corner][axis]
                                        * original_weights[corner]
                                })
                                .sum()
                        });
                        // Interpolate linear samples before converting them for display.
                        let paint = if linear_paint && matches!(options.mode, Mode::VertexColors | Mode::Textured) {
                            paint.map(crate::material::srgb)
                        } else {
                            paint
                        };
                        if matches!(options.mode, Mode::VertexColors | Mode::Curvature) {
                            return Some(paint
                                .map(|channel| (channel * 255.0).round().clamp(0.0, 255.0) as u8));
                        }
                        let lit_paint = options.mode == Mode::LitVertexColors;
                        let untextured_linear = linear_paint && options.mode == Mode::Material && material.is_none();
                        let uv = if lit_paint || untextured_linear {
                            [0.0; 2]
                        } else if complete_uv {
                            std::array::from_fn(|axis| {
                                (0..3).map(|corner| coords[corner][axis] * original_weights[corner]).sum()
                            })
                        } else {
                            return Some([255, 0, 255]);
                        };
                        if options.mode == Mode::Material || lit_paint {
                            let q = if view.camera.perspective() { depth } else { 1.0 };
                            let lod = gradients.as_ref().zip(material).map_or(0.0, |(g,m)| g.lod(uv,q,m.dimensions));
                            if material.is_some_and(|material| material.masked(uv,lod)) {
                                return None;
                            }
                            let smooth = crate::normals::unit(std::array::from_fn(|axis| {
                                (0..3)
                                    .map(|corner| normals[corner][axis] * original_weights[corner])
                                    .sum()
                            }));
                            let position = std::array::from_fn(|axis| {
                                (0..3)
                                    .map(|corner| {
                                        original[corner][axis]
                                            * original_weights[corner]
                                    })
                                    .sum()
                            });
                            let toward = view.camera.toward(position);
                            let shaded = crate::material::shade(
                                material,
                                uv,
                                lod,
                                paint,
                                linear_paint,
                                smooth,
                                tangent_frame,
                                toward,
                                back_facing,
                                rig.as_ref().map_or(options.studio, |rig| {
                                    let mut studio = options.studio;
                                    studio.key = rig.visibility(position, triangle_normal);
                                    studio
                                }),
                            );
                            if lit_paint && opacity.is_some_and(|value| value < 1.0) {
                                return Some(options.studio.clear_surface(smooth, toward, shaded));
                            }
                            return Some(shaded);
                        }
                        return Some(if options.mode == Mode::UvChecker {
                            crate::uv::checker(uv)
                        } else if let Some((texture, data)) = texture {
                            let index = crate::uv::texel_offset(texture.width, texture.height, uv);
                            if crate::uv::below_cutoff(texture.alpha_cutoff, data[index + 3]) {
                                return None;
                            }
                            let color = crate::uv::sample(texture, data, uv, false);
                            std::array::from_fn(|axis| {
                                (f64::from(color[axis]) * paint[axis])
                                    .round()
                                    .clamp(0.0, 255.0) as u8
                            })
                        } else {
                            [128; 3]
                        });
                    }
                    let smooth = crate::normals::unit(std::array::from_fn(|axis| {
                        (0..3).map(|i| normals[i][axis] * original_weights[i]).sum()
                    }));
                    if options.mode == Mode::ReflectionStripes {
                        let point = std::array::from_fn(|axis| {
                            original.iter().zip(original_weights).map(|(vertex, weight)| vertex[axis] * weight).sum()
                        });
                        let toward = normalize(view.camera.toward(point));
                        let alignment = dot(smooth, toward);
                        let reflected = std::array::from_fn(|axis| 2.0 * alignment * smooth[axis] - toward[axis]);
                        let stripe = (dot(reflected, view.camera.right) * 7.0 * std::f64::consts::PI).sin();
                        let gray = (124.0 + 104.0 * (stripe * 3.0).clamp(-1.0, 1.0)) as u8;
                        return Some([gray; 3]);
                    }
                    let normal = if options.mode == Mode::Orientation {
                        triangle_normal
                    } else {
                        smooth
                    };
                    Some(shade(
                        normal,
                        view.camera.linear_depth(depth),
                        if options.mode == Mode::Orientation { view.camera.toward(mesh.vertices[&face[i0]]) } else { toward_camera },
                        options.mode,
                        range,
                        face_color,
                    ))
                });
            }
        }
    }
    if let Some((rect, plane)) = context {
        return patch_context::render(&canvas, mesh, view, rect, plane);
    }
    // Resolve the nearest transparent skin against the final opaque depth buffer.
    if let Some(layer) = transparent {
        for (index, depth) in layer.depths.into_iter().enumerate() {
            if depth <= canvas.depths[index] {
                continue;
            }
            let face = layer.face_ids[index];
            let opacity = mesh.textures[&mesh.face_textures[&face]].opacity.unwrap();
            for channel in index * 3..index * 3 + 3 {
                let behind = f64::from(canvas.pixels[channel]);
                let front = f64::from(layer.pixels[channel]);
                canvas.pixels[channel] = (behind + opacity * (front - behind)).round() as u8;
            }
            canvas.depths[index] = depth;
            canvas.face_ids[index] = face;
            canvas.occupied[index] = true;
        }
    }
    if let Some(ImageOverlay::Measure(lasso)) = overlay {
        let (faces, _) = lasso.measure(mesh, width, &canvas.face_ids);
        return Ok(json!(faces));
    }
    if let Some(depths) = depths {
        *depths = canvas.depths;
        return Ok(Value::Null);
    }
    if let Some(thumbnail) = thumbnail {
        if canvas.occupied.contains(&true) {
            let mut rgba = Vec::with_capacity(width * height * 4);
            for (color, occupied) in canvas.pixels.chunks_exact(3).zip(&canvas.occupied) {
                if *occupied {
                    rgba.extend_from_slice(color);
                    rgba.push(255);
                } else {
                    rgba.extend_from_slice(&[0; 4]);
                }
            }
            *thumbnail = encode_png(width, height, png::ColorType::Rgba, &rgba)?;
        }
        return Ok(Value::Null);
    }
    if options.mode == Mode::Topology || !options.clean {
        for (id, face) in &mesh.faces {
            if !view.visibility.includes_vertex(&face[0]) {
                continue;
            }
            for i in 0..face.len() {
                let a = face[i];
                let b = face[(i + 1) % face.len()];
                edges.entry((a.min(b), a.max(b))).or_default().push(*id);
            }
        }
    }
    for ((a, b), faces) in edges {
        if let Some([first, second]) = view
            .camera
            .raster_segment(mesh.vertices[&a], mesh.vertices[&b])?
        {
            canvas.edge(first, second, &faces);
        }
    }
    if !options.clean {
        // Preserve the original paint order for overlapping markers.
        markers.sort_unstable_by_key(|marker| marker.id);
        for marker in markers {
            if marker.hidden {
                continue;
            }
            let color = if mesh.selection.contains(&marker.id) {
                [204, 112, 16]
            } else {
                [35, 35, 35]
            };
            canvas.marker(marker.point, color);
        }
    }
    if let Some(ImageOverlay::Opening(plan)) = overlay {
        let hold = [0, 102, 211];
        let blend = [240, 145, 0];
        let moving = [180, 30, 105];
        for (index, pixel) in canvas.pixels.chunks_exact_mut(3).enumerate() {
            let face = canvas.face_ids[index];
            if plan.affected_faces.contains(&face) {
                for channel in 0..3 {
                    pixel[channel] = (pixel[channel] as f64 * 0.70 + blend[channel] as f64 * 0.30) as u8;
                }
            }
        }
        for (i, rail) in plan.rails.iter().enumerate() {
            let color = [hold,blend,moving,blend][i];
            for edge in rail.windows(2) {
                if let Some([a,b]) = view.camera.raster_segment(mesh.vertices[&edge[0]], mesh.vertices[&edge[1]])? {
                    let incident = mesh.faces.iter().filter_map(|(id, vs)| (vs.contains(&edge[0]) && vs.contains(&edge[1])).then_some(*id)).collect::<Vec<_>>();
                    canvas.colored_edge(a, b, &incident, color);
                }
            }
        }
        for (id, color) in plan.weights.iter().map(|(id,w)| (id, if *w == 1.0 {moving} else {blend})).chain(plan.held.iter().map(|id| (id,hold))) {
            if let Some(&point) = view.points.get(id) {
                if (-1..=1).any(|y| (-1..=1).any(|x| canvas.is_visible([point[0]+x as f64,point[1]+y as f64,point[2]+1e-4], None))) {
                    canvas.marker(point, color);
                }
            }
        }
    }
    let focus = match overlay {
        Some(ImageOverlay::Pick(plan)) => pick::draw(&mut canvas, mesh, view, plan)?,
        _ => None,
    };
    let mut lasso_data = None;
    if let Some(ImageOverlay::Lasso(lasso)) = overlay {
        let (selected, data) = lasso.measure(mesh, width, &canvas.face_ids);
        for (index, pixel) in canvas.pixels.chunks_exact_mut(3).enumerate() {
            if selected.contains(&canvas.face_ids[index]) {
                for (channel, marker) in pixel.iter_mut().zip([15,165,210]) {
                    *channel = (*channel as f64 * 0.5 + marker as f64 * 0.5) as u8;
                }
            }
        }
        let path = lasso.polygon();
        for (a,b) in path.iter().zip(path.iter().cycle().skip(1)) {
            canvas.colored_edge([a[0],a[1],f64::MAX], [b[0],b[1],f64::MAX], &[], [210,36,113]);
        }
        lasso_data = Some(data);
    }
    if let Some(rig) = &rig {
        rig.finish(view, &mut canvas);
    }
    let png = encode_png(width, height, png::ColorType::Rgb, &canvas.pixels)?;
    let encoded = base64::encode(&png);
    let svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{width}\" height=\"{height}\" viewBox=\"0 0 {width} {height}\"><image width=\"{width}\" height=\"{height}\" href=\"data:image/png;base64,{encoded}\"/></svg>"
    );
    let mut result = json!({"svg":svg, "png_base64":encoded, "mode":options.name(), "clean":options.clean, "background_rgb":background, "depth_range":range, "depth_encoding":"linear camera-space z: far=32, near=255; background=0; larger z is nearer", "normal_space":"world", "normal_encoding":"RGB = round(255 * (normal + 1) / 2); no lighting or gamma", "face_id_colors":palette, "object_id_colors":object_palette, "collection_id_colors":if options.mode == Mode::CollectionIds {json!(collection_palette.as_ref().unwrap().legend)} else {json!({})}, "unassigned_collection_rgb":[128,128,128], "projection":if view.camera.perspective() {"perspective"} else {"orthographic"}});
    if let Some(rig) = rig {
        result["review"] = json!({"preset":"studio","version":1,"ground_y":rig.floor,
            "light":options.studio.light,"environment":"room","shadow_size":studio_review::SIZE,
            "camera":view.camera.metadata(),"filter":"contrast","output":"sRGB"});
        result["background_rgb"] = Value::Null;
    }
    if let Some(detail) = focus {
        result["views"] = json!({"detail":detail});
    }
    if let Some(data) = lasso_data {
        result["lasso"] = data;
    }
    result["thin_features"] = thin_features(mesh, view, options);
    if options.mode == Mode::Orientation {
        let visible = canvas.occupied.iter().filter(|occupied| **occupied).count();
        let back = canvas.pixels.chunks_exact(3).filter(|rgb| *rgb == [220, 55, 40]).count();
        let ratio = (visible > 0).then(|| back as f64 / visible as f64);
        result["orientation"] = json!({"visible_pixels":visible,"back_facing_pixels":back,"back_facing_ratio":ratio});
    }
    if options.mode == Mode::Tessellation {
        result["tessellation"] = json!({"triangle_count":triangle_count,"nonplanar_face_count":nonplanar_count,"nonplanar_face_sample":nonplanar_sample});
    }
    Ok(result)
}

pub(crate) fn encode_png(width: usize, height: usize, color: png::ColorType, pixels: &[u8]) -> Result<Vec<u8>, String> {
    let mut png = Vec::new();
    let mut encoder = png::Encoder::new(&mut png, width as u32, height as u32);
    encoder.set_color(color);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().map_err(|error| error.to_string())?;
    writer.write_image_data(pixels).map_err(|error| error.to_string())?;
    drop(writer);
    Ok(png)
}

impl View {
    pub(crate) fn project(mesh: &Mesh, request: &Value, revision: u64) -> Result<Self, String> {
        let camera = crate::projection::Camera::parse(request)?;
        let visibility = CaptureVisibility::parse(request, mesh)?;
        let mut points = BTreeMap::new();
        for (id,position) in &mesh.vertices {
            if visibility.includes_vertex(id) && camera.contains(*position) {
                points.insert(*id, camera.raster_point(*position)?);
            }
        }
        Ok(Self { revision, points, camera, visibility })
    }
}

pub(crate) fn thin_feature_constraint(mesh: &Mesh, object: Option<u64>, limit: &Value) -> Result<Value, String> {
    let mut request = limit.get("camera").filter(|value| value.is_object()).ok_or("thin feature constraint requires a camera")?.clone();
    if request.get("width").is_none() || request.get("height").is_none() {
        return Err("thin feature camera must declare width and height".into());
    }
    if let Some(object) = object { request["solo_objects"] = json!([object]); }
    request["thin_feature_pixels"] = limit.get("threshold_pixels").ok_or("thin feature constraint requires threshold_pixels")?.clone();
    let maximum = |name: &str| {
        limit.get(name).map(|value| value.as_u64().ok_or_else(|| format!("{name} must be a nonnegative integer"))).unwrap_or(Ok(0))
    };
    let max_faces = maximum("max_faces")?;
    let max_edges = maximum("max_edges")?;
    let options = Options::parse(&request)?;
    let view = View::project(mesh, &request, 0)?;
    let measured = thin_features(mesh, &view, &options);
    let has_geometry = measured["measured_faces"].as_u64().unwrap_or(0) > 0;
    let passed = has_geometry && measured["face_count"].as_u64().unwrap() <= max_faces && measured["edge_count"].as_u64().unwrap() <= max_edges;
    Ok(json!({"passed":passed,"measured":measured,"max_faces":max_faces,"max_edges":max_edges,
        "scope_in_frame":has_geometry,"camera":view.camera.metadata()}))
}

fn thin_features(mesh: &Mesh, view: &View, options: &Options) -> Value {
    let threshold = options.thin_feature_pixels;
    let inside = |point: &[f64; 3]| {
        (0.0..options.width as f64).contains(&point[0]) && (0.0..options.height as f64).contains(&point[1])
    };
    let mut edge_ids = BTreeSet::new();
    let mut thin_edges = 0;
    let mut edge_sample = Vec::new();
    let mut thin_faces = 0;
    let mut face_sample = Vec::new();
    let mut measured_faces = 0;
    let mut measured_edges = 0;
    for (id, face) in &mesh.faces {
        if !view.visibility.includes_vertex(&face[0]) {
            continue;
        }
        let mut longest = [0.0; 2];
        let mut longest_length = 0.0;
        let mut complete = true;
        for i in 0..face.len() {
            let a = face[i];
            let b = face[(i + 1) % face.len()];
            let Some((p,q)) = view.points.get(&a).zip(view.points.get(&b)) else {
                complete = false;
                continue;
            };
            if !inside(p) || !inside(q) {
                complete = false;
                continue;
            }
            let dx = q[0] - p[0];
            let dy = q[1] - p[1];
            let length = dx.hypot(dy);
            if length > longest_length {
                longest_length = length;
                longest = [dx/length, dy/length];
            }
            let edge = (a.min(b), a.max(b));
            if edge_ids.insert(edge) {
                measured_edges += 1;
                if length < threshold {
                    thin_edges += 1;
                    if edge_sample.len() < 16 {
                        edge_sample.push(json!({"vertices":edge,"length_pixels":length}));
                    }
                }
            }
        }
        if !complete { continue; }
        measured_faces += 1;
        let mut minimum = f64::INFINITY;
        let mut maximum = f64::NEG_INFINITY;
        for vertex in face {
            let p = view.points[vertex];
            let across = longest[0]*p[1] - longest[1]*p[0];
            minimum = minimum.min(across);
            maximum = maximum.max(across);
        }
        let width = maximum - minimum;
        if width < threshold {
            thin_faces += 1;
            if face_sample.len() < 16 {
                face_sample.push(json!({"face":id,"width_pixels":width}));
            }
        }
    }
    json!({"threshold_pixels":threshold,"face_count":thin_faces,"edge_count":thin_edges,
        "face_sample":face_sample,"edge_sample":edge_sample,"measured_faces":measured_faces,"measured_edges":measured_edges,
        "scope":"Fully in-frame authored faces and edges of included objects, including occluded geometry. Width is the projected span perpendicular to the longest authored perimeter edge."})
}

pub(super) fn categorical_color(index: usize, used: &mut BTreeSet<u32>) -> Result<[u8; 3], String> {
    if used.len() >= 0xffffff {
        return Err("too many faces for unique 24-bit face colors".into());
    }

    let hue = (index as f64 * 0.618033988749895).fract() * 6.0;
    let sector = hue.floor() as usize;
    let fraction = hue - hue.floor();
    let value = 0.95;
    let p = value * (1.0 - 0.78);
    let q = value * (1.0 - 0.78 * fraction);
    let t = value * (1.0 - 0.78 * (1.0 - fraction));
    let rgb = match sector {
        0 => [value, t, p],
        1 => [q, value, p],
        2 => [p, value, t],
        3 => [p, q, value],
        4 => [t, p, value],
        _ => [value, p, q],
    };
    let rgb = rgb.map(|channel| (channel * 255.0).round() as u32);
    let mut code = (rgb[0] << 16) | (rgb[1] << 8) | rgb[2];
    if used.contains(&code) {
        code = ((index as u32 + 1).wrapping_mul(0x9e3779)) & 0xffffff;
    }
    while code == 0 || !used.insert(code) {
        code = (code + 1) & 0xffffff;
    }
    Ok([(code >> 16) as u8, (code >> 8) as u8, code as u8])
}

fn shade(
    mut normal: [f64; 3],
    depth: f64,
    toward_camera: [f64; 3],
    mode: Mode,
    range: [f64; 2],
    face_color: [u8; 3],
) -> [u8; 3] {
    let front = dot(normal, toward_camera) >= 0.0;
    match mode {
        Mode::Normals => {
            normal.map(|value| ((value + 1.0) * 127.5).round().clamp(0.0, 255.0) as u8)
        }
        Mode::Depth => {
            let fraction = if range[1] > range[0] {
                (depth - range[0]) / (range[1] - range[0])
            } else {
                0.5
            };
            let value = (32.0 + 223.0 * fraction.clamp(0.0, 1.0)).round() as u8;
            [value; 3]
        }
        Mode::Silhouette => [0, 0, 0],
        Mode::UvChecker | Mode::Textured | Mode::VertexColors | Mode::Curvature | Mode::LitVertexColors | Mode::Material | Mode::ReflectionStripes => [255, 0, 255],
        Mode::FaceIds | Mode::ObjectIds | Mode::CollectionIds => face_color,
        Mode::Orientation => {
            if front {
                [180; 3]
            } else {
                [220, 55, 40]
            }
        }
        Mode::Shaded | Mode::Topology | Mode::Tessellation => {
            if !front {
                normal = normal.map(|value| -value);
            }
            let key = dot(normal, normalize([-3.0, 5.0, 4.0])).max(0.0);
            let fill = dot(normal, normalize([4.0, 2.0, 1.0])).max(0.0);
            let rim = dot(normal, normalize([1.0, 3.0, -4.0])).max(0.0);
            let ambient = 0.12 + 0.20 * (normal[1] * 0.5 + 0.5);
            let light = ambient + key * 0.8 + fill * 0.27 + rim * 0.38;
            let linear = light * 0.45;
            let value = (255.0 * (linear / (linear + 0.65)).powf(1.0 / 2.2))
                .round()
                .clamp(0.0, 255.0) as u8;
            [value; 3]
        }
    }
}

impl Canvas {
    fn triangle(
        &mut self,
        points: [[f64; 3]; 3],
        face_id: u64,
        color: impl Fn(f64, [f64; 3]) -> Option<[u8; 3]>,
    ) {
        let [a, b, c] = points;
        let denominator = (b[1] - c[1]) * (a[0] - c[0]) + (c[0] - b[0]) * (a[1] - c[1]);
        if !denominator.is_finite() || denominator.abs() < 1e-12 {
            return;
        }

        let min_x = a[0].min(b[0]).min(c[0]).floor().max(0.0) as usize;
        let max_x = a[0].max(b[0]).max(c[0]).ceil().min(self.width as f64) as usize;
        let min_y = a[1].min(b[1]).min(c[1]).floor().max(0.0) as usize;
        let max_y = a[1].max(b[1]).max(c[1]).ceil().min(self.height as f64) as usize;
        for y in min_y..max_y {
            for x in min_x..max_x {
                let px = x as f64 + 0.5;
                let py = y as f64 + 0.5;
                let u = ((b[1] - c[1]) * (px - c[0]) + (c[0] - b[0]) * (py - c[1])) / denominator;
                let v = ((c[1] - a[1]) * (px - c[0]) + (a[0] - c[0]) * (py - c[1])) / denominator;
                let w = 1.0 - u - v;
                if u < -1e-10 || v < -1e-10 || w < -1e-10 {
                    continue;
                }

                let depth = u * a[2] + v * b[2] + w * c[2];
                let index = y * self.width + x;
                if depth <= self.depths[index] {
                    continue;
                }
                let Some(color) = color(depth, [u, v, w]) else { continue };

                self.depths[index] = depth;
                self.face_ids[index] = face_id;
                self.occupied[index] = true;
                self.pixels[index * 3..index * 3 + 3].copy_from_slice(&color);
            }
        }
    }

    fn is_visible(&self, point: [f64; 3], face_id: Option<u64>) -> bool {
        let x = point[0].floor() as i32;
        let y = point[1].floor() as i32;
        if x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 {
            return false;
        }

        let index = y as usize * self.width + x as usize;
        if let Some(face) = face_id {
            return self.occupied[index] && self.face_ids[index] == face;
        }

        let tolerance = point[2].abs().max(self.depths[index].abs()).max(1.0) * 1e-7;
        !self.occupied[index] || point[2] >= self.depths[index] - tolerance
    }

    fn edge(&mut self, a: [f64; 3], b: [f64; 3], incident_faces: &[u64]) {
        self.colored_edge(a, b, incident_faces, [45; 3]);
    }

    fn colored_edge(&mut self, a: [f64; 3], b: [f64; 3], incident_faces: &[u64], color: [u8;3]) {
        let mut low: f64 = 0.0;
        let mut high: f64 = 1.0;
        for (axis, maximum) in [(0, self.width as f64 - 1.0), (1, self.height as f64 - 1.0)] {
            let delta = b[axis] - a[axis];
            if delta.abs() < 1e-12 {
                if a[axis] < 0.0 || a[axis] > maximum {
                    return;
                }
                continue;
            }
            let start = -a[axis] / delta;
            let end = (maximum - a[axis]) / delta;
            low = low.max(start.min(end));
            high = high.min(start.max(end));
        }
        if low > high {
            return;
        }

        let length = (b[0] - a[0]).abs().max((b[1] - a[1]).abs()) * (high - low);
        let steps = length
            .ceil()
            .clamp(1.0, (self.width + self.height) as f64 * 2.0) as usize;
        for step in 0..=steps {
            let fraction = low + (high - low) * step as f64 / steps as f64;
            let point = std::array::from_fn(|axis| a[axis] * (1.0 - fraction) + b[axis] * fraction);
            let x = point[0].floor() as i32;
            let y = point[1].floor() as i32;
            if x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 {
                continue;
            }
            let index = y as usize * self.width + x as usize;
            if incident_faces.contains(&self.face_ids[index]) || self.is_visible(point, None) {
                self.pixel(point[0].floor() as i32, point[1].floor() as i32, color);
            }
        }
    }

    fn pixel(&mut self, x: i32, y: i32, color: [u8; 3]) {
        if x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 {
            return;
        }

        let index = (y as usize * self.width + x as usize) * 3;
        self.pixels[index..index + 3].copy_from_slice(&color);
    }

    fn marker(&mut self, point: [f64; 3], color: [u8; 3]) {
        for dy in -3..=3 {
            for dx in -3..=3 {
                if dx * dx + dy * dy <= 9 {
                    self.pixel(point[0] as i32 + dx, point[1] as i32 + dy, color);
                }
            }
        }
    }

    fn label(&mut self, x: i32, y: i32, text: &str, color: [u8; 3]) {
        const DIGITS: [u16; 10] = [
            0b111_101_101_101_111,
            0b010_110_010_010_111,
            0b111_001_111_100_111,
            0b111_001_111_001_111,
            0b101_101_111_001_001,
            0b111_100_111_001_111,
            0b111_100_111_101_111,
            0b111_001_001_001_001,
            0b111_101_111_101_111,
            0b111_101_111_001_111,
        ];
        for (index, character) in text.chars().enumerate() {
            let glyph = if ('A'..='F').contains(&character) {
                [0b010_101_111_101_101, 0b110_101_110_101_110, 0b011_100_100_100_011,
                 0b110_101_101_101_110, 0b111_100_110_100_111, 0b111_100_110_100_100][character as usize - 'A' as usize]
            } else if character == 'f' {
                0b011_010_111_010_010
            } else if let Some(digit) = character.to_digit(10) {
                DIGITS[digit as usize]
            } else {
                continue;
            };
            for row in 0..5 {
                for column in 0..3 {
                    if glyph & (1 << (14 - row * 3 - column)) == 0 {
                        continue;
                    }
                    for dy in 0..2 {
                        for dx in 0..2 {
                            self.pixel(
                                x + index as i32 * 8 + column * 2 + dx,
                                y + row * 2 + dy,
                                color,
                            );
                        }
                    }
                }
            }
        }
    }
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn normalize(vector: [f64; 3]) -> [f64; 3] {
    let length = dot(vector, vector).sqrt();
    if length > 0.0 {
        vector.map(|value| value / length)
    } else {
        [0.0; 3]
    }
}
fn face_normal(mesh: &Mesh, face: &[u64]) -> [f64; 3] {
    let origin = mesh.vertices[&face[0]];
    let mut normal = [0.0; 3];
    for i in 1..face.len() - 1 {
        let a: [f64; 3] = std::array::from_fn(|axis| mesh.vertices[&face[i]][axis] - origin[axis]);
        let b: [f64; 3] =
            std::array::from_fn(|axis| mesh.vertices[&face[i + 1]][axis] - origin[axis]);
        for (axis, value) in normal.iter_mut().enumerate() {
            let j = (axis + 1) % 3;
            let k = (axis + 2) % 3;
            *value += a[j] * b[k] - a[k] * b[j];
        }
    }
    normalize(normal)
}
