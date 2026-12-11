use crate::Mesh;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

pub(super) struct Lasso {
    polygon: Vec<[f64; 2]>,
    scope: Option<BTreeSet<u64>>,
    min_coverage: f64,
    min_pixels: usize,
}

impl Lasso {
    pub(super) fn parse(
        mesh: &Mesh,
        request: &Value,
        width: usize,
        height: usize,
    ) -> Result<Self, String> {
        let polygon: Vec<[f64; 2]> = serde_json::from_value(request["polygon"].clone())
            .map_err(|_| "polygon must contain ordered [x,y] capture pixels")?;
        if !(3..=128).contains(&polygon.len()) {
            return Err("polygon must contain 3 to 128 points".into());
        }
        if polygon.iter().any(|&[x, y]| {
            !(0.0..=width as f64).contains(&x) || !(0.0..=height as f64).contains(&y)
        }) {
            return Err("polygon points must be inside the saved image".into());
        }
        let min_coverage = request.get("min_coverage").map_or(Ok(0.5), |v| {
            v.as_f64()
                .filter(|value| *value > 0.0 && *value <= 1.0)
                .ok_or("min_coverage must be in (0,1]")
        })?;
        let min_pixels = request.get("min_pixels").map_or(Ok(1), |v| {
            v.as_u64()
                .filter(|value| *value > 0 && *value <= (width * height) as u64)
                .map(|value| value as usize)
                .ok_or("min_pixels must be positive and no larger than the image")
        })?;
        let scope = request
            .get("object")
            .map(|v| {
                let id = v.as_u64().ok_or("object must be an ID")?;
                let object = mesh.objects.get(&id).ok_or("unknown object")?;
                Ok::<_, &str>(object.vertices.clone())
            })
            .transpose()?;
        Ok(Self {
            polygon,
            scope,
            min_coverage,
            min_pixels,
        })
    }

    pub(super) fn measure(
        &self,
        mesh: &Mesh,
        width: usize,
        pixels: &[u64],
    ) -> (BTreeSet<u64>, Value) {
        let scoped = |id: u64| {
            id != 0
                && self
                    .scope
                    .as_ref()
                    .is_none_or(|vs| vs.contains(&mesh.faces[&id][0]))
        };
        let mut totals = BTreeMap::<u64, usize>::new();
        let mut hits = BTreeMap::<u64, usize>::new();
        let mut mask_pixels = 0;
        let mut crossings = Vec::with_capacity(self.polygon.len());
        for (row, scanline) in pixels.chunks_exact(width).enumerate() {
            for &id in scanline {
                if scoped(id) {
                    *totals.entry(id).or_default() += 1;
                }
            }
            crossings.clear();
            let y = row as f64 + 0.5;
            for (&a, &b) in self.polygon.iter().zip(self.polygon.iter().cycle().skip(1)) {
                if (a[1] > y) != (b[1] > y) {
                    crossings.push(a[0] + (b[0] - a[0]) * (y - a[1]) / (b[1] - a[1]));
                }
            }
            crossings.sort_by(f64::total_cmp);
            for pair in crossings.chunks_exact(2) {
                let start = (pair[0] - 0.5).ceil().clamp(0.0, width as f64) as usize;
                let end = (pair[1] - 0.5).ceil().clamp(0.0, width as f64) as usize;
                mask_pixels += end - start;
                for &id in &scanline[start..end] {
                    if scoped(id) {
                        *hits.entry(id).or_default() += 1;
                    }
                }
            }
        }
        let mut selected = BTreeSet::new();
        let coverage = hits.into_iter().map(|(face,inside)| {
            let visible = totals[&face];
            let fraction = inside as f64 / visible as f64;
            let include = inside >= self.min_pixels && fraction >= self.min_coverage;
            if include { selected.insert(face); }
            json!({"face":face,"inside_pixels":inside,"visible_pixels":visible,"fraction":fraction,"selected":include})
        }).collect::<Vec<_>>();
        let output = json!({"polygon":self.polygon,"faces":selected,"coverage":coverage,"mask_pixels":mask_pixels,"min_coverage":self.min_coverage,"min_pixels":self.min_pixels});
        (selected, output)
    }

    pub(super) fn polygon(&self) -> &[[f64; 2]] {
        &self.polygon
    }
}
