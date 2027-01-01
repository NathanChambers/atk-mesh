use crate::{normals::unit, projection::dot, uv::Texture};
use std::collections::BTreeMap;

pub(super) struct Gradients {
    dx: [f64; 3],
    dy: [f64; 3],
}

impl Gradients {
    pub fn new(points: [[f64; 3]; 3], uv: [[f64; 2]; 3], perspective: bool) -> Self {
        let [a, b, c] = points;
        let det = (b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1]);
        let weighted = std::array::from_fn::<_, 3, _>(|i| {
            let q = if perspective { points[i][2] } else { 1.0 };
            [uv[i][0] * q, uv[i][1] * q, q]
        });
        let dx = std::array::from_fn(|k| {
            ((weighted[1][k] - weighted[0][k]) * (c[1] - a[1])
                - (weighted[2][k] - weighted[0][k]) * (b[1] - a[1]))
                / det
        });
        let dy = std::array::from_fn(|k| {
            ((weighted[2][k] - weighted[0][k]) * (b[0] - a[0])
                - (weighted[1][k] - weighted[0][k]) * (c[0] - a[0]))
                / det
        });
        Self { dx, dy }
    }

    pub fn lod(&self, uv: [f64; 2], q: f64, dimensions: [f64; 2]) -> f64 {
        let length = |gradient: [f64; 3]| {
            let du = (gradient[0] - uv[0] * gradient[2]) * dimensions[0] / q;
            let dv = (gradient[1] - uv[1] * gradient[2]) * dimensions[1] / q;
            du.hypot(dv)
        };
        length(self.dx).max(length(self.dy)).max(1.0).log2()
    }
}

struct Level {
    width: usize,
    height: usize,
    pixels: Vec<u8>,
}

impl Level {
    fn downsample(&self) -> Self {
        let width = (self.width / 2).max(1);
        let height = (self.height / 2).max(1);
        let mut pixels = Vec::with_capacity(width * height * 4);
        for y in 0..height {
            for x in 0..width {
                let mut sum = [0u32; 4];
                let mut count = 0;
                for sy in y * self.height / height..(y + 1) * self.height / height {
                    for sx in x * self.width / width..(x + 1) * self.width / width {
                        for (channel, value) in sum.iter_mut().enumerate() {
                            *value += self.pixels[4 * (sy * self.width + sx) + channel] as u32;
                        }
                        count += 1;
                    }
                }
                pixels.extend(sum.map(|value| ((value + count / 2) / count) as u8));
            }
        }
        Self {
            width,
            height,
            pixels,
        }
    }

    fn bilinear(&self, uv: [f64; 2]) -> [f64; 4] {
        let x = uv[0].rem_euclid(1.0) * self.width as f64 - 0.5;
        let y = (1.0 - uv[1].rem_euclid(1.0)) * self.height as f64 - 0.5;
        let mut color = [0.0; 4];
        for (dy, wy) in [(0, 1.0 - (y - y.floor())), (1, y - y.floor())] {
            for (dx, wx) in [(0, 1.0 - (x - x.floor())), (1, x - x.floor())] {
                let sx = (x.floor() as isize + dx).rem_euclid(self.width as isize) as usize;
                let sy = (y.floor() as isize + dy).rem_euclid(self.height as isize) as usize;
                let offset = (sy * self.width + sx) * 4;
                for (channel, value) in color.iter_mut().enumerate() {
                    *value += wx * wy * f64::from(self.pixels[offset + channel]) / 255.0;
                }
            }
        }
        color
    }
}

pub(super) struct Prepared {
    pub dimensions: [f64; 2],
    pub double_sided: bool,
    linear: bool,
    alpha_cutoff: Option<f64>,
    maps: BTreeMap<String, Vec<Level>>,
}

impl Prepared {
    pub fn new(texture: &Texture) -> Result<Self, String> {
        let linear = texture.filter == Some(crate::uv::Filter::Linear);
        let mut maps = BTreeMap::new();
        for name in ["base_color", "normal", "roughness", "metallic", "specular", "occlusion"] {
            if name == "occlusion" && !texture.maps.contains_key(name) {
                continue;
            }
            let pixels = crate::texture_channels::map_pixels(texture, name)?;
            let mut levels = vec![Level {
                width: texture.width,
                height: texture.height,
                pixels,
            }];
            if linear {
                while levels
                    .last()
                    .is_some_and(|level| level.width > 1 || level.height > 1)
                {
                    let level = levels.last().unwrap().downsample();
                    levels.push(level);
                }
            }
            maps.insert(name.into(), levels);
        }
        Ok(Self {
            dimensions: [texture.width as f64, texture.height as f64],
            double_sided: texture.double_sided,
            alpha_cutoff: texture.alpha_cutoff,
            linear,
            maps,
        })
    }

