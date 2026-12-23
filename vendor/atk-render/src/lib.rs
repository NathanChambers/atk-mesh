//! Shared, data-only surface compiler. No project-supplied source reaches the GPU.
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::BTreeMap, fs, path::Path};

type Result<T> = std::result::Result<T, String>;
type Table<T> = BTreeMap<String, T>;

#[derive(Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields, default)]
pub struct Library {
    pub revision: u64,
    pub shaders: Table<Graph>,
    pub instances: Table<Instance>,
    pub styles: Table<Style>,
    pub active: Option<String>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Style {
    pub default: String,
    #[serde(default)]
    pub bindings: Table<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub passes: Vec<ScreenPass>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ScreenPass {
    pub name: String,
    pub radius: u8,
    pub graph: Graph,
}

impl ScreenPass {
    fn fragment(&self) -> Result<String> {
        if !valid(&self.name) || !(1..=8).contains(&self.radius) {
            return Err("Pass requires a valid name and radius in 1..8".into());
        }
        let body = self.graph.compile_with(
            &Table::new(),
            &[
                "base",
                "original",
                "normal",
                "screen",
                "uv",
                "coverage",
                "depth",
                "objectId",
                "materialId",
                "depthEdge",
                "normalEdge",
                "objectEdge",
                "materialEdge",
                "silhouette",
                "blur",
            ],
        )?;
        Ok(include_str!("compose.frag")
            .replace("PASS_RADIUS", &self.radius.to_string())
            .replace("GRAPH_BODY", &body))
    }
}

impl Style {
    pub fn pipeline(&self) -> Result<Vec<Value>> {
        if self.passes.len() > 8 {
            return Err("At most eight screen passes per style".into());
        }
        let mut names = std::collections::BTreeSet::new();
        self.passes
            .iter()
            .map(|pass| {
                if !names.insert(&pass.name) {
                    return Err("Duplicate screen pass name".into());
                }
                Ok(json!({"name":pass.name,"fragment":pass.fragment()?}))
            })
            .collect()
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Instance {
    pub shader: String,
    #[serde(default)]
    pub parameters: Table<[f64; 3]>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Graph {
    #[serde(default)]
    pub parameters: Table<[f64; 3]>,
    pub nodes: Vec<Node>,
    pub output: String,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Node {
    id: String,
    op: String,
    inputs: Vec<String>,
}

// All signals are vec3. Scalar masks have equal components.
fn expression(op: &str, inputs: &[String]) -> Result<String> {
    Ok(match (op, inputs) {
        ("multiply", [a, b]) => format!("{a}*{b}"),
        ("add", [a, b]) => format!("{a}+{b}"),
        ("subtract", [a, b]) => format!("{a}-{b}"),
        ("mix", [a, b, t]) => format!("mix({a},{b},{t})"),
        ("step", [a, b]) => format!("step({a},{b})"),
        ("smooth", [a, b, t]) => format!("smoothstep({a},max({a}+vec3(0.0001),{b}),{t})"),
        ("power", [a, b]) => format!("pow(max({a},vec3(0.0)),clamp({b},vec3(0.001),vec3(32.0)))"),
        ("clamp", [a]) => format!("clamp({a},0.0,1.0)"),
        ("invert", [a]) => format!("vec3(1.0)-{a}"),
        ("fract", [a]) => format!("fract({a})"),
        ("dot", [a, b]) => format!("vec3(dot({a},{b}))"),
        ("luma", [a]) => format!("vec3(dot({a},vec3(0.2126,0.7152,0.0722)))"),
        ("noise", [a]) => {
            format!("vec3(fract(sin(dot(floor({a}.xy),vec2(12.9898,78.233)))*43758.5453))")
        }
        _ => return Err(format!("unknown operation or invalid input count: {op}")),
    })
}

fn valid(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 80
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
}

impl Graph {
    pub fn compile(&self, overrides: &Table<[f64; 3]>) -> Result<String> {
        self.compile_with(
            overrides,
            &[
                "base", "paint", "normal", "light", "viewDir", "uv", "diffuse", "rim", "screen",
            ],
        )
    }

    fn compile_with(&self, overrides: &Table<[f64; 3]>, signals: &[&str]) -> Result<String> {
        if self.nodes.len() > 96 || self.parameters.len() > 48 {
            return Err("graph exceeds 96 nodes or 48 parameters".into());
        }
        let mut symbols = Table::new();
        for &name in signals {
            symbols.insert(name.to_string(), name.to_string());
        }
        if let Some(k) = overrides.keys().find(|k| !self.parameters.contains_key(*k)) {
            return Err(format!("unknown parameter {k}"));
        }
        let mut code = String::new();
        for (key, default) in &self.parameters {
            let [r, g, b] = *overrides.get(key).unwrap_or(default);
            if !valid(key)
                || symbols.contains_key(key)
                || [r, g, b].iter().any(|v| !v.is_finite() || v.abs() > 4096.)
            {
                return Err(format!("invalid parameter {key}"));
            }
            let id = format!("p{}", symbols.len());
            code.push_str(&format!("vec3 {id}=vec3({r:?},{g:?},{b:?});\n"));
            symbols.insert(key.clone(), id);
        }
        for (i, node) in self.nodes.iter().enumerate() {
            if !valid(&node.id) || symbols.contains_key(&node.id) {
                return Err(format!("invalid or duplicate node {}", node.id));
            }
            let args = node
                .inputs
                .iter()
                .map(|key| {
                    symbols
                        .get(key)
                        .cloned()
                        .ok_or_else(|| format!("missing or forward input {key}"))
                })
                .collect::<Result<Vec<_>>>()?;
            let expr = expression(&node.op, &args)?;
            code.push_str(&format!("vec3 v{i}={expr};\n"));
            symbols.insert(node.id.clone(), format!("v{i}"));
        }
        let result = symbols.get(&self.output).ok_or("missing graph output")?;
        Ok(format!("{code}return clamp({result},0.0,1.0);"))
    }
}

const HEADER: &str =
    "vec3 atkShade(int slot,vec3 base,vec3 paint,vec3 normal,vec3 viewDir,vec3 light,vec2 coords){
vec3 uv=vec3(coords,0.0);
vec3 screen=vec3(gl_FragCoord.xy,0.0);
vec3 diffuse=vec3(max(dot(normal,light),0.0));
vec3 rim=vec3(1.0-clamp(dot(normal,viewDir),0.0,1.0));
";
const SOFT: &str = "float wrap=smoothstep(-0.62,0.95,dot(normal,light));
return base*paint*mix(vec3(0.59,0.60,0.81),vec3(1.15,1.10,1.01),wrap);";

pub fn fragment(body: &str) -> String {
    format!("#version 300 es
precision highp float;
uniform sampler2D colorMap;
uniform vec3 lightDirection;
in vec2 texCoord;
in vec3 worldNormal;
in vec3 toCamera;
in vec3 vertexPaint;
out vec4 color;
{HEADER}{body}
}}
void main(){{
 vec4 texel=texture(colorMap,texCoord);
 vec3 n=normalize(worldNormal)*(gl_FrontFacing?1.0:-1.0);
 color=vec4(atkShade(0,texel.rgb,vertexPaint,n,normalize(toCamera),normalize(lightDirection),texCoord),texel.a);
}}")
}

const BASE_INPUTS: &str = include_str!("presets/inputs.glsl");
const MAP_INPUTS: &str = include_str!("presets/normal_inputs.glsl");
const PBR_INPUTS: &str = include_str!("presets/pbr_inputs.glsl");
const NORMAL: &str = include_str!("presets/normal.glsl");
pub const SIMPLE_LIT: &str = include_str!("presets/simple_lit.glsl");
const SIMPLE: &str = include_str!("presets/simple.glsl");
const PBR: &str = include_str!("presets/pbr.glsl");
const BRDF: &str = include_str!("presets/helpers.glsl");
const PAINTED: &str = include_str!("presets/painted.glsl");
const UNLIT: &str = include_str!("presets/unlit.glsl");

pub fn viewer_surfaces() -> String {
    format!(
        "{BASE_INPUTS}{MAP_INPUTS}{PBR_INPUTS}{NORMAL}{BRDF}{PBR}{SIMPLE_LIT}{SIMPLE}{PAINTED}{UNLIT}"
    )
}

// Keep calls in main. ANGLE's D3D11 backend can lose the context when a
// bool-returning dispatcher both writes the fragment output and discards.
pub fn viewer_dispatch() -> String {
    let mut source = String::new();
    for preset in PRESETS {
        source.push_str(&format!(
            "    if (surfaceMode == {}) {{ {}; return; }}\n",
            preset.mode, preset.call
        ));
    }
    source
}

#[derive(Clone, Copy, Serialize)]
pub struct Preset {
    pub name: &'static str,
    pub slot: i32,
    pub mode: i32,
    #[serde(skip)]
    call: &'static str,
    #[serde(skip)]
    sources: &'static [&'static str],
}

pub const PRESETS: &[Preset] = &[
    Preset {
        name: "simple_lit",
        slot: -5,
        mode: 17,
        call: "atkSimple(n)",
        sources: &[MAP_INPUTS, NORMAL, SIMPLE_LIT, SIMPLE],
    },
    Preset {
        name: "standard_pbr",
        slot: -1,
        mode: 11,
        call: "atkPbr(n)",
        sources: &[MAP_INPUTS, PBR_INPUTS, NORMAL, BRDF, PBR],
    },
    Preset {
        name: "unlit",
        slot: -4,
        mode: 9,
        call: "atkUnlit(n)",
        sources: &[UNLIT],
    },
    Preset {
        name: "painted",
        slot: -2,
        mode: 14,
        call: "atkPainted(false, n)",
        sources: &[PAINTED],
    },
    Preset {
        name: "painted_soft",
        slot: -3,
        mode: 15,
        call: "atkPainted(true, n)",
        sources: &[PAINTED],
    },
];

fn preset(name: &str) -> Option<Preset> {
    let name = if name == "pbr" { "standard_pbr" } else { name };
    PRESETS.iter().find(|p| p.name == name).copied()
}

impl Library {
    pub fn load(folder: &Path) -> Result<Self> {
        let file = folder.join("styles.json");
        if folder.is_symlink() || file.is_symlink() {
            return Err("unexpected style symlink".into());
        }
        match fs::metadata(&file) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Ok(info) if info.len() <= 1048576 => {
                serde_json::from_slice(&fs::read(file).map_err(|e| e.to_string())?)
                    .map_err(|e| e.to_string())
            }
            _ => Err("cannot read style library (1 MiB limit)".into()),
        }
    }

    // Saved graph and instance names predate the Simple Lit and Standard PBR names.
    // Resolve those names first so loading a library never changes an existing binding.
    fn preset(&self, name: &str) -> Result<Option<Preset>> {
        if let Some(instance) = self.instances.get(name) {
            if self.shaders.contains_key(&instance.shader) {
                return Ok(None);
            }
            let preset = preset(&instance.shader)
                .ok_or_else(|| format!("missing shader {}", instance.shader))?;
            if !instance.parameters.is_empty() {
                return Err(format!("{} takes no graph parameters", instance.shader));
            }
            return Ok(Some(preset));
        }
        Ok(preset(name))
    }

    fn graph_body(&self, name: &str) -> Result<String> {
        let instance = self
            .instances
            .get(name)
            .ok_or_else(|| format!("missing instance {name}"))?;
        self.shaders
            .get(&instance.shader)
            .ok_or_else(|| format!("missing shader {}", instance.shader))?
            .compile(&instance.parameters)
    }

    pub fn compile_instance(&self, name: &str) -> Result<String> {
        if let Some(preset) = self.preset(name)? {
            let source = preset.sources.concat();
            let call = preset.call;
            return Ok(format!(
                "#version 300 es\nprecision highp float;\n{BASE_INPUTS}{source}void main() {{ vec3 n = normalize(surfaceNormal); {call}; }}"
            ));
        }
        Ok(fragment(&self.graph_body(name)?))
    }

    pub fn validate(&self) -> Result<()> {
        for key in self
            .shaders
            .keys()
            .chain(self.instances.keys())
            .chain(self.styles.keys())
        {
            if !valid(key) || matches!(key.as_str(), "unlit" | "painted" | "painted_soft" | "pbr") {
                return Err(format!("invalid or reserved name {key}"));
            }
        }
        for graph in self.shaders.values() {
            graph.compile(&Table::new())?;
        }
        for key in self.instances.keys() {
            if self.preset(key)?.is_none() {
                self.graph_body(key)?;
            }
        }
        for key in self.styles.keys() {
            self.runtime(Some(key))?;
        }
        if let Some(key) = &self.active {
            if !self.styles.contains_key(key) {
                return Err("unknown active style".into());
            }
        }
        Ok(())
    }

    pub fn runtime(&self, name: Option<&str>) -> Result<Value> {
        let Some(key) = name else {
            return Ok(Value::Null);
        };
        let style = self.styles.get(key).ok_or("missing style")?;
        self.style_program(key, style)
    }

    fn style_program(&self, key: &str, style: &Style) -> Result<Value> {
        let mut slots = Table::new();
        let mut code = String::from(HEADER);
        for instance in std::iter::once(&style.default).chain(style.bindings.values()) {
            if slots.contains_key(instance) {
                continue;
            }
            let slot = if let Some(preset) = self.preset(instance)? {
                preset.slot
            } else {
                let index = slots.len() as i32;
                let body = self.graph_body(instance)?;
                code.push_str(&format!("if(slot=={index}){{\n{body}\n}}\n"));
                index
            };
            slots.insert(instance.clone(), slot);
            if slots.len() > 32 || code.len() > 65536 {
                return Err("style exceeds 32 instances or 64 KiB of GLSL".into());
            }
        }
        code.push_str("if(slot==-4)return base; if(slot==-3){");
        code.push_str(SOFT);
        code.push_str("}return base*paint;}");
        let bindings: Table<_> = style
            .bindings
            .iter()
            .map(|(k, v)| (k.clone(), slots[v]))
            .collect();
        Ok(
            json!({"revision":self.revision,"name":key,"default":slots[&style.default],"bindings":bindings,"source":code,"passes":style.pipeline()?}),
        )
    }
}

fn mesh_library(workspace: &Path) -> Result<Library> {
    let Some(base) = workspace
        .parent()
        .filter(|p| p.ends_with(".mesh/workspaces"))
    else {
        return Ok(Library::default());
    };
    Library::load(&base.join("../../.materials"))
}

pub fn mesh_style(workspace: &Path) -> Result<Value> {
    let library = mesh_library(workspace)?;
    library.runtime(library.active.as_deref())
}

/// Resolve one viewer override without modifying the project or compiling the entire library.
pub fn mesh_preview(workspace: &Path, selection: &str) -> Result<Value> {
    let mut library = mesh_library(workspace)?;
    let mut result = json!({
        "active": library.active,
        "styles": library.styles.keys().collect::<Vec<_>>(),
        "instances": library.instances.keys().collect::<Vec<_>>(),
        "shaders": library.shaders.keys().collect::<Vec<_>>(),
    });
    let (kind, name) = selection.split_once(':').unwrap_or((selection, ""));
    let program = match kind {
        "catalog" => return Ok(result),
        "project" => library.runtime(library.active.as_deref())?,
        "style" if library.styles.contains_key(name) => library.runtime(Some(name))?,
        "shader" | "instance" if valid(name) => {
            let default = if kind == "shader" {
                if !library.shaders.contains_key(name) {
                    return Err("unknown project shader".into());
                }
                // A colon cannot occur in a saved instance ID.
                library.instances.insert(
                    selection.into(),
                    Instance {
                        shader: name.into(),
                        parameters: Table::new(),
                    },
                );
                selection
            } else {
                if !library.instances.contains_key(name) {
                    return Err("unknown project instance".into());
                }
                name
            };
            library.style_program(
                selection,
                &Style {
                    default: default.into(),
                    bindings: Table::new(),
                    passes: vec![],
                },
            )?
        }
        _ => return Err("unknown project style or shader".into()),
    };
    result["program"] = program;
    Ok(result)
}
