use crate::{Mesh, collections, geometry::*, objects, topology};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::BTreeSet;

type Point = [f64; 3];
#[derive(Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
struct Fit {
    thickness: f64,
    inset: f64,
    returns: Vec<[f64; 2]>,
    floor: bool,
    trim: Vec<Trim>,
    attach: BTreeSet<u64>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Trim {
    name: String,
    profile: Vec<[f64; 2]>,
}

struct Rim<'a> {
    ids: &'a [u64],
    center: Point,
    normal: Point,
    open: bool,
}

impl Rim<'_> {
    fn layer(
        &self,
        mesh: &mut Mesh,
        id: u64,
        [depth, scale]: [f64; 2],
    ) -> Result<Vec<u64>, String> {
        if scale <= 0. {
            return Err("rim scale must be positive".into());
        }
        let mut ring = vec![];
        for v in self.ids {
            let point = mesh.vertices[v];
            let delta = sub(point, self.center);
            let lateral = sub(delta, mul(self.normal, dot(delta, self.normal)));
            let target = add(
                point,
                sub(mul(lateral, scale - 1.), mul(self.normal, depth)),
            );
            ring.push(mesh.add_vertex(target)?);
        }
        mesh.objects.get_mut(&id).unwrap().vertices.extend(&ring);
        Ok(ring)
    }

    fn strip(
        &self,
        mesh: &mut Mesh,
        id: u64,
        profile: &[[f64; 2]],
        attached: bool,
    ) -> Result<Vec<u64>, String> {
        if profile.len() > 32 {
            return Err("use at most 32 rim stations".into());
        }
        let mut previous = if attached { self.ids.to_vec() } else { vec![] };
        for &station in profile {
            let next = self.layer(mesh, id, station)?;
            if !previous.is_empty() {
                for i in 0..previous.len() - usize::from(self.open) {
                    let j = (i + 1) % previous.len();
                    let face = mesh.add_face(vec![previous[i], previous[j], next[j], next[i]])?;
                    mesh.flat_faces.insert(face);
                }
            }
            previous = next;
        }
        Ok(previous)
    }

    fn floor(&self, mesh: &mut Mesh, id: u64, ring: &[u64]) -> Result<(), String> {
        let center = average(mesh, ring);
        let point = mesh.add_vertex(center)?;
        mesh.objects.get_mut(&id).unwrap().vertices.insert(point);
        for (i, &a) in ring.iter().enumerate() {
            let b = ring[(i + 1) % ring.len()];
            let normal = cross(
                sub(mesh.vertices[&a], center),
                sub(mesh.vertices[&b], center),
            );
            if dot(normal, self.normal) <= 0. {
                return Err("floor requires a star-shaped closed rim".into());
            }
            mesh.add_face(vec![a, b, point])?;
        }
        Ok(())
    }
}

fn average(mesh: &Mesh, ring: &[u64]) -> Point {
    let sum = ring.iter().fold([0.; 3], |p, v| add(p, mesh.vertices[v]));
    mul(sum, 1. / ring.len() as f64)
}

pub(super) fn build(
    mesh: &mut Mesh,
    spec: &Value,
    source: u64,
    outer: &[u64],
    normal: Point,
    open: bool,
) -> Result<Value, String> {
    let fit: Fit = serde_json::from_value(spec.clone()).map_err(|e| format!("invalid fit: {e}"))?;
    let (&insert, obj) = mesh.objects.last_key_value().ok_or("missing panel")?;
    let name = obj.name.clone();
    let front = obj.vertices.clone();
    if fit.thickness < 0. || fit.inset < 0. {
        return Err("use nonnegative thickness and inset".into());
    }
    if fit.trim.len() > 16 {
        return Err("use at most 16 trim strips".into());
    }
    if fit.floor && (open || fit.returns.is_empty()) {
        return Err("floor requires a closed return".into());
    }
    if fit
        .attach
        .iter()
        .any(|&id| id == source || id == insert || !mesh.objects.contains_key(&id))
    {
        return Err("attach only existing independent objects".into());
    }
    let mut thickness = Value::Null;
    if fit.thickness > 0. {
        // Native thicken grows outward. Offset the sheet first to keep the original silhouette.
        let offset = mul(normal, fit.inset + fit.thickness);
        for v in &front {
            mesh.vertices.insert(*v, sub(mesh.vertices[v], offset));
        }
        thickness = topology::edit(
            mesh,
            "thicken",
            &json!({"object":insert,"direction":normal,"thickness":fit.thickness}),
        )?;
        let caps: Vec<u64> = serde_json::from_value(thickness["cap_faces"].clone())
            .map_err(|_| "missing thickened caps")?;
        let back: Vec<u64> = mesh
            .faces
            .iter()
            .filter(|(_, f)| front.contains(&f[0]) && f.iter().all(|v| front.contains(v)))
            .map(|(&id, _)| id)
            .collect();
        for (old, new) in back.into_iter().zip(caps) {
            if let Some(values) = mesh.panel_normals.remove(&old) {
                mesh.panel_normals.insert(new, values);
            }
        }
    } else if fit.inset > 0. {
        for v in &front {
            mesh.vertices
                .insert(*v, sub(mesh.vertices[v], mul(normal, fit.inset)));
        }
    }
    let rim = Rim {
        ids: outer,
        normal,
        open,
        center: average(mesh, outer),
    };
    let last = rim.strip(mesh, source, &fit.returns, true)?;
    if fit.floor {
        rim.floor(mesh, source, &last)?;
    }
    let mut trims = vec![];
    for trim in fit.trim {
        if trim.profile.len() < 2 {
            return Err("trim needs at least two stations".into());
        }
        let id = objects::destination_object(mesh, &json!({"name":trim.name,"origin":rim.center}))?;
        rim.strip(mesh, id, &trim.profile, false)?;
        trims.push(id);
    }
    let mut group = Value::Null;
    if !fit.attach.is_empty() {
        let mut members = fit.attach;
        members.insert(insert);
        group = collections::edit(
            mesh,
            "collection_create",
            &json!({"objects":members,"name":name}),
        )?;
    }
    topology::validate_topology(mesh)?;
    Ok(json!({"insert":insert,"thicken":thickness,"trim":trims,"group":group,"return_edge":last}))
}
