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
        if self.nodes.len() > 96 || self.parameters.len() > 48 {
            return Err("graph exceeds 96 nodes or 48 parameters".into());
        }
        let mut symbols = Table::new();
        for name in [
            "base", "paint", "normal", "light", "viewDir", "uv", "diffuse", "rim",
        ] {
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

    pub fn body(&self, name: &str) -> Result<String> {
        match name {
            "painted" => Ok("return base*paint;".into()),
            "painted_soft" => Ok(SOFT.into()),
            "unlit" => Ok("return base*paint;".into()),
            "pbr" => Err("PBR uses the native renderer".into()),
            _ => {
                let instance = self
                    .instances
                    .get(name)
                    .ok_or_else(|| format!("missing instance {name}"))?;
                self.shaders
                    .get(&instance.shader)
                    .ok_or_else(|| format!("missing shader {}", instance.shader))?
                    .compile(&instance.parameters)
            }
        }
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
            self.body(key)?;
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
        let mut slots = Table::new();
        let mut code = String::from(HEADER);
        for instance in std::iter::once(&style.default).chain(style.bindings.values()) {
            if slots.contains_key(instance) {
                continue;
            }
            let slot = match instance.as_str() {
                "pbr" => -1,
                "painted" => -2,
                "painted_soft" => -3,
                "unlit" => -4,
                _ => {
                    let index = slots.len() as i32;
                    let body = self.body(instance)?;
                    code.push_str(&format!("if(slot=={index}){{\n{body}\n}}\n"));
                    index
                }
            };
            slots.insert(instance.clone(), slot);
            if slots.len() > 32 || code.len() > 65536 {
                return Err("style exceeds 32 instances or 64 KiB of GLSL".into());
            }
        }
        code.push_str("if(slot==-4)return base; if(slot==-3){");
        code.push_str(SOFT);
        code.push_str("}return base*paint;}");
        let bindings: Table<_> = style.bindings.iter().map(|(k, v)| (k.clone(), slots[v])).collect();
        Ok(
            json!({"revision":self.revision,"name":key,"default":slots[&style.default],"bindings":bindings,"source":code}),
        )
    }
}

pub fn mesh_style(workspace: &Path) -> Result<Value> {
    let Some(base) = workspace
        .parent()
        .filter(|p| p.ends_with(".mesh/workspaces"))
    else {
        return Ok(Value::Null);
    };
    let library = Library::load(&base.join("../../.materials"))?;
    library.runtime(library.active.as_deref())
}
