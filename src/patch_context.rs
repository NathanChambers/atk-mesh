use super::{Canvas, face_normal};
use crate::{Mesh, View, base64, geometry::dot};
use serde_json::{Value, json};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

const CREASE: [u8; 3] = [224, 136, 0];
const OBJECT_EDGE: [u8; 3] = [0, 113, 156];
const INK: [u8; 3] = [23, 37, 44];
const CREASE_LIMIT: usize = 16;
const FACE_LIMIT: usize = 128;
const OBJECT_LIMIT: usize = 16;
const BADGE_LIMIT: usize = 4;

#[derive(Clone, Copy)]
pub(super) struct Rect([usize; 4]);

impl Rect {
    pub(super) fn parse(value: &Value, width: usize, height: usize) -> Result<Self, String> {
        let rect: [usize; 4] = serde_json::from_value(value.clone())
            .map_err(|_| "rect must be [left, top, right, bottom] in integer capture pixels")?;
        let [left, top, right, bottom] = rect;
        if left >= right || top >= bottom || right > width || bottom > height {
            return Err("rect must be nonempty and inside the saved capture".into());
        }
        Ok(Self(rect))
    }

    fn local(self, x: usize, y: usize) -> usize {
        let [left, top, right, _] = self.0;
        (y - top) * (right - left) + (x - left)
    }

    fn segment(self, a: [f64; 3], b: [f64; 3]) -> Option<([f64; 3], [f64; 3])> {
        let [left, top, right, bottom] = self.0;
        let mut low: f64 = 0.0;
        let mut high: f64 = 1.0;
        for (axis, min, max) in [(0, left, right), (1, top, bottom)] {
            let delta = b[axis] - a[axis];
            if delta.abs() < 1e-12 {
                if a[axis] < min as f64 || a[axis] >= max as f64 {
                    return None;
                }
                continue;
            }
            let first = (min as f64 - a[axis]) / delta;
            let last = (max as f64 - a[axis]) / delta;
            low = low.max(first.min(last));
            high = high.min(first.max(last));
        }
        if low >= high {
            return None;
        }
        let at = |t: f64| std::array::from_fn(|axis| a[axis] + (b[axis] - a[axis]) * t);
        Some((at(low), at(high)))
    }
}

pub(super) struct PlaneCheck {
    object: u64,
    origin: [f64; 3],
    normal: [f64; 3],
    tolerance: f64,
    faces: Option<BTreeSet<u64>>,
    excluded: BTreeSet<u64>,
    sections: Vec<Section>,
}

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Section {
    axis: usize,
    coordinate: f64,
}

impl PlaneCheck {
    pub(super) fn parse(mesh: &Mesh, value: &Value) -> Result<Self, String> {
        let object = value["object"].as_u64().ok_or("plane.object is required")?;
        let owner = mesh.objects.get(&object).ok_or("unknown plane.object")?;
        let origin: [f64; 3] = serde_json::from_value(value["origin"].clone())
            .map_err(|_| "plane.origin must have three finite world coordinates")?;
        let normal: [f64; 3] = serde_json::from_value(value["normal"].clone())
            .map_err(|_| "plane.normal must have three finite components")?;
        let length = normal[0].hypot(normal[1]).hypot(normal[2]);
        if !length.is_finite() || length <= 1e-12 {
            return Err("plane.normal must be nonzero and finite".into());
        }
        let tolerance = value["tolerance"]
            .as_f64()
            .filter(|n| n.is_finite() && *n > 0.0)
            .ok_or("plane.tolerance must be positive in scene units")?;
        let faces: Option<BTreeSet<u64>> = value
            .get("faces")
            .map(|items| {
                let ids: Vec<u64> = serde_json::from_value(items.clone())
                    .map_err(|_| "plane.faces must contain face IDs")?;
                if ids.is_empty() || ids.len() > 4096 {
                    return Err("plane.faces must contain 1 to 4096 IDs");
                }
                let owned: BTreeSet<_> = owner.vertices.iter().copied().collect();
                for id in &ids {
                    if !mesh
                        .faces
                        .get(id)
                        .is_some_and(|vs| vs.iter().all(|v| owned.contains(v)))
                    {
                        return Err("plane.faces includes an unknown or foreign face");
                    }
                }
                Ok(ids.into_iter().collect())
            })
            .transpose()?;
        let owned: BTreeSet<_> = owner.vertices.iter().copied().collect();
        let excluded: BTreeSet<u64> = value
            .get("exclude_faces")
            .map(|v| serde_json::from_value(v.clone()))
            .transpose()
            .map_err(|_| "plane.exclude_faces must be face IDs")?
            .unwrap_or_default();
        if excluded.len() > 4096
            || excluded.iter().any(|id| {
                !mesh
                    .faces
                    .get(id)
                    .is_some_and(|vs| vs.iter().all(|v| owned.contains(v)))
                    || faces.as_ref().is_some_and(|set| !set.contains(id))
            })
        {
            return Err("plane.exclude_faces must belong to the measurement scope".into());
        }
        let sections: Vec<Section> = value
            .get("sections")
            .map(|v| serde_json::from_value(v.clone()))
            .transpose()
            .map_err(|_| "plane.sections must contain axis and coordinate")?
            .unwrap_or_default();
        if sections.len() > 16
            || sections
                .iter()
                .any(|s| s.axis > 2 || !s.coordinate.is_finite())
        {
            return Err("plane.sections requires up to 16 axis cuts (0=X, 1=Y, 2=Z)".into());
        }
        Ok(Self {
            object,
            origin,
            normal: normal.map(|n| n / length),
            tolerance,
            faces,
            excluded,
            sections,
        })
    }

