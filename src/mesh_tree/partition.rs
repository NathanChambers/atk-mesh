use super::{PAGE, Result, Tree};
use crate::Mesh;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

mod region;

type Polygon<'a> = (u64, &'a Vec<u64>);
type Edge = (u64, u64);

fn edges(points: &[u64]) -> impl Iterator<Item = Edge> + '_ {
    points
        .iter()
        .zip(points.iter().cycle().skip(1))
        .map(|(&a, &b)| (a.min(b), a.max(b)))
}

// Graph distance keeps folded surfaces separate. Coordinate edits cannot change membership.
fn partition(faces: &[Polygon], incidence: &BTreeMap<Edge, Vec<usize>>) -> Vec<usize> {
    let mut owners = vec![usize::MAX; faces.len()];
    let mut sizes = Vec::new();
    for seed in 0..faces.len() {
        if owners[seed] != usize::MAX {
            continue;
        }

        let patch = sizes.len();
        let mut pending = VecDeque::from([seed]);
        let mut members = vec![seed];
        owners[seed] = patch;
        while let Some(face) = pending.pop_front() {
            if members.len() >= PAGE {
                break;
            }

            for edge in edges(faces[face].1) {
                for &next in &incidence[&edge] {
                    if members.len() >= PAGE {
                        break;
                    }

                    if owners[next] == usize::MAX {
                        owners[next] = patch;
                        members.push(next);
                        pending.push_back(next);
                    }
                }
            }
        }

        // Absorb small tails through the longest shared border.
        let mut contacts = BTreeMap::new();
        if members.len() < PAGE / 2 {
            for &face in &members {
                for edge in edges(faces[face].1) {
                    for &next in &incidence[&edge] {
                        let other = owners[next];
                        if other < patch && sizes[other] + members.len() <= PAGE + PAGE / 4 {
                            *contacts.entry(other).or_insert(0usize) += 1;
                        }
                    }
                }
            }
        }
        if let Some((target, _)) = contacts.into_iter().max_by_key(|&(_, count)| count) {
            sizes[target] += members.len();
            for face in members {
                owners[face] = target;
            }
        } else {
            sizes.push(members.len());
        }
    }
    owners
}

fn incidence(faces: &[Polygon]) -> BTreeMap<Edge, Vec<usize>> {
    let mut incidence = BTreeMap::new();
    for (i, (_, points)) in faces.iter().enumerate() {
        for edge in edges(points) {
            incidence.entry(edge).or_insert_with(Vec::new).push(i);
        }
    }
    incidence
}

