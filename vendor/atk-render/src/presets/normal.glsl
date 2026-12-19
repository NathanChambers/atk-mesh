vec3 mappedNormal(vec3 n, vec2 coordinates) {
    vec3 dpdx = dFdx(worldPosition);
    vec3 dpdy = dFdy(worldPosition);
    vec2 duvdx = dFdx(surfaceUv.xy);
    vec2 duvdy = dFdy(surfaceUv.xy);
    float determinant = duvdx.x * duvdy.y - duvdx.y * duvdy.x;
    if (hasNormal && abs(determinant) > 0.000000000001) {
        vec3 rawTangent = (dpdx * duvdy.y - dpdy * duvdx.y) / determinant;
        vec3 rawBitangent = (dpdy * duvdx.x - dpdx * duvdy.x) / determinant;
        vec3 tangent = normalize(rawTangent - n * dot(n, rawTangent));
        float handedness = dot(cross(n, tangent), rawBitangent) < 0.0 ? -1.0 : 1.0;
        vec3 bitangent = cross(n, tangent) * handedness;
        vec3 mapped = normalize(texture(normalImage, coordinates).xyz * 2.0 - 1.0);
        n = normalize(tangent * mapped.x + bitangent * mapped.y + n * mapped.z);
    }
    return n;
}
