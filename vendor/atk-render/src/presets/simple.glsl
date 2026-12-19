void atkSimple(vec3 n) {
    if (singleSided && !gl_FrontFacing) { discard; }
    vec2 coordinates = vec2(surfaceUv.x, 1.0 - surfaceUv.y);
    vec4 texel = hasTexture ? texture(textureImage, coordinates) : vec4(1.0);
    n = mappedNormal(n, coordinates);
    if (!gl_FrontFacing) { n = -n; }
    if (texel.a < alphaCutoff) { discard; }
    float ao = hasOcclusion ? texture(occlusionImage, coordinates).r : 1.0;
    color = vec4(simpleLit(texel.rgb, surfacePaint, n, keyDirectionPbr, ao, environmentIntensity, exposure), 1.0);
    return;
}
