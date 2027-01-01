use std::sync::LazyLock;

static ROOM: LazyLock<Vec<u8>> = LazyLock::new(|| lookup(0));
static DFG: LazyLock<Vec<u8>> = LazyLock::new(|| lookup(1));

fn lookup(index: usize) -> Vec<u8> {
    let line = include_str!("../web/studio.js").lines().nth(index).unwrap();
    let encoded = line.split_once('\'').unwrap().1.split_once('\'').unwrap().0;
    crate::base64::decode(encoded).unwrap()
}

pub fn scattering(roughness: f64, facing: f64) -> [f64; 2] {
    let x = (roughness * 16.0 - 0.5).clamp(0.0, 15.0);
    let y = (facing * 16.0 - 0.5).clamp(0.0, 15.0);
    let data = &*DFG;
    std::array::from_fn(|channel| {
        let row = |j: usize| {
            let offset = 32 * j + channel;
            let a = data[offset + 2 * x as usize] as f64;
            let b = data[offset + 2 * x.ceil() as usize] as f64;
            a + (b - a) * x.fract()
        };
        let a = row(y as usize);
        (a + (row(y.ceil() as usize) - a) * y.fract()) / 255.0
    })
}

pub fn linear(value: f64) -> f64 {
    if value <= 0.04045 {
        return value / 12.92;
    }
    ((value + 0.055) / 1.055).powf(2.4)
}

pub fn srgb(linear: f64) -> f64 {
    if linear <= 0.0031308 {
        return 12.92 * linear;
    }
    1.055 * linear.powf(1.0 / 2.4) - 0.055
}

// Six log-encoded PMREM levels, equirectangular, stacked vertically.
pub fn room([x, y, z]: [f64; 3], roughness: f64) -> f64 {
    let u = (x.atan2(z) / std::f64::consts::TAU + 0.5) * 256.0 + 255.5;
    let v =
        ((y.clamp(-1.0, 1.0).asin() / std::f64::consts::PI + 0.5) * 128.0 - 0.5).clamp(0.0, 127.0);
    let lod = 5.0 * roughness * (2.0 - roughness);
    let mix = |a: f64, b: f64, t: f64| a + t * (b - a);
    let level = |index: usize| {
        let row = |j: usize| {
            let offset = (index * 128 + j) * 256;
            let data = &*ROOM;
            let a = data[offset + u as usize % 256];
            let b = data[offset + (u as usize + 1) % 256];
            mix(a as f64, b as f64, u.fract())
        };
        let value = mix(row(v as usize), row(v.ceil() as usize), v.fract());
        (value * (5.0 / 255.0)).exp2() - 1.0
    };
    mix(level(lod as usize), level(lod.ceil() as usize), lod.fract())
}

pub fn display(rgb: [f64; 3]) -> [u8; 3] {
    let [r, g, b] = rgb.map(|v| v / 0.6);
    let [r, g, b] = [
        0.59719 * r + 0.35458 * g + 0.04823 * b,
        0.07600 * r + 0.90834 * g + 0.01566 * b,
        0.02840 * r + 0.13383 * g + 0.83777 * b,
    ]
    .map(|v| (v * (v + 0.0245786) - 0.000090537) / (v * (0.983729 * v + 0.432951) + 0.238081));
    [
        1.60475 * r - 0.53108 * g - 0.07367 * b,
        -0.10208 * r + 1.10813 * g - 0.00605 * b,
        -0.00327 * r - 0.07276 * g + 1.07602 * b,
    ]
    .map(|v| {
        let v = v.clamp(0.0, 1.0);
        let encoded = srgb(v);
        (255.0 * encoded).round() as u8
    })
}
