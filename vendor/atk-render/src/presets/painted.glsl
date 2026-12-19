void atkPainted(bool soft, vec3 n) {
    if (singleSided && !gl_FrontFacing) { discard; }
    if (surfaceUv.z < 0.5) { color = vec4(1.0, 0.0, 1.0, 1.0); return; }
    vec2 uv = vec2(surfaceUv.x, 1.0 - surfaceUv.y);
    vec4 ink = hasTexture ? texture(textureImage, uv) : vec4(1.0);
    if (ink.a < alphaCutoff) { discard; }
    vec3 paint = ink.rgb * surfacePaint;
    if (soft) {
        vec3 facing = gl_FrontFacing ? n : -n;
        float wrap = smoothstep(-0.62, 0.95, dot(facing, keyDirectionPbr));
        vec3 wash = mix(vec3(0.59, 0.60, 0.81), vec3(1.15, 1.10, 1.01), wrap);
        paint *= wash;
    }
    color = vec4(paint, 1.0);
    return;
}