    fn signed_distance(&self, point: [f64; 3]) -> f64 {
        dot(
            self.normal,
            std::array::from_fn(|i| point[i] - self.origin[i]),
        )
    }

    fn measure(
        &self,
        mesh: &Mesh,
        visible: &BTreeMap<u64, usize>,
        owners: &BTreeMap<u64, u64>,
    ) -> (BTreeMap<u64, f64>, Value) {
        let ids: Vec<_> = match &self.faces {
            Some(faces) => faces.iter().copied().collect(),
            None => visible
                .keys()
                .copied()
                .filter(|id| owners.get(id) == Some(&self.object))
                .collect(),
        };
        let mut deviations = BTreeMap::new();
        let mut worst = Vec::new();
        for id in ids {
            if self.excluded.contains(&id) {
                continue;
            }
            let (&vertex, delta) = mesh.faces[&id]
                .iter()
                .map(|vertex| (vertex, self.signed_distance(mesh.vertices[vertex])))
                .max_by(|a, b| a.1.abs().total_cmp(&b.1.abs()))
                .unwrap();
            deviations.insert(id, delta);
            worst.push((id, vertex, delta));
        }
        worst.sort_by(|a, b| b.2.abs().total_cmp(&a.2.abs()).then(a.0.cmp(&b.0)));
        let sections = self
            .sections
            .iter()
            .map(|section| {
                let mut samples = Vec::new();
                let mut intersected = 0;
                for id in deviations.keys() {
                    let face = &mesh.faces[id];
                    let before = samples.len();
                    for (&a, &b) in face.iter().zip(face.iter().cycle().skip(1)) {
                        let pa = mesh.vertices[&a];
                        let pb = mesh.vertices[&b];
                        let da = pa[section.axis] - section.coordinate;
                        let db = pb[section.axis] - section.coordinate;
                        if da.abs() < 1e-10 {
                            samples.push(self.signed_distance(pa));
                        }
                        if da * db < 0.0 {
                            let t = da / (da - db);
                            samples.push(self.signed_distance(std::array::from_fn(|i| {
                                pa[i] + (pb[i] - pa[i]) * t
                            })));
                        }
                    }
                    if samples.len() > before {
                        intersected += 1;
                    }
                }
                samples.sort_by(f64::total_cmp);
                json!({"axis":section.axis,"coordinate":section.coordinate,"faces":intersected,
                "min_signed_distance":samples.first(),"max_signed_distance":samples.last()})
            })
            .collect::<Vec<_>>();
        let result = json!({
            "object":self.object,"origin":self.origin,"normal":self.normal,"tolerance":self.tolerance,
            "scope":if self.faces.is_some() {"explicit_faces"} else {"visible_faces"},
            "measured_faces":worst.len(),
            "excluded_faces":self.excluded,
            "sections":sections,
            "faces_outside_tolerance":worst.iter().filter(|entry| entry.2.abs() > self.tolerance).count(),
            "visible_measured_faces":worst.iter().filter(|entry| visible.contains_key(&entry.0)).count(),
            "max_abs_distance":worst.first().map(|entry| entry.2.abs()),
            "worst_faces":worst.iter().take(24).map(|(face, vertex, delta)| {
                json!({"face":face,"vertex":vertex,"signed_distance":delta,"visible":visible.contains_key(face)})
            }).collect::<Vec<_>>(),
            "legend":"Green: all face vertices within tolerance. Red: worst vertex toward normal; violet: away. Blue hatching: intentionally excluded; face tint uses the worst vertex, not pixel depth."
        });
        (deviations, result)
    }
}

