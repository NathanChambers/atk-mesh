use crate::{camera_fit, projection::Camera};
use serde::Deserialize;
use serde_json::{Value, json};
use std::fmt::Write;
use std::path::Path;

mod depth;
mod volume;

pub fn is_local(name: &str) -> bool {
    matches!(
        name,
        "reference_guides" | "depth_mesh" | "fit_depth" | "reconstruct_volume"
    )
}

pub(crate) fn tools() -> [Value; 3] {
    let view = json!({
        "type":"object",
        "properties":{
            "camera":{"type":"object"},
            "mask":{"type":"string"},
            "depth":{"type":"string"},
            "distance_range":{"type":"array","items":{"type":"number"},"minItems":2,"maxItems":2},
            "maximum_jump":{"type":"number"},
            "aspect":{"enum":["front","front_three_quarter","side","rear","top","bottom"]},
            "source":{"enum":["original","generated"]}
        },
        "required":["camera","mask","depth","distance_range"],
        "additionalProperties":false
    });
    let depth_mesh = crate::command_catalog::tool("depth_mesh", "Build an editable surface from a masked depth PNG, a calibrated camera, and a known distance range. The mesh is open and follows only the surface visible in that view.", json!({
        "type":"object",
        "properties":{"view":view,"output_path":{"type":"string"}},
        "required":["view","output_path"],
        "additionalProperties":false
    }));
    let fit_depth = crate::command_catalog::tool("fit_depth", "Correct a local region of a saved project using calibrated masked depth and optional pixel landmarks. The fit applies bounded moves to selected vertices visible in that view.", json!({
        "type":"object",
        "properties":{
            "view":view,"output_path":{"type":"string"},"project":{"type":"string"},
            "vertices":{"type":"array","items":{"type":"integer"}},
            "landmarks":{"type":"array","items":{
                "type":"object","properties":{"vertex":{"type":"integer"},"pixel":{"type":"array","items":{"type":"number"},"minItems":2,"maxItems":2}},
                "required":["vertex","pixel"],"additionalProperties":false
            }},
            "strength":{"type":"number"},"maximum_move":{"type":"number"}
        },
        "required":["view","project","vertices","output_path"],
        "additionalProperties":false
    }));
    [depth_mesh, fit_depth, volume::tool()]
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Guide {
    kind: GuideKind,
    points: Vec<[f64; 2]>,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum GuideKind {
    Silhouette,
    Edge,
    Landmark,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Anchor {
    world: [f64; 3],
    pixel: [f64; 2],
}

pub fn run(request: &Value, output: Option<&str>) -> Result<Option<Value>, String> {
    let Some(command) = request["command"].as_str().filter(|name| is_local(name)) else {
        return Ok(None);
    };
    let output = Path::new(output.ok_or("reconstruction commands require --output FILE")?);
    let (artifact, mut result) = match command {
        "reference_guides" => {
            if !extension(output, "svg") && !extension(output, "json") {
                return Err("reference_guides requires an .svg or .json output".into());
            }
            guides(request, extension(output, "svg"))?
        }
        "depth_mesh" | "fit_depth" | "reconstruct_volume" => {
            if !extension(output, "obj") && !extension(output, "json") {
                return Err(format!("{command} requires an .obj or .json output"));
            }
            if command == "reconstruct_volume" {
                volume::run(request, output)?
            } else {
                depth::run(command, request, extension(output, "obj"))?
            }
        }
        _ => unreachable!("validated local reconstruction command"),
    };
    std::fs::write(output, artifact).map_err(|error| format!("{}: {error}", output.display()))?;
    result["path"] = json!(output);
    Ok(Some(result))
}

fn extension(path: &Path, expected: &str) -> bool {
    path.extension()
        .is_some_and(|value| value.eq_ignore_ascii_case(expected))
}

fn parse_camera(options: &Value) -> Result<Camera, String> {
    if !options.is_object() {
        return Err("each camera must be an object".into());
    }
    Camera::parse(options)
}

fn reference_coverage(views: &[Value]) -> Result<Value, String> {
    let mut provided = Vec::new();
    for view in views {
        let aspect = match view.get("aspect") {
            None => "unspecified",
            Some(value) => value.as_str().filter(|name| matches!(*name, "front" | "front_three_quarter" | "side" | "rear" | "top" | "bottom"))
                .ok_or("invalid reference aspect")?,
        };
        let source = match view.get("source") {
            None => "unspecified",
            Some(value) => value.as_str().filter(|name| matches!(*name, "original" | "generated"))
                .ok_or("reference source must be original or generated")?,
        };
        provided.push(json!({"aspect":aspect,"source":source}));
    }
    let suggested: Vec<_> = [
        ("side", "Depth and profile of features"),
        ("rear", "Rear surfaces and attachment points"),
    ].into_iter().filter(|(aspect, _)| {
        !provided.iter().any(|view| view["aspect"] == *aspect && view["source"] != "generated")
    }).map(|(aspect, helps_with)| json!({"aspect":aspect,"helps_with":helps_with})).collect();
    let message = if suggested.is_empty() {
        "Side and rear references were supplied."
    } else {
        "Assign existing views where available, or generate companion views to guide inferred geometry."
    };
    Ok(json!({"provided_views":provided,"suggested_views":suggested,"message":message}))
}

fn inside(camera: &Camera, [x, y]: [f64; 2]) -> bool {
    x >= 0.0 && y >= 0.0 && x < camera.width as f64 && y < camera.height as f64
}

fn guides(request: &Value, svg_output: bool) -> Result<(String, Value), String> {
    let initial = parse_camera(&request["camera"])?;
    let fit = if let Some(anchors) = request.get("anchors") {
        let anchors: Vec<Anchor> = serde_json::from_value(anchors.clone())
            .map_err(|error| format!("invalid anchors: {error}"))?;
        if !initial.perspective()
            || anchors.len() > 128
            || anchors.iter().any(|anchor| !inside(&initial, anchor.pixel))
        {
            return Err(
                "camera fitting requires a perspective camera and at most 128 in-frame anchors"
                    .into(),
            );
        }
        let anchors: Vec<_> = anchors
            .into_iter()
            .map(|anchor| (anchor.world, anchor.pixel))
            .collect();
        Some(camera_fit::fit(&initial, &anchors, request)?)
    } else {
        None
    };
    let camera = match &fit {
        Some(fit) => parse_camera(fit)?,
        None => initial,
    };
    let guides: Vec<Guide> = serde_json::from_value(request["guides"].clone())
        .map_err(|error| format!("invalid guides: {error}"))?;
    if guides.is_empty() || guides.len() > 256 {
        return Err("provide 1..256 guides".into());
    }

    let mut output = Vec::with_capacity(guides.len());
    let mut svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {} {}" fill="none" stroke-width="2">"#,
        camera.width, camera.height
    );
    for guide in guides {
        let (kind, color, minimum) = match guide.kind {
            GuideKind::Silhouette => ("silhouette", "#00b894", 3),
            GuideKind::Edge => ("edge", "#fd9644", 2),
            GuideKind::Landmark => ("landmark", "#4b7bec", 1),
        };
        if !(minimum..=4096).contains(&guide.points.len())
            || guide.points.iter().any(|pixel| !inside(&camera, *pixel))
        {
            return Err(format!("invalid {kind} point count or out-of-frame pixel"));
        }
        if kind == "landmark" && guide.points.len() != 1 {
            return Err("a landmark must have one point".into());
        }
        let mut rays = Vec::with_capacity(guide.points.len());
        let mut points = String::new();
        for [x, y] in &guide.points {
            let (origin, direction) = camera.ray([*x, *y]);
            if origin
                .iter()
                .chain(&direction)
                .any(|value| !value.is_finite())
            {
                return Err("guide ray exceeds numeric range".into());
            }
            rays.push(json!({"origin":origin,"direction":direction}));
            write!(points, "{x},{y} ").unwrap();
        }
        if kind == "landmark" {
            let [x, y] = guide.points[0];
            writeln!(
                svg,
                r#"<circle data-kind="{kind}" stroke="{color}" cx="{x}" cy="{y}" r="3"/>"#
            )
            .unwrap();
        } else {
            let tag = if kind == "silhouette" {
                "polygon"
            } else {
                "polyline"
            };
            writeln!(
                svg,
                r#"<{tag} data-kind="{kind}" stroke="{color}" points="{points}"/>"#
            )
            .unwrap();
        }
        output.push(json!({"kind":kind,"points":guide.points,"rays":rays}));
    }
    svg.push_str("</svg>\n");
    let mut result = json!({"camera":camera.metadata(),"guides":output});
    if let Some(fit) = fit {
        result["fit_diagnostics"] = fit["fit_diagnostics"].clone();
    }
    let artifact = if svg_output { svg } else { result.to_string() };
    Ok((artifact, result))
}

fn read_png(path: &Path) -> Result<Vec<u8>, String> {
    let file = std::fs::File::open(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let mut bytes = Vec::new();
    use std::io::Read;
    file.take(32 * 1024 * 1024 + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| error.to_string())?;
    if bytes.len() > 32 * 1024 * 1024 {
        return Err(format!("{} exceeds 32 MiB", path.display()));
    }
    Ok(bytes)
}
