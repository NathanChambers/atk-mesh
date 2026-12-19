void atkUnlit(vec3 n) {
    if (surfaceUv.z < 0.5) { color = vec4(1.0, 0.0, 1.0, 1.0); return; }
    if (hasTexture) {
        ivec2 size = textureSize(textureImage, 0);
        ivec2 pixel = ivec2(fract(surfaceUv.xy) * vec2(size));
        vec4 texel = texelFetch(textureImage, ivec2(pixel.x, size.y - 1 - pixel.y), 0);
        if (texel.a < alphaCutoff) { discard; }
        color = vec4(texel.rgb * surfacePaint, 1.0);
    } else { color = vec4(vec3(128.0 / 255.0), 1.0); }
    return;
}
