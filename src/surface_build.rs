use crate::{
    Mesh,
    command_catalog::tool,
    geometry::{add, cross, mul, sub},
    normals::{face, unit},
    patches, surface_ops,
};
use serde_json::{Value, json};
use std::collections::BTreeMap;

pub(super) fn tools() -> Vec<Value> {
    let ids = json!({"type":"array","items":{"type":"integer"},"minItems":1});
    let mut tools = crate::surface_region::tools();
    tools.push(tool(
            "extend_boundary",
            "Continue a free closed boundary with welded quad rows. Profile pairs are absolute [forward along surface, signed normal offset] from rim, implicit [0,0]. Returns rings, end and bands[row][edge] face IDs. See boundary-extension.",
            json!({"type":"object","properties":{"object":{"type":"integer"},"boundary":ids,"frame":{"enum":["surface"]},"profile":{"type":"array","minItems":1,"items":{"type":"array","minItems":2,"maxItems":2,"items":{"type":"number"}}}},"required":["object","boundary","profile"]}),
        ));
    tools.push(tool(
            "extract_surface",
            "Copy a disk of faces or project an independent fitted outline with a rounded edge profile. Use region from surface_region or inline anchor, up, outline. See fitted-layers.",
            json!({"type":"object","properties":{"object":{"type":"integer"},"faces":ids,"name":{"type":"string"},"offset":{"type":"number"},"thickness":{"type":"number","minimum":0}},"required":[]}),
        ));
    crate::surface_region::add_fields(&mut tools.last_mut().unwrap()["inputSchema"]["properties"]);
    tools
}

pub(super) fn extend(mesh: &mut Mesh, r: &Value) -> Result<Value, String> {
    let object = surface_ops::object(mesh, r)?;
    let ring = surface_ops::read_loop(mesh, object, &r["boundary"])?;
    let n = ring.len();
    if r.get("frame").is_some_and(|f| f != "surface") {
        return Err("frame must be surface".into());
    }
    let mut profile: Vec<[f64; 2]> = serde_json::from_value(r["profile"].clone())
        .map_err(|_| "profile requires [forward, normal] pairs")?;
    if profile.first() != Some(&[0., 0.]) {
        profile.insert(0, [0., 0.])
    }
    if profile.len() < 2 || profile.len() > 16384 / n || profile.windows(2).any(|w| w[0] == w[1]) {
        return Err(
            "profile requires distinct successive rows and at most 16384 total points".into(),
        );
    }
    let edges = surface_ops::edges(mesh, Some(object));
    let mut normals = vec![[0.; 3]; n];
    let mut reversed = false;
    for i in 0..n {
        let j = (i + 1) % n;
        let (a, b) = (ring[i], ring[j]);
        let (id, start, _) = edges[&(a.min(b), a.max(b))][0];
        if i > 0 && reversed != (a != start) {
            return Err("inconsistent boundary winding".into());
        }
        reversed = a != start;
        let normal = face(mesh, &mesh.faces[&id]);
        for k in [i, j] {
            normals[k] = add(normals[k], normal);
        }
    }
    // Keep columns in the caller's order even when the loop runs against face winding.
    let mut points: Vec<_> = ring.iter().map(|v| json!(v)).collect();
    let mut polygons = Vec::new();
    for (row, &[distance, offset]) in profile[1..].iter().enumerate() {
        for i in 0..n {
            let j = (i + 1) % n;
            let p = mesh.vertices[&ring[i]];
            let tangent = add(
                unit(sub(mesh.vertices[&ring[j]], p)),
                unit(sub(p, mesh.vertices[&ring[(i + n - 1) % n]])),
            );
            let normal = unit(normals[i]);
            let forward = unit(cross(tangent, normal));
            if forward == [0.; 3] {
                return Err("undefined boundary frame".into());
            }
            points.push(json!(add(
                p,
                add(
                    mul(forward, if reversed { -distance } else { distance }),
                    mul(normal, offset)
                )
            )));
        }
        let start = row * n;
        for [a,b,c,d] in crate::layout::row_quads(n, true, |i| start+i, |i| start+n+i) {
            let mut quad = [b,a,d,c];
            if reversed {
                quad.reverse();
            }
            polygons.push(quad);
        }
    }
    let mut out = patches::add_surface(
        mesh,
        &json!({"object":object,"mode":"append","points":points,"polygons":polygons}),
    )?;
    out["rings"] = json!(
        out["vertices"]
            .as_array()
            .unwrap()
            .chunks(n)
            .collect::<Vec<_>>()
    );
    out["end"] = out["rings"][profile.len() - 1].clone();
    out["bands"] = json!(
        out["created_faces"]
            .as_array()
            .unwrap()
            .chunks(n)
            .collect::<Vec<_>>()
    );
    out["available"] = json!({"continue":"extend_boundary","select_patch":"surface_region","fitted_layer":"extract_surface","finish":"profile_perimeter","help":"fitted-layers"});
    Ok(out)
}

pub(super) fn extract(mesh: &mut Mesh, r: &Value) -> Result<Value, String> {
    if r.get("profile").is_some() {
        return Err("profile requires a projected outline, see fitted-layers".into());
    }
    let (object, faces, border) = patches::source(mesh, r)?;
    let number = |key: &str| {
        r.get(key).map_or(Ok(0.), |v| {
            v.as_f64().ok_or_else(|| format!("{key} must be numeric"))
        })
    };
    let offset = number("offset")?;
    let thickness = number("thickness")?;
    if thickness < 0. {
        return Err("thickness cannot be negative".into());
    }
    let mut normals = BTreeMap::new();
    for id in &faces {
        let polygon = &mesh.faces[id];
        let normal = face(mesh, polygon);
        for v in polygon {
            if !mesh.objects[&object].vertices.contains(v) {
                return Err("face outside source object".into());
            }
            let sum = normals.entry(*v).or_insert([0.; 3]);
            *sum = add(*sum, normal);
        }
    }
    let index: BTreeMap<_, _> = normals.keys().enumerate().map(|(i, v)| (*v, i)).collect();
    let n = index.len();
    let mut points = Vec::new();
    let mut polygons = Vec::new();
    let solid = thickness > 0.;
    for layer in 0..=usize::from(solid) {
        for (v, sum) in &normals {
            let normal = unit(*sum);
            if normal == [0.; 3] {
                return Err("undefined patch normal".into());
            }
            points.push(add(
                mesh.vertices[v],
                mul(normal, offset + layer as f64 * thickness),
            ));
        }
        for id in &faces {
            let mut polygon: Vec<_> = mesh.faces[id]
                .iter()
                .map(|v| index[v] + layer * n)
                .collect();
            if solid && layer == 0 {
                polygon.reverse()
            }
            polygons.push(polygon);
        }
    }
    if solid {
        for i in 0..border.len() {
            let a = index[&border[i]];
            let b = index[&border[(i + 1) % border.len()]];
            polygons.push(vec![a, b, b + n, a + n]);
        }
    }
    patches::add_surface(
        mesh,
        &json!({"name":r.get("name").cloned().unwrap_or(json!("Layer")),"points":points,"polygons":polygons}),
    )
}
