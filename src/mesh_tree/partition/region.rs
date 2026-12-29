use super::*;
use std::fs;
use std::path::Path;

// Repartition only the patches containing changed faces. The surrounding
// patches keep their faces but may gain a new neighbour or vertex owner.
pub(super) struct Region {
    pub faces: BTreeMap<u64, usize>,
    pub rewrite: BTreeSet<usize>,
    pub rows: BTreeMap<usize, String>,
    pub routes: BTreeMap<u64, Vec<usize>>,
    pub dirty: usize,
}

impl Region {
    pub fn plan(
        base: &Path,
        before: &Mesh,
        mesh: &Mesh,
        faces: &[Polygon],
    ) -> Result<Option<Self>> {
        if base.join("loose").exists() {
            return Ok(None);
        }
        let mut changed = BTreeSet::new();
        let mut added = BTreeSet::new();
        let mut probes = BTreeSet::new();
        for &(id, ring) in faces {
            match before.faces.get(&id) {
                Some(old) if old == ring => {}
                Some(old) => {
                    changed.insert(id);
                    probes.insert(old[0]);
                }
                None => {
                    added.insert(id);
                }
            }
        }
        if changed.is_empty() && !added.is_empty() {
            return Ok(None);
        }
        let mut rows = BTreeMap::new();
        let index = fs::read_to_string(base.join("patches.tsv"))?;
        for line in index.lines().skip(1) {
            let (id, _) = line.split_once('\t').ok_or("invalid patch index")?;
            rows.insert(id.parse::<usize>()?, line.to_owned());
        }
        let mut region = Self {
            faces: BTreeMap::new(),
            rewrite: BTreeSet::new(),
            rows,
            routes: BTreeMap::new(),
            dirty: 0,
        };
        if changed.is_empty() {
            return Ok(Some(region));
        }

        let text = fs::read_to_string(base.join("routes.tsv"))?;
        for line in text.lines().skip(1) {
            let mut fields = line.split('\t');
            let first = fields
                .next()
                .ok_or("missing first vertex")?
                .parse::<u64>()?;
            let last = fields.next().ok_or("missing last vertex")?.parse::<u64>()?;
            let ids = fields
                .next()
                .ok_or("missing routes")?
                .split_whitespace()
                .map(str::parse::<usize>)
                .collect::<std::result::Result<Vec<_>, _>>()?;
            if last < first || last - first >= before.vertices.len() as u64 {
                return Err("invalid vertex range".into());
            }
            for v in first..=last {
                region.routes.insert(v, ids.clone());
            }
        }
        let candidates = region.incident(&probes)?;
        let mut original = BTreeMap::new();
        let mut dirty = BTreeSet::new();
        for patch in candidates {
            let ids = members(base, patch)?;
            if !ids.is_disjoint(&changed) {
                dirty.insert(patch);
            }
            original.insert(patch, ids);
        }
        let mut vertices = BTreeSet::new();
        let mut core = added;
        for patch in &dirty {
            for id in &original[patch] {
                let ring = before.faces.get(id).ok_or("unknown source face")?;
                vertices.extend(ring);
                core.insert(*id);
            }
        }
        if !changed.is_subset(&core) {
            return Err("incomplete patch routes".into());
        }
        region.dirty = dirty.len();
        region.rewrite = region.incident(&vertices)?;
        let mut available = dirty.iter().copied();
        let mut next = region.rows.keys().next_back().copied().unwrap_or_default() + 1;
        let local: Vec<_> = core.iter().map(|&id| (id, &mesh.faces[&id])).collect();
        let owners = partition(&local, &incidence(&local));
        let mut remap = BTreeMap::new();
        for ((face, _), group) in local.into_iter().zip(owners) {
            let patch = *remap.entry(group).or_insert_with(|| {
                available.next().unwrap_or_else(|| {
                    let fresh = next;
                    next += 1;
                    fresh
                })
            });
            region.faces.insert(face, patch);
            region.rewrite.insert(patch);
        }
        // Keep exterior face IDs solely for the incidence calculation.
        for &patch in &region.rewrite {
            if !region.rows.contains_key(&patch) {
                continue;
            }
            if !dirty.contains(&patch) {
                let ids = match original.remove(&patch) {
                    Some(ids) => ids,
                    None => members(base, patch)?,
                };
                for id in ids {
                    region.faces.insert(id, patch);
                }
            }
            let path = base.join(format!("patches/{patch:06}/boundary.tsv"));
            if !path.try_exists()? {
                continue;
            }
            for row in fs::read_to_string(path)?.lines().skip(1) {
                let mut fields = row.split('\t').skip(3);
                let other = fields.next().ok_or("missing neighbour")?.parse()?;
                if !region.rewrite.contains(&other) {
                    let face = fields.next().ok_or("missing adjacent face")?.parse()?;
                    region.faces.insert(face, other);
                }
            }
        }
        region.rows.retain(|id, _| !region.rewrite.contains(id));
        for ids in region.routes.values_mut() {
            ids.retain(|id| !region.rewrite.contains(id));
        }
        Ok(Some(region))
    }

    fn incident(&self, vertices: &BTreeSet<u64>) -> Result<BTreeSet<usize>> {
        let mut patches = BTreeSet::new();
        for id in vertices {
            let routes = self.routes.get(id).ok_or("missing vertex route")?;
            patches.extend(routes);
        }
        Ok(patches)
    }
}

fn members(base: &Path, patch: usize) -> Result<BTreeSet<u64>> {
    let text = fs::read_to_string(base.join(format!("patches/{patch:06}/faces.tsv")))?;
    let mut ids = BTreeSet::new();
    for line in text.lines().skip(1) {
        let (id, _) = line.split_once('\t').ok_or("invalid face row")?;
        ids.insert(id.parse()?);
    }
    Ok(ids)
}
