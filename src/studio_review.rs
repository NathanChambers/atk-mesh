use super::{Canvas, Mesh, View};
use crate::projection::Camera;
use serde_json::json;

pub(super) const SIZE: usize = 1024;

pub(super) struct Rig {
    light: Camera,
    depth: Vec<f64>,
    pub floor: f64,
}

impl Rig {
    pub fn new(mesh: &Mesh, view: &View, light: [f64; 3]) -> Result<Option<Self>, String> {
        let mut low = [f64::INFINITY; 3];
        let mut high = [f64::NEG_INFINITY; 3];
        for (id, p) in &mesh.vertices {
            if view.visibility.includes_vertex(id) {
                for axis in 0..3 {
                    low[axis] = low[axis].min(p[axis]);
                    high[axis] = high[axis].max(p[axis]);
                }
            }
        }
        if !low[1].is_finite() {
            return Ok(None);
        }
        let center: [f64; 3] = std::array::from_fn(|i| (low[i] + high[i]) * 0.5);
        let span = (0..3)
            .map(|i| (high[i] - low[i]).powi(2))
            .sum::<f64>()
            .sqrt()
            .max(1e-6);
        let light = Camera::parse(&json!({"width":SIZE,"height":SIZE,"center":center,
            "yaw":light[0].atan2(light[2]).to_degrees(),"pitch":light[1].asin().to_degrees(),
            "zoom":790.0/span}))?;
        let mut map = Canvas {
            width: SIZE,
            height: SIZE,
            pixels: vec![0; SIZE * SIZE * 3],
            depths: vec![f64::NEG_INFINITY; SIZE * SIZE],
            face_ids: vec![0; SIZE * SIZE],
            occupied: vec![false; SIZE * SIZE],
        };
        for (id, face) in &mesh.faces {
            if !view.visibility.includes_vertex(&face[0])
                || mesh
                    .face_textures
                    .get(id)
                    .is_some_and(|name| mesh.textures[name].opacity.unwrap_or(1.0) < 0.5)
            {
                continue;
            }
            for [a, b, c] in crate::normals::triangles(mesh, face) {
                let point = |i: usize| light.project(mesh.vertices[&face[i]]);
                map.triangle([point(a)?, point(b)?, point(c)?], *id, |_, _| Some([0; 3]));
            }
        }
        Ok(Some(Self {
            light,
            depth: map.depths,
            floor: low[1],
        }))
    }

    pub fn visibility(&self, position: [f64; 3], normal: [f64; 3]) -> f64 {
        let Ok([x, y, z]) = self.light.project(position) else {
            return 1.0;
        };
        if x < 1. || y < 1. || x >= SIZE as f64 - 1. || y >= SIZE as f64 - 1. {
            return 1.0;
        }
        let mut blocked = 0;
        // Compare each tap against the receiver plane to avoid striping on oblique panels.
        let slope = super::dot(normal, self.light.forward);
        if slope.abs() < 1e-5 {
            return 1.0;
        }
        let dx = -super::dot(normal, self.light.right) / slope;
        let dy = super::dot(normal, self.light.up) / slope;
        for row in y as usize - 1..=y as usize + 1 {
            for col in x as usize - 1..=x as usize + 1 {
                let offset = dx * (col as f64 + 0.5 - x) + dy * (row as f64 + 0.5 - y);
                let threshold = z + (offset + 0.55) / self.light.pixels_per_unit;
                blocked += usize::from(self.depth[row * SIZE + col] > threshold);
            }
        }
        1.0 - blocked as f64 / 9.0
    }

    pub fn finish(&self, view: &View, canvas: &mut Canvas) {
        let w = canvas.width;
        for (i, pixel) in canvas.pixels.chunks_exact_mut(3).enumerate() {
            if canvas.occupied[i] {
                continue;
            }
            let (origin, dir) = view
                .camera
                .ray([(i % w) as f64 + 0.5, (i / w) as f64 + 0.5]);
            let mut level = 184.;
            if dir[1] < -0.001 {
                let t = (self.floor - origin[1]) / dir[1];
                let point = std::array::from_fn(|k| origin[k] + t * dir[k]);
                level = 103. + 81. * self.visibility(point, [0., 1., 0.]);
            }
            pixel.fill(level as u8);
        }
        // Blend across high-contrast stair steps only. Leave flat spans unchanged.
        let src = canvas.pixels.clone();
        let luma = |i: usize| src[i * 3] as i32 + 2 * src[i * 3 + 1] as i32 + src[i * 3 + 2] as i32;
        for y in 1..canvas.height - 1 {
            for x in 1..w - 1 {
                let i = y * w + x;
                let dx = (luma(i - 1) - luma(i + 1)).abs();
                let dy = (luma(i - w) - luma(i + w)).abs();
                if dx.min(dy) < 64 {
                    continue;
                }
                for k in 3 * i..3 * i + 3 {
                    canvas.pixels[k] = ((4 * src[k] as u16
                        + src[k - 3] as u16
                        + src[k + 3] as u16
                        + src[k - 3 * w] as u16
                        + src[k + 3 * w] as u16
                        + 4)
                        / 8) as u8;
                }
            }
        }
    }
}
