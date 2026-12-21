use crate::{
    Mesh,
    command_catalog::tool,
    geometry::{add, dot, mul, sub},
};
use serde::Deserialize;
use serde_json::{Value, json};

type Point = [f64; 3];

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Dab {
    pub(super) center: Point,
    pub(super) radii: Point,
    pub(super) delta: Point,
    #[serde(default)]
    pub(super) mirror_x: bool,
}

pub(super) fn schema() -> Value {
    let xyz = json!({"type":"array","items":{"type":"number"},"minItems":3,"maxItems":3});
    tool(
        "sculpt_grab",
        "Grab quad or triangle surfaces with additive ellipsoids in world units. Falloff reaches zero at each radius. mirror_x reflects the nearest dab at X=0. Includes all shells in the object inside the brush.",
        json!({"type":"object","required":["object","dabs"],"properties":{"object":{"type":"integer"},"revision":{"type":"integer"},"dabs":{"type":"array","minItems":1,"maxItems":256,"items":{"type":"object","required":["center","radii","delta"],"properties":{"center":xyz,"radii":xyz,"delta":xyz,"mirror_x":{"type":"boolean"}}}}}}),
    )
}

impl Dab {
    pub(super) fn offset(&self, p: Point) -> Point {
        let mut center = self.center;
        let mut delta = self.delta;
        if self.mirror_x {
            if p[0] * center[0] < 0.0 {
                center[0] *= -1.0;
                delta[0] *= -1.0;
            }
            if p[0] == 0.0 {
                delta[0] = 0.0;
            }
        }
        let d = sub(p, center);
        let q = std::array::from_fn(|i| d[i] / self.radii[i]);
        let w = (1.0 - dot(q, q)).max(0.0);
        mul(delta, w * w)
    }
}

pub(super) fn apply(mesh: &mut Mesh, r: &Value) -> Result<Value, String> {
    let id = r["object"].as_u64().ok_or("expected object ID")?;
    let object = mesh.objects.get(&id).ok_or("unknown object")?;
    let dabs: Vec<Dab> = serde_json::from_value(r["dabs"].clone()).map_err(|e| e.to_string())?;
    if !(1..=256).contains(&dabs.len()) {
        return Err("expected 1..256 dabs".into());
    }

    for dab in &dabs {
        if dab.radii.iter().any(|v| *v <= 0.0) {
            return Err("radii must be positive".into());
        }
    }

    let mut offsets = Vec::new();
    for v in &object.vertices {
        let point = mesh.vertices[v];
        let mut delta = [0.0; 3];
        for dab in &dabs {
            delta = add(delta, dab.offset(point));
        }
        if delta != [0.0; 3] {
            offsets.push(json!({"vertex":v,"delta":delta}));
            if offsets.len() > 16384 {
                return Err("grab exceeds 16384 vertices, narrow the brush".into());
            }
        }
    }
    if offsets.is_empty() {
        return Err("no vertices displaced".into());
    }

    let movement = json!({"object":id,"offsets":offsets,"validate_faces":true});
    crate::surface::move_vertices(mesh, &movement)
}
