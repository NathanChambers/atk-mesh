use super::*;
mod fit;
use crate::geometry::{add, dot, length, lerp, mul, sub};
pub(crate) use fit::fit_sheet;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Sheet {
    outline: String,
    charts: Option<BandCounts>,
    #[serde(default)]
    thickness_scale: Option<f64>,
    center: Point,
    #[serde(default)]
    release: Vec<f64>,
    inset: f64,
    columns: usize,
    #[serde(default)]
    corner: usize,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct BandCounts {
    attachment: Option<usize>,
    rear: Option<usize>,
    rim: Option<usize>,
    front: Option<usize>,
}

#[derive(Clone, Copy)]
struct Station {
    uv: Point,
    depth: f64,
    section: [f64; 7],
}

struct Host<'a> {
    frame: &'a Frame,
    surface: Vec<([Point; 3], [f64; 3], f64)>,
    paths: &'a [Path],
    fields: &'a [Field],
}

impl Host<'_> {
    fn depth(&self, p: Point) -> Result<f64, String> {
        for &([a, b, c], h, det) in &self.surface {
            let u = area(p, b, c) / det;
            let v = area(a, p, c) / det;
            let w = 1. - u - v;
            if u.min(v).min(w) >= -1e-7 {
                return Ok(u * h[0] + v * h[1] + w * h[2]);
            }
        }
        Err("sheet leaves projected disk; widen the selection or move the outline".into())
    }

    fn front(&self, p: Point) -> Result<Point, String> {
        let mut height = self.depth(p)?;
        for field in self.fields {
            let delta = sub(p, self.frame.project(field.center));
            let u = (delta[0] - field.tilt * delta[1]) / field.radii[0];
            let v = delta[1] / field.radii[1];
            height += field.depth * (-u * u - v * v).exp();
        }
        let mut ridge = 0.0_f64;
        for path in self.paths {
            let value = path.relief(p)[2];
            if value.abs() > ridge.abs() {
                ridge = value;
            }
        }
        Ok(self.frame.lift(p, height + ridge))
    }
}

impl Sheet {
    fn stations(
        &self,
        mesh: &Mesh,
        frame: &Frame,
        outer: &[Point],
    ) -> Result<Vec<Station>, String> {
        let guide = mesh
            .form_guides
            .get(&self.outline)
            .ok_or("unknown sheet outline")?;
        let n = outer.len();
        if !guide.closed
            || (self.release.len() != guide.points.len()
                && !(self.release.is_empty()
                    && !guide.sections.is_empty()
                    && guide.sections.iter().all(|s| s.release.is_some())))
            || self.release.iter().any(|&f| !(0.0..=1.0).contains(&f))
        {
            return Err(
                "sheet needs a closed weighted outline with one release in 0..1 per control".into(),
            );
        }
        let scale = self.thickness_scale.unwrap_or(1.);
        if !(0.7..=1.3).contains(&scale) {
            return Err("sheet thickness_scale must be 0.7..1.3".into());
        }
        let [a, b] = guide.envelope()?;
        let a_count = a.len() as f64;
        let stride = a.len() / guide.points.len();
        let mut stations = Vec::new();
        for (i, (low, high)) in a.into_iter().zip(b).enumerate() {
            let width = length(sub(high, low));
            if width <= 0. || dot(sub(high, low), frame.normal).abs() < 0.999 * width {
                return Err("sheet needs positive thickness parallel to the normal".into());
            }
            let j = i / stride;
            let t = (i % stride) as f64 / stride as f64;
            let release = if self.release.is_empty() {
                0.
            } else {
                self.release[j] * (1. - t) + self.release[(j + 1) % self.release.len()] * t
            };
            let p = lerp(low, high, 0.5);
            let mut section = guide.section(i as f64 / a_count, width, release, self.inset);
            section[0] *= scale;
            stations.push(Station {
                section,
                uv: frame.project(p),
                depth: dot(p, frame.normal),
            });
        }
        let center = frame.project(self.center);
        if area(center, stations[0].uv, stations[1].uv) < 0. {
            stations.reverse();
        }
        stations.push(stations[0]);
        let mut lengths = vec![0.];
        for pair in stations.windows(2) {
            if area(center, pair[0].uv, pair[1].uv) <= 0. {
                return Err("sheet outline must be star-shaped around center".into());
            }
            lengths.push(lengths.last().unwrap() + length(sub(pair[1].uv, pair[0].uv)));
        }
        let mut rows = Vec::new();
        for i in 0..n {
            let d = lengths.last().unwrap() * (i as f64 / n as f64);
            let j = lengths.partition_point(|&l| l <= d).min(lengths.len() - 1);
            let t = (d - lengths[j - 1]) / (lengths[j] - lengths[j - 1]);
            let a = stations[j - 1];
            let b = stations[j];
            rows.push(Station {
                section: std::array::from_fn(|k| a.section[k] + (b.section[k] - a.section[k]) * t),
                uv: lerp(a.uv, b.uv, t),
                depth: a.depth + (b.depth - a.depth) * t,
            });
        }
        let cost = |shift: usize| {
            outer
                .iter()
                .enumerate()
                .map(|(i, &p)| {
                    let q = rows[(i + shift) % n].uv;
                    length(sub(unit(sub(q, center)), unit(sub(p, center))))
                })
                .sum::<f64>()
        };
        let shift = (0..n).min_by(|&a, &b| cost(a).total_cmp(&cost(b))).unwrap();
        rows.rotate_left(shift);
        Ok(rows)
    }
}