    fn sample(&self, name: &str, uv: [f64; 2], lod: f64) -> [f64; 4] {
        let levels = &self.maps[name];
        let base = &levels[0];
        if !self.linear || (base.width == 1 && base.height == 1) {
            let index = crate::uv::texel_offset(base.width, base.height, uv);
            return std::array::from_fn(|axis| f64::from(base.pixels[index + axis]) / 255.0);
        }
        let lod = lod.clamp(0.0, (levels.len() - 1) as f64);
        let a = levels[lod.floor() as usize].bilinear(uv);
        if lod.fract() == 0.0 {
            return a;
        }
        let b = levels[lod.ceil() as usize].bilinear(uv);
        std::array::from_fn(|axis| a[axis] + (b[axis] - a[axis]) * lod.fract())
    }

    pub fn masked(&self, uv: [f64; 2], lod: f64) -> bool {
        self.alpha_cutoff
            .is_some_and(|cutoff| self.sample("base_color", uv, lod)[3] < cutoff)
    }
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

pub(super) fn frame(points: [[f64; 3]; 3], uvs: [[f64; 2]; 3]) -> Option<[[f64; 3]; 2]> {
    let a: [f64; 3] = std::array::from_fn(|axis| points[1][axis] - points[0][axis]);
    let b: [f64; 3] = std::array::from_fn(|axis| points[2][axis] - points[0][axis]);
    let u = [uvs[1][0] - uvs[0][0], uvs[2][0] - uvs[0][0]];
    let v = [uvs[1][1] - uvs[0][1], uvs[2][1] - uvs[0][1]];
    let determinant = u[0] * v[1] - u[1] * v[0];
    if determinant.abs() < 1e-12 {
        return None;
    }
    Some([
        std::array::from_fn(|axis| (a[axis] * v[1] - b[axis] * v[0]) / determinant),
        std::array::from_fn(|axis| (b[axis] * u[0] - a[axis] * u[1]) / determinant),
    ])
}

#[derive(Clone, Copy)]
pub(super) struct Studio {
    yaw: (f64, f64),
    gain: f64,
    pub(super) light: [f64; 3],
    pub(super) key: f64,
    environment: f64,
}

impl Studio {
    // Two broad light panels for reading the curvature of clear skins in tint previews.
    pub(super) fn clear_surface(self, normal: [f64; 3], view: [f64; 3], tint: [u8; 3]) -> [u8; 3] {
        let view = unit(view);
        let alignment = dot(normal, view);
        let [x, y, z]: [f64; 3] = std::array::from_fn(|i| 2.0 * alignment * normal[i] - view[i]);
        let (sin, cos) = self.yaw;
        let horizontal = x * cos - z * sin;
        let overhead = 1.0 - smoothstep(0.045, 0.095, (y - 0.78).abs());
        let side = 1.0 - smoothstep(0.025, 0.055, (horizontal + 0.44).abs());
        let light = (overhead + side * 0.7 + (1.0 - alignment.abs()).powi(5)).clamp(0.0, 1.0);
        tint.map(|channel| {
            let base = f64::from(channel) * 0.42;
            (base + (255.0 - base) * light).round() as u8
        })
    }