impl Tree<'_> {
    pub(super) fn patches(
        &mut self,
        dir: &str,
        mesh: &Mesh,
        vertices: &BTreeSet<u64>,
        faces: &[Polygon],
    ) -> Result<Vec<(String, Vec<u64>)>> {
        let mut region = None;
        if let (Some(before), Some(previous)) = (self.before, self.previous) {
            let base = previous.join(dir);
            let referenced: BTreeSet<u64> = faces
                .iter()
                .flat_map(|(_, ring)| ring.iter().copied())
                .collect();
            if &referenced == vertices {
                region = region::Region::plan(&base, before, mesh, faces)?;
            }
            if let Some(plan) = &region {
                *self.writes.patches_processed.get_or_insert(0) += plan.rewrite.len();
                *self.writes.patches_repartitioned.get_or_insert(0) += plan.dirty;
                for id in plan.rows.keys() {
                    let folder = base.join(format!("patches/{id:06}"));
                    let mut files = BTreeSet::new();
                    super::collect(&folder, &mut files)?;
                    for file in files {
                        self.reuse(&file)?;
                    }
                }
                if plan.dirty == 0 {
                    self.reuse(&base.join("routes.tsv"))?;
                    self.reuse(&base.join("patches.tsv"))?;
                    return Ok(Vec::new());
                }
            }
        }

        let subset;
        let mut rows = BTreeMap::new();
        let mut routes = BTreeMap::<u64, Vec<usize>>::new();
        let mut rewrite = None;
        let mut assigned = Vec::new();
        let faces = if let Some(plan) = region {
            rows = plan.rows;
            routes = plan.routes;
            rewrite = Some(plan.rewrite);
            assigned.extend(plan.faces.values().copied());
            subset = plan
                .faces
                .keys()
                .map(|&id| (id, &mesh.faces[&id]))
                .collect::<Vec<_>>();
            &subset[..]
        } else {
            faces
        };
        let incidence = incidence(faces);
        let owners = if rewrite.is_some() {
            assigned
        } else {
            partition(faces, &incidence)
        };
        let mut groups = BTreeMap::new();
        let mut vertex_owner = BTreeMap::new();
        for (i, &patch) in owners.iter().enumerate() {
            if rewrite.as_ref().is_some_and(|ids| !ids.contains(&patch)) {
                continue;
            }
            groups.entry(patch).or_insert_with(Vec::new).push(i);
            for &vertex in faces[i].1 {
                let existing = routes
                    .get(&vertex)
                    .and_then(|ids| ids.first())
                    .copied()
                    .unwrap_or(patch);
                let owner = vertex_owner.entry(vertex).or_insert(existing);
                *owner = patch.min(*owner);
            }
        }

        let mut index = String::from(
            "patch\towned\tshared\tfaces\tmin_x\tmin_y\tmin_z\tmax_x\tmax_y\tmax_z\tneighbors\n",
        );
        let mut pages = Vec::new();

        for (patch, group) in groups {
            let path = format!("{dir}/patches/{patch:06}");
            let mut neighbors = BTreeSet::new();
            let mut local = BTreeSet::new();
            let mut polygons = String::from("id\tvertices\n");
            let mut boundary = String::from("a\tb\tface\tneighbor\tadjacent_face\n");
            for &i in &group {
                let (face, points) = faces[i];
                local.extend(points.iter().copied());
                let ids: Vec<_> = points.iter().map(u64::to_string).collect();
                polygons.push_str(&format!("{face}\t{}\n", ids.join(" ")));
                for (a, b) in edges(points) {
                    for &next in &incidence[&(a, b)] {
                        let other = owners[next];
                        if other != patch {
                            neighbors.insert(other);
                            boundary.push_str(&format!(
                                "{a}\t{b}\t{face}\t{other:06}\t{}\n",
                                faces[next].0
                            ));
                        }
                    }
                }
            }
            self.read_only(&format!("{path}/faces.tsv"), polygons)?;
            if !neighbors.is_empty() {
                self.read_only(&format!("{path}/boundary.tsv"), boundary)?;
            }

            let mut min = [f64::INFINITY; 3];
            let mut max = [f64::NEG_INFINITY; 3];
            let mut owned = Vec::new();
            let mut shared = String::from("id\tx\ty\tz\towner\n");
            for &vertex in &local {
                if self.indexed {
                    routes.entry(vertex).or_default().push(patch);
                }
                let point = mesh.vertices[&vertex];
                for axis in 0..3 {
                    min[axis] = min[axis].min(point[axis]);
                    max[axis] = max[axis].max(point[axis]);
                }
                let owner = vertex_owner[&vertex];
                if owner == patch {
                    owned.push(vertex);
                } else {
                    let [x, y, z] = point;
                    shared.push_str(&format!("{vertex}\t{x}\t{y}\t{z}\t{owner:06}\n"));
                }
            }

            let borrowed = local.len() - owned.len();
            if borrowed > 0 {
                self.read_only(&format!("{path}/shared.tsv"), shared)?;
            }
            let links: Vec<_> = neighbors.iter().map(|n| format!("{n:06}")).collect();
            rows.insert(
                patch,
                format!(
                    "{patch:06}\t{}\t{borrowed}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
                    owned.len(),
                    group.len(),
                    min[0],
                    min[1],
                    min[2],
                    max[0],
                    max[1],
                    max[2],
                    links.join(" ")
                ),
            );
            pages.push((format!("{path}/vertices"), owned));
        }

        for row in rows.values() {
            index.push_str(row.trim_end_matches('\n'));
            index.push('\n');
        }
        self.read_only(&format!("{dir}/patches.tsv"), index)?;
        for ids in routes.values_mut() {
            ids.sort_unstable();
        }
        if self.indexed {
            let mut rows = String::from("first\tlast\tpatches\n");
            let mut entries = routes.into_iter().peekable();
            while let Some((first, patches)) = entries.next() {
                let mut last = first;
                while let Some((next, _)) =
                    entries.next_if(|(id, ids)| last.checked_add(1) == Some(*id) && ids == &patches)
                {
                    last = next;
                }
                let ids: Vec<_> = patches.iter().map(usize::to_string).collect();
                rows.push_str(&format!("{first}\t{last}\t{}\n", ids.join(" ")));
            }
            self.write(&format!("{dir}/routes.tsv"), rows.as_bytes())?;
        }
        if rewrite.is_some() {
            return Ok(pages);
        }
        let loose: Vec<_> = vertices
            .iter()
            .filter(|v| !vertex_owner.contains_key(*v))
            .copied()
            .collect();
        for (page, ids) in loose.chunks(PAGE).enumerate() {
            pages.push((format!("{dir}/loose/{page:06}"), ids.to_vec()));
        }
        Ok(pages)
    }
}
