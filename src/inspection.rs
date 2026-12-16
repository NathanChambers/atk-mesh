use crate::Mesh;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

pub(super) fn region(mesh: &Mesh, request: &Value, revision: u64) -> Result<Value, String> {
    let mut faces = read_ids(request.get("faces"))?;
    let vertices = read_ids(request.get("vertices"))?;
    if faces.is_empty() && vertices.is_empty() {
        return Err("inspect_region requires face or vertex IDs".into());
    }
    if faces.iter().any(|id| !mesh.faces.contains_key(id)) {
        return Err("unknown region face".into());
    }
    if vertices.iter().any(|id| !mesh.vertices.contains_key(id)) {
        return Err("unknown region vertex".into());
    }

    for (id, face) in &mesh.faces {
        if face.iter().any(|id| vertices.contains(id)) {
            faces.insert(*id);
        }
    }
    let selected_faces: BTreeMap<_, _> = faces
        .iter()
        .map(|id| (*id, mesh.faces[id].clone()))
        .collect();
    let mut core_vertices = vertices;
    for face in selected_faces.values() {
        core_vertices.extend(face);
    }
    let mut neighbor_faces = BTreeMap::new();
    let mut adjacency: BTreeMap<u64, BTreeSet<u64>> = core_vertices
        .iter()
        .map(|id| (*id, BTreeSet::new()))
        .collect();
    let mut edge_incidence = BTreeMap::<(u64, u64), Vec<u64>>::new();
    let mut region_edges = BTreeMap::<(u64, u64), usize>::new();
    for (id, face) in &mesh.faces {
        let touches_region = face.iter().any(|id| core_vertices.contains(id));
        if touches_region && !faces.contains(id) {
            neighbor_faces.insert(*id, face.clone());
        }

        for i in 0..face.len() {
            let a = face[i];
            let b = face[(i + 1) % face.len()];
            let edge = (a.min(b), a.max(b));
            if faces.contains(id) {
                *region_edges.entry(edge).or_default() += 1;
            }
            edge_incidence.entry(edge).or_default().push(*id);
            if let Some(neighbors) = adjacency.get_mut(&a) {
                neighbors.insert(b);
            }
            if let Some(neighbors) = adjacency.get_mut(&b) {
                neighbors.insert(a);
            }
        }
    }
    let mut context_ids = core_vertices.clone();
    for face in neighbor_faces.values() {
        context_ids.extend(face);
    }
    let positions: BTreeMap<_, _> = core_vertices
        .iter()
        .map(|id| (*id, mesh.vertices[id]))
        .collect();
    let context: BTreeMap<_, _> = context_ids
        .iter()
        .map(|id| (*id, mesh.vertices[id]))
        .collect();
    let minimum: [f64; 3] = std::array::from_fn(|axis| {
        positions
            .values()
            .map(|point| point[axis])
            .fold(f64::INFINITY, f64::min)
    });
    let maximum: [f64; 3] = std::array::from_fn(|axis| {
        positions
            .values()
            .map(|point| point[axis])
            .fold(f64::NEG_INFINITY, f64::max)
    });
    let boundary: Vec<_> = region_edges
        .iter()
        .filter(|(_, count)| **count == 1)
        .map(|((a, b), _)| [*a, *b])
        .collect();
    let incidence: Vec<_> = region_edges
        .keys()
        .map(|edge| {
            let owners = &edge_incidence[edge];
            let mut row = json!({"edge":[edge.0,edge.1],"faces":owners});
            if request["bend"] == true && let [a,b] = owners.as_slice() {
                let first = crate::normals::face(mesh, &mesh.faces[a]);
                let second = crate::normals::face(mesh, &mesh.faces[b]);
                if first != [0.0;3] && second != [0.0;3] {
                    row["bend_degrees"] = json!(crate::geometry::dot(first,second).clamp(-1.,1.).acos().to_degrees());
                }
            }
            row
        })
        .collect();
    let mut region_adjacency: BTreeMap<u64, BTreeSet<u64>> = core_vertices
        .iter().map(|id| (*id, BTreeSet::new())).collect();
    for &(a, b) in region_edges.keys() {
        region_adjacency.get_mut(&a).unwrap().insert(b);
        region_adjacency.get_mut(&b).unwrap().insert(a);
    }
    let components = crate::diagnostics::connected_components(&region_adjacency);
    Ok(
        json!({"revision":revision,"faces":selected_faces,"vertices":positions,"neighbor_faces":neighbor_faces,"context_vertices":context,"adjacency":adjacency,"bounds":{"min":minimum,"max":maximum},"boundary_edges":boundary,"edge_incidence":incidence,"topology":{"disconnected_components":components.len()}}),
    )
}

fn read_ids(value: Option<&Value>) -> Result<BTreeSet<u64>, String> {
    match value {
        Some(value) => serde_json::from_value(value.clone())
            .map_err(|_| "region IDs must be arrays of unsigned integers".into()),
        None => Ok(BTreeSet::new()),
    }
}

pub(super) fn nearby(mesh: &Mesh, request: &Value, revision: u64) -> Result<Value, String> {
    use crate::geometry::{closest_triangle, length, sub};
    let center = crate::vector(&request["center"])?;
    let radius = request["radius"].as_f64().filter(|x| *x > 0.0).ok_or("radius must be positive")?;
    let (offset, limit) = crate::responses::page(request)?;
    let filter = request.get("object").map(|v| v.as_u64().ok_or("object must be an ID")).transpose()?;
    if filter.is_some_and(|id| !mesh.objects.contains_key(&id)) {
        return Err("unknown object".into());
    }
    let mut owners = BTreeMap::new();
    for (&id, object) in &mesh.objects {
        if filter.is_none_or(|target| target == id) {
            owners.extend(object.vertices.iter().map(|v| (*v, id)));
        }
    }
    let mut hits = Vec::new();
    for (&id, face) in &mesh.faces {
        let Some(&owner) = owners.get(&face[0]) else { continue };
        let outside = (0..3).any(|axis| {
            face.iter().all(|v| mesh.vertices[v][axis] < center[axis] - radius)
                || face.iter().all(|v| mesh.vertices[v][axis] > center[axis] + radius)
        });
        if outside { continue; }
        let nearest = crate::normals::triangles(mesh, face).into_iter().map(|triangle| {
            let xyz = triangle.map(|i| mesh.vertices[&face[i]]);
            let point = closest_triangle(center, xyz);
            (length(sub(point, center)), point)
        }).min_by(|a,b| a.0.total_cmp(&b.0));
        if let Some((distance, point)) = nearest && distance <= radius {
            hits.push((distance, id, owner, point));
        }
    }
    hits.sort_by(|a,b| a.0.total_cmp(&b.0));
    let total = hits.len();
    let next = offset.saturating_add(limit);
    let items: Vec<_> = hits.into_iter().skip(offset).take(limit).map(|(distance, face, object, point)| {
        json!({"distance":distance,"face":face,"object":object,"point":point})
    }).collect();
    let ids: Vec<_> = items.iter().map(|item| &item["face"]).collect();
    let mut result = json!({"revision":revision,"total":total,"items":items,"offset":offset,"next_offset":(next < total).then_some(next),"vertices":{},"faces":{},"edges":[]});
    if !ids.is_empty() {
        let mut local = region(mesh, &json!({"faces":ids,"bend":true}), revision)?;
        result["vertices"] = local["vertices"].take();
        result["faces"] = local["faces"].take();
        result["edges"] = local["edge_incidence"].take();
    }
    Ok(result)
}
