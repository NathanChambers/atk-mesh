use super::*;
use crate::layout::strip;
mod curves;

type Row = Vec<usize>;

pub(crate) fn opening_curves(input: &Value, outer: &[P]) -> Result<Vec<(String, Vec<P>)>, String> {
    let curves: Vec<curves::Curve> =
        serde_json::from_value(input.clone()).map_err(|e| format!("opening curves: {e}"))?;
    let mut builder = Builder::default();
    let boundary = outer
        .iter()
        .map(|&p| builder.point(p))
        .collect::<Result<Row, _>>()?;
    builder.insert("boundary".into(), boundary)?;
    let mut rings = Vec::new();
    for curve in curves {
        let (name, points) = curve.generate(&builder)?;
        if points.len() < 3 || points.first() == points.last() {
            return Err("expected a loop without duplicate endpoint".into());
        }
        let row = points
            .iter()
            .map(|&p| builder.point(p))
            .collect::<Result<Row, _>>()?;
        builder.insert(name.clone(), row)?;
        rings.push((name, points));
    }
    Ok(rings)
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Flow {
    curves: Vec<curves::Curve>,
    paths: BTreeMap<String, Vec<P>>,
    guides: BTreeMap<String, String>,
    counts: BTreeMap<String, usize>,
    loops: BTreeSet<String>,
    bands: Vec<Band>,
    fills: Vec<[String; 4]>,
    mirror_x: bool,
    flip: bool,
    relax: usize,
    face_budget: Option<usize>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Band {
    #[serde(default)]
    smooth: bool,
    #[serde(default)]
    align: bool,
    id: String,
    rows: Vec<String>,
    steps: Option<usize>,
    #[serde(default)]
    closed: bool,
    reduce_at: Option<usize>,
}

#[derive(Default)]
struct Builder {
    cage: Cage,
    paths: BTreeMap<String, Row>,
    anchors: BTreeMap<[u64; 3], usize>,
}

impl Builder {
    fn point(&mut self, p: P) -> Result<usize, String> {
        if p.iter().any(|v| !v.is_finite()) {
            return Err("invalid flow position".into());
        }
        let key = p.map(|v| if v == 0. { 0 } else { v.to_bits() });
        if let Some(&id) = self.anchors.get(&key) {
            return Ok(id);
        }
        let id = self.cage.points.len();
        if id >= CAGE_POINT_LIMIT {
            return Err("too many flow samples".into());
        }
        self.cage.points.push(p);
        self.anchors.insert(key, id);
        Ok(id)
    }

    fn insert(&mut self, name: String, row: Row) -> Result<(), String> {
        if name.is_empty()
            || name.starts_with('-')
            || name.contains([':', '+'])
            || self.paths.contains_key(&name)
        {
            return Err(format!("duplicate or invalid flow path {name}"));
        }
        if row.len() < 2 || row.windows(2).any(|w| w[0] == w[1]) {
            return Err(format!("short or collapsed flow path {name}"));
        }
        self.paths.insert(name, row);
        Ok(())
    }

    fn arc(&self, expression: &str) -> Result<Row, String> {
        let mut result = Vec::new();
        for part in expression.split('+') {
            let mut fields = part.strip_prefix('-').unwrap_or(part).split(':');
            let name = fields.next().unwrap();
            let source = self
                .paths
                .get(name)
                .ok_or_else(|| format!("unknown flow path {name}"))?;
            let mut arc = if let Some(start) = fields.next() {
                let first = start
                    .parse::<usize>()
                    .map_err(|_| "expected path:start:end")?;
                let last = fields
                    .next()
                    .and_then(|v| v.parse::<usize>().ok())
                    .ok_or("expected path:start:end")?;
                if fields.next().is_some()
                    || first >= source.len()
                    || last >= source.len()
                    || first == last
                {
                    return Err(format!("invalid arc {part} for {} samples", source.len()));
                }
                if first < last {
                    source[first..=last].to_vec()
                } else {
                    [&source[first..], &source[..=last]].concat()
                }
            } else {
                source.clone()
            };
            if part.starts_with('-') {
                arc.reverse();
            }
            if !result.is_empty() && result.pop() != arc.first().copied() {
                return Err(format!("disconnected arcs in {expression} at {part}"));
            }
            if result.len() + arc.len() > CAGE_POINT_LIMIT {
                return Err("flow arc is too long".into());
            }
            result.extend(arc);
        }
        Ok(result)
    }

    fn band(&mut self, band: &Band) -> Result<(), String> {
        let steps = band.steps.unwrap_or(1);
        if band.rows.len() < 2 || !(1..=256).contains(&steps) {
            return Err("expected two or more paths and steps 1..256".into());
        }
        let mut ends = [Vec::new(), Vec::new()];
        let mut previous = self.arc(&band.rows[0])?;
        ends[0].push(previous[0]);
        ends[1].push(*previous.last().unwrap());
        let mut before = previous.clone();
        for (i, name) in band.rows.iter().enumerate().skip(1) {
            let mut target = self.arc(name)?;
            if band.align {
                if !band.closed || band.smooth {
                    return Err("align requires closed bands without smooth".into());
                }
                self.align_rim(&previous, &mut target)?;
            }
            let next = if band.smooth {
                let next = self.arc(&band.rows[(i + 1).min(band.rows.len() - 1)])?;
                if previous.len() != target.len() || next.len() != target.len() {
                    return Err("smooth needs equal section counts".into());
                }
                next
            } else {
                Vec::new()
            };
            if band.closed && (previous.len() < 3 || target.len() < 3) {
                return Err("closed bands need at least three samples".into());
            }
            if previous.len() != target.len() {
                if steps != 1 {
                    return Err("put a reduction in its own band with steps 1".into());
                }
                let middle = self.transition(&previous, &target, band.closed, band.reduce_at)?;
                ends[0].push(middle[0]);
                ends[1].push(*middle.last().unwrap());
            } else {
                if band.reduce_at.is_some() {
                    return Err("reduce_at needs unequal rows".into());
                }
                let start = previous.clone();
                for j in 1..=steps {
                    let row = if j == steps {
                        target.clone()
                    } else {
                        let mut row = Vec::new();
                        for (k, (&a, &b)) in start.iter().zip(&target).enumerate() {
                            let t = j as f64 / steps as f64;
                            let points = &self.cage.points;
                            let p = if band.smooth {
                                crate::sweep::cubic_point(
                                    points[before[k]],
                                    points[a],
                                    points[b],
                                    points[next[k]],
                                    t,
                                )
                            } else {
                                lerp(points[a], points[b], t)
                            };
                            row.push(self.point(p)?);
                        }
                        ends[0].push(row[0]);
                        ends[1].push(*row.last().unwrap());
                        row
                    };
                    self.join(&previous, &row, band.closed);
                    previous = row;
                }
                before = start;
            }
            ends[0].push(target[0]);
            ends[1].push(*target.last().unwrap());
            previous = target;
            if self.cage.quads.len() > 16384 {
                return Err("too many flow quads".into());
            }
        }
        if !band.closed {
            let [start, end] = ends;
            self.insert(format!("{}.start", band.id), start)?;
            self.insert(format!("{}.end", band.id), end)?;
        }
        Ok(())
    }

    fn join(&mut self, a: &[usize], b: &[usize], closed: bool) {
        if closed {
            self.cage
                .quads
                .extend(crate::layout::row_quads(a.len(), true, |i| a[i], |i| b[i]));
        } else {
            strip(&mut self.cage.quads, a, b);
        }
    }

    fn transition(
        &mut self,
        a: &[usize],
        b: &[usize],
        closed: bool,
        at: Option<usize>,
    ) -> Result<Row, String> {
        let (fine, coarse) = if a.len() > b.len() { (a, b) } else { (b, a) };
        let spans = coarse.len() - usize::from(!closed);
        let delta = fine.len() - coarse.len();
        if delta % 2 != 0 || delta > spans {
            return Err(format!(
                "{} vs {} samples: match counts or remove two fine spans per pair of coarse spans",
                fine.len(),
                coarse.len()
            ));
        }
        let start = at.unwrap_or((spans - delta) / 2);
        if start > spans - delta {
            return Err(format!("reduce_at must be 0..{}", spans - delta));
        }
        let mut middle = Vec::new();
        for (i, &id) in fine.iter().enumerate() {
            let u = if i < start {
                i as f64
            } else if i < start + 2 * delta {
                start as f64 + (i - start) as f64 / 2.
            } else {
                (i - delta) as f64
            };
            let k = u.floor() as usize;
            let dest = lerp(
                self.cage.points[coarse[k]],
                self.cage.points[coarse[(k + 1) % coarse.len()]],
                u.fract(),
            );
            let t = if i >= start && i < start + 2 * delta && (i - start) % 4 == 1 {
                0.24
            } else {
                0.5
            };
            middle.push(self.point(lerp(self.cage.points[id], dest, t))?);
        }
        let first = self.cage.quads.len();
        self.join(fine, &middle, closed);
        let mut i = 0;
        while i < spans {
            let j = i + (i.saturating_sub(start)).min(delta);
            let m = |n: usize| middle[(j + n) % middle.len()];
            let c = |n: usize| coarse[(i + n) % coarse.len()];
            if i >= start && i < start + delta {
                self.cage.quads.extend(crate::layout::reduction(m, c));
                i += 2;
            } else {
                self.cage.quads.push([m(0), m(1), c(1), c(0)]);
                i += 1;
            }
        }
        if a.len() < b.len() {
            for quad in &mut self.cage.quads[first..] {
                quad.reverse();
            }
        }
        Ok(middle)
    }
}

fn orient(cage: &mut Cage, flip: bool) -> Result<(), String> {
    let mut uses = BTreeMap::<_, Vec<_>>::new();
    for (i, q) in cage.quads.iter().enumerate() {
        for j in 0..4 {
            let (a, b) = (q[j], q[(j + 1) % 4]);
            let owners = uses.entry(key(a, b)).or_default();
            owners.push((i, a < b));
            if owners.len() > 2 {
                return Err(format!("flow edge {a}-{b} used by more than two faces"));
            }
        }
    }
    let mut graph = vec![Vec::new(); cage.quads.len()];
    let mut border = Vec::new();
    for (edge, owners) in uses {
        if let [(a, x), (b, y)] = owners[..] {
            graph[a].push((b, x == y));
            graph[b].push((a, x == y));
        } else {
            border.push(edge);
        }
    }
    let mut reverse = vec![None; cage.quads.len()];
    let mut components = 0;
    for seed in 0..reverse.len() {
        if reverse[seed].is_some() {
            continue;
        }
        components += 1;
        let mut stack = vec![(seed, flip)];
        while let Some((i, turn)) = stack.pop() {
            if let Some(old) = reverse[i] {
                if old != turn {
                    return Err("flow winding conflict, check arc directions".into());
                }
                continue;
            }
            reverse[i] = Some(turn);
            if turn {
                cage.quads[i].reverse();
            }
            for &(j, invert) in &graph[i] {
                stack.push((j, turn ^ invert));
            }
        }
    }
    let boundary: BTreeSet<_> = border.iter().flat_map(|&(a, b)| [a, b]).collect();
    let neighbors = cage.neighbors();
    let poles: Vec<_> = neighbors
        .iter()
        .enumerate()
        .filter(|(i, v)| !boundary.contains(i) && v.len() != 4)
        .map(|(i, v)| json!({"index":i,"valence":v.len()}))
        .collect();
    cage.info["components"] = json!(components);
    cage.info["open_edges"] = json!(border);
    cage.info["poles"] = json!(poles);
    Ok(())
}

pub(crate) fn bind(info: &mut Value, vertices: &[u64]) {
    if info["method"] != "flow" {
        return;
    }
    let id = |index: &Value| json!(vertices[index.as_u64().unwrap() as usize]);
    for path in info["paths"].as_object_mut().unwrap().values_mut() {
        for index in path.as_array_mut().unwrap() {
            *index = id(index);
        }
    }
    for edge in info["open_edges"].as_array_mut().unwrap() {
        for index in edge.as_array_mut().unwrap() {
            *index = id(index);
        }
    }
    for pole in info["poles"].as_array_mut().unwrap() {
        pole["vertex"] = id(&pole["index"]);
    }
}

pub(in crate::structure) fn compile(mesh: &Mesh, input: &Value) -> Result<Cage, String> {
    let mut spec: Flow = serde_json::from_value(input.clone()).map_err(|e| format!("flow: {e}"))?;
    let mut builder = Builder::default();
    for (name, id) in spec.guides {
        let guide = mesh
            .form_guides
            .get(&id)
            .ok_or_else(|| format!("missing guide {id}"))?;
        if guide.closed {
            spec.loops.insert(name.clone());
        }
        if spec.paths.insert(name, guide.route("controls")?).is_some() {
            return Err("duplicate guide and path name".into());
        }
    }
    for name in spec.loops.iter().chain(spec.counts.keys()) {
        if !spec.paths.contains_key(name) {
            return Err(format!("unknown flow path {name}"));
        }
    }
    let mut locked = BTreeSet::new();
    for (name, mut points) in spec.paths {
        let closed = spec.loops.contains(&name);
        if points.len() < 2 || closed && points.len() < 3 {
            return Err(format!("too few controls in {name}"));
        }
        if let Some(&count) = spec.counts.get(&name) {
            if !(2..=CAGE_POINT_LIMIT).contains(&count) || closed && count < 3 {
                return Err(format!("invalid sample count for {name}"));
            }
            if closed {
                points.push(points[0]);
            }
            points = atlas::sample_path(points, count, closed)?;
        }
        let mut row = Vec::new();
        for p in points {
            row.push(builder.point(p)?);
        }
        locked.extend(row.iter().copied());
        builder.insert(name, row)?;
    }
    for curve in spec.curves {
        let (id, points) = curve.generate(&builder)?;
        let row = points
            .into_iter()
            .map(|p| builder.point(p))
            .collect::<Result<Row, _>>()?;
        locked.extend(row.iter().copied());
        builder.insert(id, row)?;
    }
    let mut ranges = BTreeMap::new();
    for band in &spec.bands {
        let start = builder.cage.quads.len();
        builder
            .band(band)
            .map_err(|e| format!("band {}: {e}", band.id))?;
        if band.id.is_empty()
            || ranges
                .insert(&band.id, [start, builder.cage.quads.len()])
                .is_some()
        {
            return Err("expected unique nonempty band IDs".into());
        }
    }
    for fill in spec.fills {
        let [a, b, c, d] = fill;
        let sides = [
            builder.arc(&a)?,
            builder.arc(&b)?,
            builder.arc(&c)?,
            builder.arc(&d)?,
        ];
        for i in 0..4 {
            if sides[i].last() != sides[(i + 1) % 4].first() {
                return Err(format!("fill {a}: disconnected corner after side {i}"));
            }
        }
        emit(&mut builder.cage, sides, |p| p, Ok)?;
        if builder.cage.quads.len() > 16384 {
            return Err("too many flow quads".into());
        }
    }
    let mut cage = builder.cage;
    if spec.mirror_x {
        let mut mirror = Vec::new();
        for i in 0..cage.points.len() {
            let [x, y, z] = cage.points[i];
            if x == 0. {
                mirror.push(i);
            } else {
                if cage.points.len() >= CAGE_POINT_LIMIT {
                    return Err("too many reflected flow samples".into());
                }
                mirror.push(cage.points.len());
                if locked.contains(&i) {
                    locked.insert(cage.points.len());
                }
                cage.points.push([-x, y, z]);
            }
        }
        for i in 0..cage.quads.len() {
            let mut q = cage.quads[i].map(|v| mirror[v]);
            q.reverse();
            cage.quads.push(q);
        }
        for (name, row) in builder.paths.clone() {
            if builder
                .paths
                .insert(
                    format!("mirror.{name}"),
                    row.iter().map(|&i| mirror[i]).collect(),
                )
                .is_some()
            {
                return Err("reserved mirror path name".into());
            }
        }
    }
    if spec
        .face_budget
        .is_some_and(|limit| cage.quads.len() > limit)
    {
        return Err(format!(
            "flow needs {} faces, reduce steps or sample counts",
            cage.quads.len()
        ));
    }
    cage.info = json!({"method":"flow","paths":builder.paths,"bands":ranges,"anchors":locked});
    orient(&mut cage, spec.flip)?;
    cage.validate()?;
    if spec.relax > 8 {
        return Err("flow relax must be 0..8".into());
    }
    if spec.relax > 0 {
        let neighbors = cage.neighbors();
        for _ in 0..spec.relax {
            let before = cage.points.clone();
            for (i, links) in neighbors.iter().enumerate() {
                if locked.contains(&i) || links.len() != 4 {
                    continue;
                }
                let sum = links.iter().fold([0.; 3], |p, &j| add(p, before[j]));
                cage.points[i] = lerp(before[i], mul(sum, 0.25), 0.35);
            }
        }
    }
    Ok(cage)
}

pub(crate) fn surface(mesh: &mut Mesh, r: &Value) -> Result<Value, String> {
    if r.get("points").is_some() || r.get("polygons").is_some() {
        return Err("choose flow or explicit points and polygons".into());
    }
    let mut request = r.clone();
    let mut flow = request.as_object_mut().unwrap().remove("flow").unwrap();
    let fields = flow.as_object_mut().ok_or("expected a flow object")?;
    let mut existing = BTreeMap::<String, Vec<u64>>::new();
    if let Some(value) = fields.remove("existing") {
        if r.get("object").is_none() || r["mode"] != "append" {
            return Err("existing flow paths require object and mode append".into());
        }
        existing =
            serde_json::from_value(value).map_err(|_| "expected existing paths of vertex IDs")?;
        for (name, ids) in &existing {
            if fields.get("counts").is_some_and(|v| v.get(name).is_some()) {
                return Err(format!("cannot resample existing path {name}"));
            }
            let paths = fields
                .entry("paths")
                .or_insert_with(|| json!({}))
                .as_object_mut()
                .ok_or("expected flow paths")?;
            let points = ids
                .iter()
                .map(|id| {
                    mesh.vertices
                        .get(id)
                        .ok_or_else(|| format!("unknown flow vertex {id}"))
                })
                .collect::<Result<Vec<_>, _>>()?;
            if paths.insert(name.clone(), json!(points)).is_some() {
                return Err(format!("duplicate existing path {name}"));
            }
        }
    }
    let mut cage = compile(mesh, &flow)?;
    request["points"] = json!(cage.points);
    for (name, ids) in existing {
        let row = cage.info["paths"][name].as_array().unwrap();
        for (index, id) in row.iter().zip(ids) {
            let point = &mut request["points"][index.as_u64().unwrap() as usize];
            if point.as_u64().is_some_and(|previous| previous != id) {
                return Err("distinct existing vertices coincide on a flow seam".into());
            }
            *point = json!(id);
        }
    }
    request["polygons"] = json!(cage.quads);
    let mut result = crate::patches::write_surface(mesh, &request, |index| {
        let corners = cage.quads[index];
        let mut labels = Vec::new();
        for (name, row) in cage.info["paths"].as_object().unwrap() {
            for (sample, point) in row.as_array().unwrap().iter().enumerate() {
                if corners.contains(&(point.as_u64().unwrap() as usize)) {
                    labels.push(format!("{name}[{sample}]"));
                }
            }
        }
        let samples = labels.join(", ");
        let positions = corners.map(|i| cage.points[i]);
        format!("flow polygon {index} near {samples} at {positions:?}")
    })?;
    let vertices: Vec<u64> =
        serde_json::from_value(result["vertices"].clone()).map_err(|e| e.to_string())?;
    bind(&mut cage.info, &vertices);
    result["flow"] = cage.info;
    Ok(result)
}