    pub(super) fn parse(request: &serde_json::Value) -> Result<Self, String> {
        let angle = request.get("light_yaw").map_or(Ok(0.0), |v| v.as_f64().ok_or("expected light_yaw in degrees"))?;
        let stops = request.get("exposure").map_or(Ok(-0.6), |v| v.as_f64().filter(|x| x.abs() <= 6.).ok_or("exposure must be -6..6 stops"))?;
        let direction = request.get("light_direction").map_or(Ok(128.0), |v| v.as_f64().ok_or("expected light_direction in degrees"))?;
        let environment = request.get("environment_intensity").map_or(Ok(0.5), |v| v.as_f64().filter(|x| (0.0..=3.0).contains(x)).ok_or("environment_intensity must be 0..3"))?;
        let (s, c) = angle.to_radians().sin_cos();
        let (y, x) = direction.to_radians().sin_cos();
        let light = [0.8*x*c + 0.6*s, 0.8*y, 0.6*c - 0.8*x*s];
        Ok(Self { key: 1.0, yaw: (s,c), gain: stops.exp2(), light, environment })
    }
}

pub(super) fn shade(
    material: Option<&Prepared>,
    uv: [f64; 2],
    lod: f64,
    paint: [f64; 3],
    linear_paint: bool,
    normal: [f64; 3],
    frame: Option<[[f64; 3]; 2]>,
    view: [f64; 3],
    back_facing: bool,
    studio: Studio,
) -> [u8; 3] {
    let sample = |name: &str, default: [f64; 3]| {
        material.map_or(default, |material| {
            let rgba = material.sample(name, uv, lod);
            [rgba[0], rgba[1], rgba[2]]
        })
    };
    let base = sample("base_color", if linear_paint { [1.0; 3] } else { [0.5; 3] });
    let tint = if linear_paint { paint } else { paint.map(studio::linear) };
    let base: [f64; 3] = std::array::from_fn(|axis| studio::linear(base[axis]) * tint[axis]);
    let roughness = sample("roughness", [0.65; 3])[0].clamp(0.045, 1.0);
    let metallic = sample("metallic", [0.0; 3])[0];
    let specular = sample("specular", [0.04; 3]);
    let mut n = normal;
    if let Some([t, b]) = frame {
        let tangent = unit(std::array::from_fn(|axis| {
            t[axis] - normal[axis] * dot(t, normal)
        }));
        let hand = if dot(cross(normal, tangent), b) < 0.0 {
            -1.0
        } else {
            1.0
        };
        let bitangent = cross(normal, tangent).map(|value| value * hand);
        let mapped = unit(sample("normal", [0.5, 0.5, 1.0]).map(|value| value * 2.0 - 1.0));
        n = unit(std::array::from_fn(|axis| {
            tangent[axis] * mapped[0] + bitangent[axis] * mapped[1] + normal[axis] * mapped[2]
        }));
    }
    let view = unit(view);
    if back_facing {
        n = n.map(|value| -value);
    }
    let pi = std::f64::consts::PI;
    let alpha_squared = roughness.powi(4);
    let view_facing = dot(n, view).max(0.0001);
    let f0: [f64; 3] =
        std::array::from_fn(|axis| specular[axis] * (1.0 - metallic) + base[axis] * metallic);
    let diffuse_color = base.map(|channel| channel * (1.0 - metallic));

    let [scale, bias] = studio::scattering(roughness, view_facing);
    let energy = (scale + bias).max(0.0001);
    let mut direct = [0.0; 3];
    let light = studio.light;
    let light_facing = dot(n, light);
    if light_facing > 0.0 {
        let halfway = unit(std::array::from_fn(|axis| light[axis] + view[axis]));
        let halfway_facing = dot(n, halfway).max(0.0);
        let view_halfway = dot(view, halfway).max(0.0);
        let spread = halfway_facing * halfway_facing * (alpha_squared - 1.0) + 1.0;
        let distribution = alpha_squared / (pi * spread * spread);
        let visibility = 0.5
            / (light_facing
                * (view_facing * view_facing * (1.0 - alpha_squared) + alpha_squared).sqrt()
                + view_facing
                    * (light_facing * light_facing * (1.0 - alpha_squared) + alpha_squared).sqrt());
        for axis in 0..3 {
            let fresnel = f0[axis] + (1.0 - f0[axis]) * (1.0 - view_halfway).powi(5);
            let dielectric = specular[axis] + (1.0 - specular[axis]) * (1.0 - view_halfway).powi(5);
            let compensation = 1.0 + f0[axis] * (1.0 / energy - 1.0);
            let reflectance = (1.0 - dielectric) * diffuse_color[axis] / pi
                + distribution * visibility * fresnel * compensation;
            direct[axis] += reflectance * light_facing * 2.5;
        }
    }

    let mut reflected = std::array::from_fn(|i| 2.0 * dot(n, view) * n[i] - view[i]);
    for i in 0..3 {
        reflected[i] += (n[i] - reflected[i]) * alpha_squared;
    }
    let ao = material.filter(|m| m.maps.contains_key("occlusion"))
        .map_or(1.0, |m| m.sample("occlusion", uv, lod)[0]);
    let irradiance = studio::room(n, 1.0) * studio.environment;
    let radiance = studio::room(unit(reflected), roughness) * studio.environment;
    let specular_ao = ((view_facing + ao).powf((-16.0 * roughness - 1.0).exp2()) - 1.0 + ao).clamp(0.0, 1.0);
    let linear = std::array::from_fn(|axis| {
        let lost = |f: f64| (1.0 - energy) * (f + (1.0 - f) / 21.0);
        let single = f0[axis] * scale + bias;
        let multiple = single * lost(f0[axis]) / (1.0 - lost(f0[axis]));
        let dielectric = (specular[axis] * scale + bias) / (1.0 - lost(specular[axis]));
        let diffuse = diffuse_color[axis] * (1.0 - dielectric);
        let indirect = ao * diffuse * irradiance + specular_ao * (radiance * single + irradiance * multiple);
        (direct[axis] * studio.key + indirect) * studio.gain
    });
    studio::display(linear)
}

#[path = "studio.rs"]
mod studio;
pub(super) use studio::srgb;

fn smoothstep(edge0: f64, edge1: f64, value: f64) -> f64 {
    let t = ((value - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