// Each column runs down the fixed host, back out under the free edge,
// around its rounded end and inward onto the visible surface.
fn column(host: &Host, center: Point, station: Station, step: f64) -> Result<Vec<Point>, String> {
    let Station {
        uv,
        depth,
        section:
            [
                width,
                f,
                projection,
                angle,
                curvature,
                clearance,
                local_inset,
            ],
        ..
    } = station;
    let depth = depth + projection;
    let inset = local_inset;
    let radial = sub(uv, center);
    let radius = length(radial);
    let direction = unit(radial);
    let root = lerp(uv, center, inset);
    let base = host.depth(root)?;
    let rear = depth - 0.5 * width;
    let attached_span = (radius * 0.65).min(step * 7.);
    let mut row = Vec::new();
    let lip = width.min(radius * 0.34) * 0.42 * curvature;
    if f > 0.85 && rear - host.depth(uv)? < clearance && clearance > 0. {
        return Err("requested rear clearance exceeds available space at the outline".into());
    }
    let span = radius * inset;
    let rise = rear - base;
    if f > 0.85 && rise <= 0. {
        return Err("rear skin needs clearance; lift the outline or reduce thickness".into());
    }
    let section = [
        (-span + step, base),
        (-span, base + 0.07 * rise),
        (-span + 0.04 * span, base + 0.3 * rise),
        (-span + 0.22 * span, base + 0.52 * rise),
        (-span + 0.48 * span, base + 0.72 * rise),
        (-span + 0.72 * span, base + 0.86 * rise),
        (-lip, rear),
        (-lip * 0.25, rear + 0.13 * width),
        (0., depth),
        (-lip * 0.25, depth + 0.38 * width),
        (-lip, depth + 0.5 * width),
    ];
    for (index, (offset, h)) in section.into_iter().enumerate() {
        let theta = angle.to_radians() * (index as f64 / 6.).min(1.);
        let (sin, cos) = theta.sin_cos();
        let shift = cos * offset - sin * (h - depth);
        let free = host.frame.lift(
            add(uv, mul(direction, shift)),
            depth + sin * offset + cos * (h - depth),
        );
        // A fully released edge has no attachment ramp outside its outline.
        if f == 1. {
            row.push(free);
            continue;
        }
        let t = index as f64 / 10.;
        let flat = add(uv, mul(direction, attached_span * (1. - t)));
        let skin = host.frame.lift(flat, host.depth(flat)?);
        let attached = lerp(skin, host.front(flat)?, t * t * (3. - 2. * t));
        row.push(lerp(attached, free, f));
    }
    let last = *row.last().unwrap();
    let start = host.frame.project(last);
    for k in 1..=7 {
        let p = lerp(start, lerp(center, uv, 0.54), k as f64 / 7.);
        let target = host.front(p)?;
        let mix = 1. - f * (1. - (k as f64 / 3.).min(1.));
        let z = (1. - mix) * dot(last, host.frame.normal) + mix * dot(target, host.frame.normal);
        row.push(host.frame.lift(p, z));
    }
    Ok(row)
}