struct Crease {
    owner: u64,
    vertices: (u64, u64),
    faces: [u64; 2],
    angle: f64,
    pixels: Vec<(usize, usize)>,
}

pub(super) fn render(
    canvas: &Canvas,
    mesh: &Mesh,
    view: &View,
    rect: Rect,
    plane: Option<&PlaneCheck>,
) -> Result<Value, String> {
    let [left, top, right, bottom] = rect.0;
    let width = right - left;
    let height = bottom - top;
    let mut owner_by_vertex = BTreeMap::new();
    for (id, object) in &mesh.objects {
        owner_by_vertex.extend(object.vertices.iter().map(|vertex| (*vertex, *id)));
    }
    let owner_by_face: BTreeMap<_, _> = mesh
        .faces
        .iter()
        .filter_map(|(id, face)| owner_by_vertex.get(&face[0]).map(|owner| (*id, *owner)))
        .collect();
    let visible_face = |x: usize, y: usize| {
        let index = y * canvas.width + x;
        canvas.occupied[index].then_some(canvas.face_ids[index])
    };
    let mut visible_pixels = BTreeMap::<u64, usize>::new();
    let mut owner_at = vec![None; width * height];
    let mut pixels = Vec::with_capacity(width * height * 3);
    for y in top..bottom {
        let row = (y * canvas.width + left) * 3;
        pixels.extend_from_slice(&canvas.pixels[row..row + width * 3]);
        for x in left..right {
            if let Some(face) = visible_face(x, y) {
                *visible_pixels.entry(face).or_default() += 1;
                owner_at[rect.local(x, y)] = owner_by_face.get(&face).copied();
            }
        }
    }

    let plane_result = plane.map(|plane| {
        let (distances, report) = plane.measure(mesh, &visible_pixels, &owner_by_face);
        for y in top..bottom {
            for x in left..right {
                if visible_face(x, y).is_some_and(|face| plane.excluded.contains(&face)) {
                    let local = rect.local(x, y) * 3;
                    if (x + y) % 9 < 2 {
                        pixels[local..local + 3].copy_from_slice(&[63, 162, 217]);
                    }
                    continue;
                }
                let Some(distance) = visible_face(x, y).and_then(|face| distances.get(&face))
                else {
                    continue;
                };
                let tint = if distance.abs() <= plane.tolerance {
                    [24, 164, 111]
                } else if *distance > 0.0 {
                    [244, 64, 41]
                } else {
                    [148, 70, 228]
                };
                let local = rect.local(x, y) * 3;
                let strength = if distance.abs() <= plane.tolerance {
                    0.30
                } else {
                    (0.24 + 0.26 * (distance.abs() / plane.tolerance).ln()).min(0.78)
                };
                for channel in 0..3 {
                    pixels[local + channel] = (f64::from(pixels[local + channel])
                        * (1.0 - strength)
                        + f64::from(tint[channel]) * strength)
                        .round() as u8;
                }
            }
        }
        report
    });
    let mut by_owner = BTreeMap::<u64, Vec<(u64, usize)>>::new();
    for (&face, &count) in &visible_pixels {
        if let Some(owner) = owner_by_face.get(&face) {
            by_owner.entry(*owner).or_default().push((face, count));
        }
    }
    let mut ranked: Vec<_> = by_owner
        .iter()
        .map(|(&owner, faces)| (owner, faces.iter().map(|(_, count)| count).sum::<usize>()))
        .collect();
    ranked.sort_by_key(|(owner, count)| (Reverse(*count), *owner));

    let mut incident = BTreeMap::<_, Vec<u64>>::new();
    let mut normals = BTreeMap::new();
    for (&id, face) in &mesh.faces {
        if !view.visibility.includes_vertex(&face[0]) {
            continue;
        }
        normals.insert(id, face_normal(mesh, face));
        for (&a, &b) in face.iter().zip(face.iter().cycle().skip(1)) {
            incident.entry((a.min(b), a.max(b))).or_default().push(id);
        }
    }

    let main_owners: BTreeSet<_> = ranked.iter().take(BADGE_LIMIT).map(|(id, _)| *id).collect();
    let mut creases = Vec::new();
    let mut smooth_edges = 0;
    for (&vertices, uses) in &incident {
        let &[a, b] = uses.as_slice() else { continue };
        let Some(owner) = owner_by_face.get(&a).copied() else {
            continue;
        };
        if !main_owners.contains(&owner) || owner_by_face.get(&b) != Some(&owner) {
            continue;
        }
        if !visible_pixels.contains_key(&a) && !visible_pixels.contains_key(&b) {
            continue;
        }
        let angle = dot(normals[&a], normals[&b])
            .clamp(-1.0, 1.0)
            .acos()
            .to_degrees();
        let Some([first, second]) = view
            .camera
            .raster_segment(mesh.vertices[&vertices.0], mesh.vertices[&vertices.1])?
        else {
            continue;
        };
        let Some((first, second)) = rect.segment(first, second) else {
            continue;
        };
        let steps = (second[0] - first[0])
            .abs()
            .max((second[1] - first[1]).abs())
            .ceil() as usize;
        if steps < 8 {
            continue;
        }
        let mut samples = Vec::new();
        for step in 0..=steps {
            let t = step as f64 / steps as f64;
            let x = (first[0] + (second[0] - first[0]) * t).floor() as usize;
            let y = (first[1] + (second[1] - first[1]) * t).floor() as usize;
            if x >= left
                && y >= top
                && x < right
                && y < bottom
                && visible_face(x, y).is_some_and(|face| face == a || face == b)
            {
                samples.push((x, y));
            }
        }
        if samples.len() < 8 {
            continue;
        }
        if angle < 20.0 {
            smooth_edges += 1;
            continue;
        }
        creases.push(Crease {
            owner,
            vertices,
            faces: [a, b],
            angle,
            pixels: samples,
        });
    }
    creases.sort_by_key(|edge| (Reverse(edge.pixels.len()), edge.vertices));

    let paint = |pixels: &mut [u8], x, y, color: [u8; 3]| {
        let index = rect.local(x, y) * 3;
        pixels[index..index + 3].copy_from_slice(&color);
    };
    let mut folds = Vec::new();
    let mut per_object = BTreeMap::<u64, usize>::new();
    for edge in &creases {
        if folds.len() == CREASE_LIMIT {
            break;
        }
        let count = per_object.entry(edge.owner).or_default();
        if *count == 4 {
            continue;
        }
        *count += 1;
        for &(x, y) in &edge.pixels {
            paint(&mut pixels, x, y, CREASE);
            if x + 1 < right && owner_at[rect.local(x + 1, y)] == Some(edge.owner) {
                paint(&mut pixels, x + 1, y, CREASE);
            }
        }
        let middle = edge.pixels[edge.pixels.len() / 2];
        folds.push(json!({"object":edge.owner,"vertices":edge.vertices,"faces":edge.faces,"angle_degrees":edge.angle,"pixel":[middle.0,middle.1]}));
    }

    let mut object_edges = BTreeMap::<(u64, u64), usize>::new();
    for y in top..bottom {
        for x in left..right {
            let Some(owner) = owner_at[rect.local(x, y)] else {
                continue;
            };
            for (nx, ny) in [(x + 1, y), (x, y + 1)] {
                if nx >= right || ny >= bottom {
                    continue;
                }
                let Some(adjacent) = owner_at[rect.local(nx, ny)] else {
                    continue;
                };
                if owner == adjacent {
                    continue;
                }
                *object_edges
                    .entry((owner.min(adjacent), owner.max(adjacent)))
                    .or_default() += 1;
                if main_owners.contains(&owner)
                    && main_owners.contains(&adjacent)
                    && (x + y) % 10 < 6
                {
                    paint(&mut pixels, x, y, OBJECT_EDGE);
                    paint(&mut pixels, nx, ny, OBJECT_EDGE);
                }
            }
        }
    }

    let mut crop = Canvas {
        width,
        height,
        pixels,
        depths: Vec::new(),
        face_ids: Vec::new(),
        occupied: Vec::new(),
    };
    let mut badges = Vec::new();
    let mut objects = Vec::new();
    for &(id, count) in ranked.iter().take(OBJECT_LIMIT) {
        let faces = by_owner.get_mut(&id).unwrap();
        faces.sort_by_key(|(face, pixels)| (Reverse(*pixels), *face));
        let face_ids: Vec<_> = faces.iter().take(FACE_LIMIT).map(|(id, _)| *id).collect();
        let patch_vertices: BTreeSet<_> = face_ids
            .iter()
            .flat_map(|face| mesh.faces[face].iter().copied())
            .collect();
        let face_set: BTreeSet<_> = face_ids.iter().copied().collect();
        let touched: Vec<_> = mesh
            .faces
            .iter()
            .filter(|(face, vertices)| {
                !face_set.contains(face) && vertices.iter().any(|v| patch_vertices.contains(v))
            })
            .map(|(&face, _)| face)
            .collect();
        let badge = if badges.len() < BADGE_LIMIT && count >= 72 && main_owners.contains(&id) {
            place_badge(&mut crop, &owner_at, id, &badges)
        } else {
            None
        };
        let label = badge.map(|(x, y)| {
            badges.push((x, y));
            badges.len()
        });
        objects.push(json!({"object":id,"name":mesh.objects[&id].name,"label":label,
            "badge_pixel":badge.map(|(x,y)| [x+left,y+top]),"visible_pixels":count,
            "visible_face_count":faces.len(),"visible_faces":face_ids,
            "other_faces_sharing_vertices_with_listed_faces_count":touched.len(),
            "other_faces_sharing_vertices_with_listed_faces":touched.iter().take(FACE_LIMIT).collect::<Vec<_>>()}));
    }
    let mut boundaries: Vec<_> = object_edges.into_iter().collect();
    boundaries.sort_by_key(|(pair, count)| (Reverse(*count), *pair));
    let boundaries = boundaries
        .into_iter()
        .take(32)
        .map(|(pair, count)| json!({"objects":pair,"adjacent_pixels":count}))
        .collect::<Vec<_>>();
    let png = super::encode_png(width, height, png::ColorType::Rgb, &crop.pixels)?;
    let mut result = json!({"png_base64":base64::encode(&png),"width":width,"height":height,
        "rect":rect.0,"revision":view.revision,"object_count":ranked.len(),"objects":objects,
        "object_boundaries_in_view":boundaries,"highlighted_shared_creases":folds,
        "visible_shallow_shared_edges_not_drawn":smooth_edges,
        "legend":{"numbered_badges":"See objects[].label for names and IDs.",
            "amber":"Visible shared edges with at least a 20 degree face-normal change, capped for readability.",
            "dashed_blue":"Visible boundaries between the main objects in the crop. This does not establish contact or welding."}});
    if let Some(report) = plane_result {
        result["plane"] = report;
    }
    Ok(result)
}

