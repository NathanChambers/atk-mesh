use super::*;
use crate::{edge_flow, patches, surface_intent};

struct Support {
    center: Point,
    radii: [f64; 2],
    rise: f64,
}

fn measure(
    mesh: &Mesh,
    faces: &BTreeSet<u64>,
    patch: &Patch,
    sheet: &Sheet,
) -> Result<Support, String> {
    let normal = unit(patch.normal);
    let right = unit(cross(patch.up, normal));
    let frame = Frame {
        normal,
        right,
        up: cross(normal, right),
    };
    let mut surface = Vec::new();
    for tri in diagnostics::triangles(mesh, faces)? {
        let uv = tri.points.map(|p| frame.project(p));
        let det = area(uv[0], uv[1], uv[2]);
        if det <= 0. {
            return Err("sheet needs an outward disk. Check normal and selected faces".into());
        }
        surface.push((uv, tri.points.map(|p| dot(p, normal)), det));
    }
    let host = Host {
        frame: &frame,
        surface,
        paths: &[],
        fields: &[],
    };
    let guide = mesh
        .form_guides
        .get(&sheet.outline)
        .ok_or("unknown sheet outline")?;
    let mut low = [f64::INFINITY; 2];
    let mut high = [f64::NEG_INFINITY; 2];
    let mut rise = 0.0_f64;
    for &p in &guide.points {
        let uv = frame.project(p);
        for k in 0..2 {
            low[k] = low[k].min(uv[k]);
            high[k] = high[k].max(uv[k]);
        }
        rise = rise.max(dot(p, normal) - host.depth(uv)?);
    }
    let radii = std::array::from_fn(|k| 0.6 * (high[k] - low[k]));
    if radii.iter().any(|&x| x <= 0.) {
        return Err("outline needs width and height in the patch frame".into());
    }
    let uv = [(low[0] + high[0]) * 0.5, (low[1] + high[1]) * 0.5, 0.];
    let center = frame.lift(uv, host.depth(uv)?);
    Ok(Support {
        center,
        radii,
        rise,
    })
}

#[derive(Default)]
struct Search {
    trials: Vec<Value>,
    best: Option<(f64, Value)>,
}

impl Search {
    fn test(&mut self, mesh: &Mesh, request: &Value) -> Result<bool, String> {
        let mut candidate = mesh.clone();
        let ridge = &request["ridge_patch"];
        let mut trial = json!({"spacing":ridge["spacing"],"fairing":ridge["fairing"],"columns":ridge["sheet"]["columns"],"corner":ridge["sheet"]["corner"],"thickness_scale":ridge["sheet"]["thickness_scale"],"fields":ridge["fields"]});
        let result = match edge_flow::route(&mut candidate, request) {
            Ok(result) => result,
            Err(e) => {
                if ![
                    "sheet quad",
                    "subdivision check failed",
                    "ridge validation failed",
                    "rear skin",
                    "sheet leaves",
                    "requested rear clearance",
                    "cannot triangulate",
                ]
                .iter()
                .any(|prefix| e.starts_with(prefix))
                {
                    return Err(e);
                }
                if e.starts_with("subdivision check failed") && ridge.get("fairing").is_none() {
                    trial["error"] = json!(e);
                    self.trials.push(trial);
                    let mut softened = request.clone();
                    softened["ridge_patch"]["fairing"] = json!(1);
                    return self.test(mesh, &softened);
                }
                trial["error"] = json!(e);
                self.trials.push(trial);
                return Ok(false);
            }
        };
        let query = json!({"command":"inspect_topology","object":request["object"],"faces":result["created_faces"]});
        let quality = surface_intent::query(&candidate, &query, 0)?;
        let cost = surface_intent::score(&quality);
        trial["score"] = json!(cost);
        trial["aspect_p95"] = quality["aspect_p95"].clone();
        self.trials.push(trial);
        if self.best.as_ref().is_none_or(|(score, _)| cost < *score) {
            self.best = Some((cost, request.clone()));
        }
        Ok(true)
    }
}

pub(crate) fn fit_sheet(mesh: &mut Mesh, r: &Value) -> Result<Value, String> {
    if r["command"] != "preview_patch" {
        return Err("fit_sheet is a preview_patch option".into());
    }
    let (_, faces, boundary) = patches::source(mesh, r)?;
    if faces.len() > 4096 {
        return Err("reduce the selected disk".into());
    }
    let patch: Patch = serde_json::from_value(r["ridge_patch"].clone())
        .map_err(|e| format!("ridge_patch: {e}"))?;
    let sheet = patch
        .sheet
        .as_ref()
        .ok_or("fit_sheet requires ridge_patch.sheet")?;
    let mut input = r.clone();
    input.as_object_mut().unwrap().remove("fit_sheet");
    let mut search = Search::default();
    if !search.test(mesh, &input)? {
        let support = measure(mesh, &faces, &patch, sheet)?;
        let mut last = String::new();
        let width = support.radii[0].min(support.radii[1]);
        let can_add = patch.fields.len() + patch.guide_fields.len() < 32;
        // Try the authored section before allowing a thinner return.
        'fit: for scale in [1., 0.88, 0.76] {
            for (factor, spacing) in [
                (0., 0.055),
                (0.75, 0.055),
                (0.9, 0.055),
                (1.1, 0.055),
                (0.75, 0.075),
                (1., 0.04),
                (1.3, 0.065),
                (0.5, 0.055),
                (0., 0.04),
            ] {
                let mut plan = input.clone();
                let ridge = &mut plan["ridge_patch"];
                ridge["spacing"] = json!(width * spacing);
                if scale < 1. {
                    ridge["sheet"]["thickness_scale"] =
                        json!((sheet.thickness_scale.unwrap_or(1.) * scale).max(0.7));
                }
                if factor > 0. && can_add && support.rise > 0. {
                    if ridge.get("fields").is_none() {
                        ridge["fields"] = json!([]);
                    }
                    let field = json!({"center":support.center,"radii":support.radii,"depth":support.rise*factor});
                    ridge["fields"].as_array_mut().unwrap().push(field);
                }
                if search.test(mesh, &plan)? {
                    break 'fit;
                }
                last = search.trials.last().unwrap()["error"]
                    .as_str()
                    .unwrap_or_default()
                    .to_owned();
            }
        }
        if search.best.is_none() {
            return Err(format!(
                "No valid sheet in {} trials. Check outline clearance and taper release gradually near its ends. Initial error: {}. Last: {last}",
                search.trials.len(),
                search.trials[0]["error"]
            ));
        }
    }
    let fitted = search.best.as_ref().unwrap().1.clone();
    let n = boundary.len();
    for (columns, corner) in [
        (sheet.columns + 1, sheet.corner),
        (sheet.columns - 1, sheet.corner),
        (n / 4, sheet.corner),
        (sheet.columns, (sheet.corner + 1) % n),
        (sheet.columns, (sheet.corner + n - 1) % n),
    ] {
        if !(2..=n / 2 - 2).contains(&columns) {
            continue;
        }
        if columns == sheet.columns && corner == sheet.corner {
            continue;
        }
        let mut plan = fitted.clone();
        plan["ridge_patch"]["sheet"]["columns"] = json!(columns);
        plan["ridge_patch"]["sheet"]["corner"] = json!(corner);
        search.test(mesh, &plan)?;
    }
    let (score, chosen) = search.best.unwrap();
    let mut result = edge_flow::route(mesh, &chosen)?;
    result["fit"] = json!({"score":score,"trials":search.trials,"changed":chosen!=input,"correction":chosen["ridge_patch"]});
    Ok(result)
}