fn grid(
    host: &Host,
    xy: &mut Vec<Point>,
    polys: &mut Vec<[usize; 4]>,
    ring: usize,
    n: usize,
    w: usize,
    corner: usize,
) -> Result<(), String> {
    let h = n / 2 - w;
    let mut map = vec![0; (w + 1) * (h + 1)];
    let mut uv = vec![[0.; 3]; map.len()];
    for j in 0..=h {
        for i in 0..=w {
            let k = i + j * (w + 1);
            let index = if j == 0 {
                i
            } else if i == w {
                w + j
            } else if j == h {
                2 * w + h - i
            } else if i == 0 {
                n - j
            } else {
                continue;
            };
            map[k] = ring + (index + corner) % n;
            uv[k] = host.frame.project(xy[map[k]]);
        }
    }
    for j in 1..h {
        for i in 1..w {
            let k = i + j * (w + 1);
            uv[k] = lerp(uv[j * (w + 1)], uv[j * (w + 1) + w], i as f64 / w as f64);
        }
    }
    for _ in 0..180 {
        for j in 1..h {
            for i in 1..w {
                let k = i + j * (w + 1);
                uv[k] = mul(
                    add(add(uv[k - 1], uv[k + 1]), add(uv[k - w - 1], uv[k + w + 1])),
                    0.25,
                );
            }
        }
    }
    for j in 1..h {
        for i in 1..w {
            let k = i + j * (w + 1);
            map[k] = xy.len();
            xy.push(host.front(uv[k])?);
        }
    }
    for j in 0..h {
        let k = j * (w + 1);
        crate::layout::strip(polys, &map[k..k + w + 1], &map[k + w + 1..k + 2 * (w + 1)]);
    }
    Ok(())
}

