//! Assemble full, opaque frames encoded by image-webp into a looping WebP.
fn u24(out: &mut Vec<u8>, n: usize) {
    out.extend_from_slice(&(n as u32).to_le_bytes()[..3]);
}
fn chunk(out: &mut Vec<u8>, tag: &[u8; 4], payload: &[u8]) {
    out.extend(tag);
    out.extend((payload.len() as u32).to_le_bytes());
    out.extend(payload);
    if payload.len() % 2 == 1 {
        out.push(0);
    }
}
pub(super) fn animation(
    pixels: &[u8],
    width: usize,
    height: usize,
    frames: usize,
    seconds: f64,
) -> Result<Vec<u8>, String> {
    let mut body = b"WEBP".to_vec();
    let mut flags = vec![2, 0, 0, 0];
    u24(&mut flags, width - 1);
    u24(&mut flags, height - 1);
    chunk(&mut body, b"VP8X", &flags);
    chunk(&mut body, b"ANIM", &[0; 6]);
    let tick = seconds * 1000. / frames as f64;
    if !(1.0..=16777215.).contains(&tick) {
        return Err("invalid WebP frame duration".into());
    }
    for (i, rgb) in pixels.chunks_exact(width * height * 3).enumerate() {
        let mut encoded = Vec::new();
        image_webp::WebPEncoder::new(&mut encoded)
            .encode(
                rgb,
                width as u32,
                height as u32,
                image_webp::ColorType::Rgb8,
            )
            .map_err(|e| e.to_string())?;
        if encoded.get(12..16) != Some(b"VP8L") {
            return Err("expected a lossless WebP frame".into());
        }
        let mut frame = vec![0; 6];
        u24(&mut frame, width - 1);
        u24(&mut frame, height - 1);
        u24(
            &mut frame,
            ((tick * (i + 1) as f64).round() - (tick * i as f64).round()) as usize,
        );
        frame.push(2);
        frame.extend(&encoded[12..]);
        chunk(&mut body, b"ANMF", &frame);
    }
    let mut data = vec![];
    chunk(&mut data, b"RIFF", &body);
    Ok(data)
}
