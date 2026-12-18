use crate::{Mesh, constraints, geometry::*, normals, vector};
use serde_json::{Value, json};

// Fit a new return while keeping both input rows exactly fixed.
pub(super) fn build(mesh: &mut Mesh, request: &Value) -> Result<Value, String> {
    let roll = &request["roll"];
    let axis = normals::unit(vector(&roll["axis"])?);
    if length(axis) < 0.99 {
        return Err("roll needs a nonzero outward axis".into());
    }
    let rows = roll["rows"]
        .as_u64()
        .filter(|n| (2..=128).contains(n))
        .ok_or("roll.rows must be 2..128")? as usize;
    let limit = roll["max_move"]
        .as_f64()
        .filter(|v| *v >= 0.)
        .ok_or("roll.max_move is required")?;
    let sphere = roll.get("sphere").map(constraints::sphere).transpose()?;
    let sections = request["sections"]
        .as_array()
        .filter(|v| v.len() == 2)
        .ok_or("roll requires two sections, fixed base and terminal margin")?;
    let base = sections[0].as_array().ok_or("base must be an array")?;
    let end = sections[1]
        .as_array()
        .filter(|e| e.len() == base.len())
        .ok_or("match the margin to the base count")?;
    if base.len() * (rows + 3) > 16384 {
        return Err("reduce roll resolution".into());
    }
    let thickness = &roll["thickness"];
    if let Some(widths) = thickness.as_array() {
        if widths.len() != base.len() {
            return Err("supply one thickness per column".into());
        }
    }
    let mut output = vec![sections[0].clone()];
    let mut maximum = 0.0_f64;
    let position = |v: &Value| match v.as_u64() {
        Some(id) => mesh
            .vertices
            .get(&id)
            .copied()
            .ok_or_else(|| format!("unknown rim ID {id}")),
        None => vector(v),
    };
    for i in 1..=rows + 1 {
        let mut row = Vec::new();
        let t = i.min(rows) as f64 / rows as f64;
        for (j, (a, b)) in base.iter().zip(end).enumerate() {
            let width = thickness
                .as_f64()
                .or_else(|| thickness[j].as_f64())
                .filter(|w| *w > 0.)
                .ok_or("positive thickness required")?;
            let from = position(a)?;
            let to = position(b)?;
            let baseline = lerp(from, to, t);
            let mut source = baseline;
            let mut lift = width * t * (2. - t);
            if i >= rows {
                // Set back the shoulder, then turn over the edge before reaching the fixed margin.
                let delta = sub(from, to);
                let lateral = sub(delta, mul(axis, dot(delta, axis)));
                let setback = (width / 3.).min(length(lateral) / (2. * rows as f64));
                let shift = if i == rows { setback } else { -0.3 * setback };
                source = add(source, mul(normals::unit(lateral), shift));
                if i > rows {
                    lift = 0.6 * width;
                }
            }
            if let Some((center, radius)) = sphere {
                let radial = sub(source, center);
                let h = dot(radial, axis);
                let lateral = sub(radial, mul(axis, h));
                let delta = radius * radius - dot(lateral, lateral);
                if delta >= 0. {
                    let required = delta.sqrt() - h;
                    if i >= rows && required > lift + 1e-10 {
                        return Err(format!(
                            "margin {j} conflicts with sphere. Move the supplied endpoint."
                        ));
                    }
                    lift = lift.max(required);
                }
            }
            let target = add(source, mul(axis, lift));
            let travel = length(sub(target, baseline));
            if travel > limit {
                return Err(format!(
                    "roll column {j}, row {i} needs {travel} travel, limit {limit}"
                ));
            }
            maximum = maximum.max(travel);
            row.push(json!(target));
        }
        output.push(json!(row));
    }
    output.push(sections[1].clone());
    let mut expanded = request.clone();
    expanded["sections"] = json!(output);
    let mut result = super::strip_sections(mesh, &expanded)?;
    result["max_move"] = json!(maximum);
    result["thickness"] = thickness.clone();
    Ok(result)
}