pub(super) fn build(
    mesh: &mut Mesh,
    request: &Value,
    faces: &BTreeSet<u64>,
    boundary: &[u64],
    frame: &Frame,
    paths: &[Path],
    fields: &[Field],
    sheet: &Sheet,
    step: f64,
    fairing: u8,
) -> Result<Value, String> {
    let n = boundary.len();
    if !(12..=128).contains(&n)
        || n % 2 != 0
        || !(2..=n / 2 - 2).contains(&sheet.columns)
        || sheet.corner >= n
        || !(0.2..=0.8).contains(&sheet.inset)
        || fairing > 8
    {
        return Err("sheet needs 12..128 even rim edges, at least two cells per grid side, valid corner, inset 0.2..0.8 and fairing 0..8".into());
    }
    if paths
        .iter()
        .any(|p| p.profile.curl != 0. || p.profile.join_start || p.profile.join_end)
    {
        return Err("sheet paths are relief only; omit curl and route joins".into());
    }
    let mut surface = Vec::new();
    for tri in diagnostics::triangles(mesh, faces)? {
        let uv = tri.points.map(|p| frame.project(p));
        let det = area(uv[0], uv[1], uv[2]);
        if det <= 0. {
            return Err("sheet requires a single outward-facing disk".into());
        }
        surface.push((uv, tri.points.map(|p| dot(p, frame.normal)), det));
    }
    let host = Host {
        frame,
        surface,
        paths,
        fields,
    };
    let mut pos: Vec<_> = boundary.iter().map(|id| mesh.vertices[id]).collect();
    let outer: Vec<_> = pos.iter().map(|&p| frame.project(p)).collect();
    let stations = sheet.stations(mesh, frame, &outer)?;
    let center = frame.project(sheet.center);
    let columns = stations
        .into_iter()
        .map(|s| column(&host, center, s, step))
        .collect::<Result<Vec<_>, _>>()?;
    let defaults = BandCounts::default();
    let counts = sheet.charts.as_ref().unwrap_or(&defaults);
    let bands = counts.attachment.unwrap_or((n / 6).clamp(2, 10));
    let rear = counts.rear.unwrap_or(6);
    let rim = counts.rim.unwrap_or(4);
    let front = counts.front.unwrap_or(7);
    if !(2..=20).contains(&bands)
        || !(3..=16).contains(&rear)
        || !(4..=16).contains(&rim)
        || rim % 2 != 0
        || !(3..=16).contains(&front)
    {
        return Err(
            "sheet.charts needs attachment 2..20, rear and front 3..16, even rim 4..16".into(),
        );
    }
    for j in 1..bands {
        for i in 0..n {
            let p = lerp(
                outer[i],
                frame.project(columns[i][0]),
                j as f64 / bands as f64,
            );
            pos.push(frame.lift(p, host.depth(p)?));
        }
    }
    // Each chart owns the rows after its entry seam, including its exit seam.
    pos.extend(columns.iter().map(|c| c[0]));
    for (start, end, steps) in [(0, 6, rear), (6, 10, rim), (10, 17, front)] {
        for j in 1..=steps {
            let num = j * (end - start);
            let k = start + num / steps;
            pos.extend(columns.iter().map(|c| {
                if num % steps == 0 {
                    c[k]
                } else {
                    lerp(c[k], c[k + 1], (num % steps) as f64 / steps as f64)
                }
            }));
        }
    }
    let ring = pos.len() - n;
    let mut polygons = Vec::new();
    for j in (0..ring).step_by(n) {
        let row: Vec<_> = (j..j + n).chain([j]).collect();
        let next: Vec<_> = row.iter().map(|v| v + n).collect();
        crate::layout::strip(&mut polygons, &row, &next);
    }
    grid(
        &host,
        &mut pos,
        &mut polygons,
        ring,
        n,
        sheet.columns,
        sheet.corner,
    )?;
    let mut neighbors = vec![BTreeSet::new(); pos.len()];
    for face in &polygons {
        for i in 0..4 {
            let a = face[i];
            let b = face[(i + 1) % 4];
            neighbors[a].insert(b);
            neighbors[b].insert(a);
        }
    }
    let relax = if n < 32 { 0 } else { 12 };
    for pass in 0..(relax + fairing) {
        let old = pos.clone();
        for i in n..pos.len() {
            if pass < relax && i >= bands * n {
                continue;
            }
            let mean = mul(
                neighbors[i].iter().fold([0.; 3], |s, &v| add(s, old[v])),
                1. / neighbors[i].len() as f64,
            );
            pos[i] = lerp(old[i], mean, if pass < relax { 0.65 } else { 0.25 });
            if i < bands * n && pass + 1 == relax {
                let uv = frame.project(pos[i]);
                pos[i] = frame.lift(uv, host.depth(uv)?);
            }
        }
    }
    let mut plan = request.clone();
    plan.as_object_mut().unwrap().remove("ridge_patch");
    plan["interior"] = json!(&pos[n..]);
    plan["polygons"] = json!(polygons);
    let mut result = super::super::replace_inner(mesh, &plan, true).map_err(|error| {
        let Some(index) = error.strip_prefix("sheet quad ").and_then(|s| s.split_once(':')).and_then(|(id,_)| id.parse::<usize>().ok()) else {return error};
        if index >= ring {
            return format!("{error}. Central grid: adjust columns or corner.");
        }
        let row=index/n;
        let region=if row<bands {"attachment"}else if row<bands+rear+rim {"fold"}else{"front"};
        format!("{error}. Check {region} row {row}, station {} of {n}. Adjust spacing, thickness or release here. Corner only changes the central grid.",index%n)
    })?;
    let created: Vec<u64> = serde_json::from_value(result["created_vertices"].clone()).unwrap();
    let rings: Vec<_> = created[..ring].chunks_exact(n).collect();
    let back = bands + rear;
    let turn = back + rim;
    if sheet.charts.is_some() {
        let mut charts = json!({});
        for (key, a, b) in [
            ("attachment", 0, bands),
            ("rear", bands, back),
            ("rim", back, turn),
            ("front", turn, turn + front),
        ] {
            charts[key] = json!({"range":[a*n,b*n],"entry":if a==0{&boundary[..]}else{rings[a-1]},"exit":rings[b-1]});
        }
        charts["cap"] = json!({"range":[ring,polygons.len()],"entry":rings[turn+front-1]});
        result["charts"] = charts;
    }
    result["sheet"] = json!({"root":rings[bands],"rear":rings[back-1],"edge":rings[back+rim/2-1],"front":rings[turn-1],"poles":neighbors.iter().enumerate().skip(n).filter(|(_,v)|v.len()!=4).map(|(i,_)|created[i-n]).collect::<Vec<_>>()});
    if sheet.charts.is_some() {
        crate::layout::check_subdivision(
            mesh,
            request["object"].as_u64().ok_or("expected sheet object")?,
        )?;
    }
    super::validate(mesh, request, result).map_err(|e| format!("{e}. Check the section from the side. If the front crosses the return, support it with a broad ridge in guide_fields or lower the released edge."))
}