fn place_badge(
    crop: &mut Canvas,
    owner_at: &[Option<u64>],
    id: u64,
    used: &[(usize, usize)],
) -> Option<(usize, usize)> {
    let check = |x, y| owner_at[y * crop.width + x] == Some(id);
    let mut best = None;
    for y in (12..crop.height.saturating_sub(12)).step_by(3) {
        for x in (12..crop.width.saturating_sub(12)).step_by(3) {
            if !check(x, y)
                || used
                    .iter()
                    .any(|&(ux, uy)| ux.abs_diff(x) < 37 && uy.abs_diff(y) < 28)
            {
                continue;
            }
            let room = [7, 11, 18, 26]
                .into_iter()
                .take_while(|&r| {
                    x >= r
                        && y >= r
                        && x + r < crop.width
                        && y + r < crop.height
                        && [
                            (x - r, y),
                            (x + r, y),
                            (x, y - r),
                            (x, y + r),
                            (x - r, y - r),
                            (x + r, y - r),
                            (x - r, y + r),
                            (x + r, y + r),
                        ]
                        .into_iter()
                        .all(|(x, y)| check(x, y))
                })
                .count();
            if room == 0 {
                continue;
            }
            let score = (
                room,
                Reverse(x.abs_diff(crop.width / 2) + y.abs_diff(crop.height / 2)),
            );
            if best.is_none_or(|(previous, _, _)| score > previous) {
                best = Some((score, x, y));
            }
        }
    }
    let (_, x, y) = best?;
    for dy in -10i32..=10 {
        for dx in -10i32..=10 {
            let d = dx * dx + dy * dy;
            if d <= 100 {
                crop.pixel(
                    x as i32 + dx,
                    y as i32 + dy,
                    if d <= 74 { INK } else { [250; 3] },
                );
            }
        }
    }
    crop.label(
        x as i32 - 3,
        y as i32 - 5,
        &(used.len() + 1).to_string(),
        [255; 3],
    );
    Some((x, y))
}
