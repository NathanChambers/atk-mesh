use crate::{
    Mesh, appearance_tools, base64,
    command_catalog::tool,
    diagnostics,
    uv::{self, Texture},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    f64::consts::TAU,
};

pub(super) fn schema() -> Value {
    tool(
        "bake_materials",
        "Bake reusable seamless PBR maps and assign explicit object or face scopes together. Set tile for box projection in scene units, omit to retain existing UVs. Later layers override earlier ones. clear_tint removes vertex colour on fully covered vertices.",
        json!({
        "type":"object","properties":{"revision":{"type":"integer"},"replace":{"type":"boolean"},"clear_tint":{"type":"boolean"},"layers":{"type":"array","items":{"type":"object","properties":{
        "name":{"type":"string"},"objects":{"type":"array","items":{"type":"integer"}},"faces":{"type":"array","items":{"type":"integer"}},"pattern":{"enum":["plain","weave","camo","grain","hair","skin","brushed"]},"color":{"type":"array","items":{"type":"number"}},"palette":{"type":"array","items":{"type":"array","items":{"type":"number"}}},"roughness":{"type":"number"},"metallic":{"type":"number"},"relief":{"type":"number"},"tile":{"type":"number"},"size":{"type":"integer"},"seed":{"type":"integer"}
    },"required":["name","color","pattern","roughness"]}}},"required":["layers"]}),
    )
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Pattern {
    Plain,
    Weave,
    Camo,
    Grain,
    Hair,
    Skin,
    Brushed,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Layer {
    name: String,
    pattern: Pattern,
    objects: Option<Vec<u64>>,
    faces: Option<Vec<u64>>,
    color: [f64; 3],
    #[serde(default)]
    palette: Vec<[f64; 3]>,
    roughness: f64,
    #[serde(default)]
    metallic: f64,
    relief: Option<f64>,
    tile: Option<f64>,
    size: Option<usize>,
    #[serde(default)]
    seed: u32,
}

// Periodic value noise keeps repeats continuous at the tile edges.
fn noise(u: f64, v: f64, n: i32, seed: u32) -> f64 {
    let x = u * n as f64;
    let y = v * n as f64;
    let hash = |dx: i32, dy: i32| {
        let a = (x.floor() as i32 + dx).rem_euclid(n) as u32;
        let b = (y.floor() as i32 + dy).rem_euclid(n) as u32;
        let mut h = a.wrapping_mul(0x9e3779b9) ^ b.wrapping_mul(0x85ebca77) ^ seed;
        h = (h ^ (h >> 16)).wrapping_mul(0x7feb352d);
        h = (h ^ (h >> 15)).wrapping_mul(0x846ca68b);
        (h ^ (h >> 16)) as f64 / u32::MAX as f64
    };
    let smooth = |t: f64| t * t * (3. - 2. * t);
    let a = smooth(x.fract());
    let b = smooth(y.fract());
    (hash(0, 0) * (1. - a) + hash(1, 0) * a) * (1. - b)
        + (hash(0, 1) * (1. - a) + hash(1, 1) * a) * b
}

impl Layer {
    fn bake(&self) -> Result<Texture, String> {
        let size = self.size.unwrap_or(128);
        if !(16..=1024).contains(&size) {
            return Err("size must be 16..1024".into());
        }
        let relief = self.relief.unwrap_or(0.25);
        let channels = [self.roughness, self.metallic, relief];
        if self
            .palette
            .iter()
            .flatten()
            .chain(&self.color)
            .chain(&channels)
            .any(|v| !(0.0..=1.0).contains(v))
        {
            return Err("colour, roughness, metallic and relief must be in 0..1".into());
        }
        if matches!(self.pattern, Pattern::Camo) && self.palette.is_empty() {
            return Err("camo needs a palette".into());
        }
        let mut albedo = Vec::new();
        let mut rough = Vec::new();
        let mut height = Vec::new();
        let mut normals = Vec::new();
        let byte = |v: f64| (v.clamp(0., 1.) * 255.).round() as u8;
        for y in 0..size {
            for x in 0..size {
                let u = (x as f64 + 0.5) / size as f64;
                let v = (y as f64 + 0.5) / size as f64;
                let f = |n| noise(u, v, n, self.seed);
                let grain = f(size as i32) - 0.5;
                let wave = TAU * (size / 5) as f64;
                let weave = (u * wave).sin() * (v * wave).cos();
                let mut color = self.color;
                let h = match self.pattern {
                    Pattern::Plain => 0.,
                    Pattern::Camo | Pattern::Weave => {
                        if matches!(self.pattern, Pattern::Camo) {
                            let field = 0.42 * f(5) + 0.27 * f(11) + 0.19 * f(23) + 0.12 * f(57);
                            let band = ((field - 0.265) * 2.15).clamp(0., 0.99999);
                            let i = (band * (self.palette.len() + 1) as f64) as usize;
                            if i > 0 {
                                color = self.palette[i - 1]
                            }
                        }
                        weave * 0.66 + grain * 0.37
                    }
                    Pattern::Grain => f(35) + grain * 0.6 - 0.5,
                    Pattern::Skin => grain * 0.54 + (f(16) - 0.5) * 0.23,
                    Pattern::Hair => ((u + 0.025 * f(4)) * wave).sin() * 0.6 + grain * 0.55,
                    Pattern::Brushed => {
                        noise(u, v, 95, self.seed) * 0.25 + 0.375 + 0.25 * (wave * v).sin() - 0.5
                    }
                };
                let variation = if matches!(self.pattern, Pattern::Plain) {
                    0.
                } else {
                    (f(8) - 0.5) * 0.11 + h * 0.14
                };
                albedo.extend(color.map(|c| byte(c * (1. + variation))));
                albedo.push(255);
                rough.extend([byte(self.roughness + variation * 0.45); 3]);
                rough.push(255);
                height.push(h);
            }
        }
        for y in 0..size {
            for x in 0..size {
                let at = |x: usize, y: usize| height[(y % size) * size + x % size];
                let dx = at(x + 1, y) - at(x + size - 1, y);
                let dy = at(x, y + 1) - at(x, y + size - 1);
                let normal = crate::normals::unit([-dx * relief, dy * relief, 1.]);
                normals.extend(normal.map(|v| byte(v * 0.5 + 0.5)));
                normals.push(255);
            }
        }
        let metal = byte(self.metallic);
        let maps = BTreeMap::from([
            ("roughness".into(), base64::encode(&rough)),
            ("normal".into(), base64::encode(&normals)),
            (
                "metallic".into(),
                base64::encode(&[metal, metal, metal, 255].repeat(size * size)),
            ),
        ]);
        Ok(Texture {
            width: size,
            height: size,
            filter: Some(uv::Filter::Linear),
            double_sided: true,
            rgba_base64: base64::encode(&albedo),
            maps,
            paint: None,
            opacity: None,
            alpha_cutoff: None,
        })
    }
}

pub(super) fn bake(mesh: &mut Mesh, r: &Value) -> Result<Value, String> {
    let layers: Vec<Layer> =
        serde_json::from_value(r["layers"].clone()).map_err(|e| e.to_string())?;
    if !(1..=64).contains(&layers.len()) {
        return Err("expected 1..64 material layers".into());
    }
    let mut names = BTreeSet::new();
    let mut covered = BTreeSet::new();
    let mut pixels = 0usize;
    for layer in layers {
        if !names.insert(layer.name.clone()) {
            return Err("duplicate material name".into());
        }
        if layer.objects.is_none() && layer.faces.is_none() {
            return Err("specify objects or faces".into());
        }
        let mut scope = json!({});
        if let Some(ids) = &layer.objects {
            scope["objects"] = json!(ids);
        }
        if let Some(ids) = &layer.faces {
            scope["faces"] = json!(ids);
        }
        let faces = diagnostics::faces(mesh, &scope)?;
        if faces.is_empty() {
            return Err(format!("empty material scope: {}", layer.name));
        }
        if mesh.textures.contains_key(&layer.name) {
            if r["replace"] != true {
                return Err(format!(
                    "{} already exists; use replace to rebake",
                    layer.name
                ));
            }
            if mesh
                .face_textures
                .iter()
                .any(|(id, n)| n == &layer.name && !faces.contains(id))
            {
                return Err("cannot replace shared material outside scope".into());
            }
        }
        if let Some(tile) = layer.tile {
            if tile <= 0. {
                return Err("tile length must be positive".into());
            }
            appearance_tools::edit(
                mesh,
                "uv_project",
                &json!({"faces":faces,"mode":"box","bounds":[[0.,0.,0.],[tile,tile,tile]]}),
            )?;
        } else if faces.iter().any(|id| !uv::complete(mesh, *id)) {
            return Err("missing UVs; supply tile length or unwrap first".into());
        }
        let texture = layer.bake()?;
        pixels += texture.width * texture.height;
        if pixels > 2097152 {
            return Err("material batch exceeds two million texels".into());
        }
        for id in faces {
            mesh.face_textures.insert(id, layer.name.clone());
            covered.insert(id);
        }
        mesh.textures.insert(layer.name, texture);
    }
    let before = mesh.vertex_colors.len();
    if r["clear_tint"] == true {
        let mut vertices: BTreeSet<_> = covered
            .iter()
            .flat_map(|f| mesh.faces[f].iter().copied())
            .collect();
        for (f, vs) in &mesh.faces {
            if !covered.contains(f) {
                for v in vs {
                    vertices.remove(v);
                }
            }
        }
        mesh.vertex_colors.retain(|id, _| !vertices.contains(id));
    }
    Ok(
        json!({"materials":names,"texels":pixels,"faces":covered.len(),"removed_tints":before-mesh.vertex_colors.len()}),
    )
}
