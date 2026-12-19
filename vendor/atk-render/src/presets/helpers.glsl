vec3 linearRgb(vec3 c) {
    return mix(pow((c + 0.055) / 1.055, vec3(2.4)), c / 12.92, lessThanEqual(c, vec3(0.04045)));
}

vec3 displayRgb(vec3 rgb) {
    mat3 inputMatrix = mat3(0.59719, 0.076, 0.02840, 0.35458, 0.90834, 0.13383, 0.04823, 0.01566, 0.83777);
    mat3 outputMatrix = mat3(1.60475, -0.10208, -0.00327, -0.53108, 1.10813, -0.07276, -0.07367, -0.00605, 1.07602);
    vec3 v = inputMatrix * (rgb * exp2(exposure) / 0.6);
    vec3 fit = (v * (v + 0.0245786) - 0.000090537) / (v * (0.983729 * v + 0.432951) + 0.238081);
    vec3 c = clamp(outputMatrix * fit, 0.0, 1.0);
    return mix(1.055 * pow(c, vec3(1.0 / 2.4)) - 0.055, c * 12.92, lessThanEqual(c, vec3(0.0031308)));
}

float room(vec3 ray, float roughness) {
    float u = 0.5 + atan(ray.x, ray.z) / 6.28318530718;
    float v = clamp(0.5 + asin(clamp(ray.y, -1.0, 1.0)) / 3.14159265359, 0.5/128.0, 127.5/128.0);
    float lod = 5.0 * roughness * (2.0 - roughness);
    float a = texture(studioImage, vec2(u, (floor(lod) + v) / 6.0)).r;
    float b = texture(studioImage, vec2(u, (ceil(lod) + v) / 6.0)).r;
    return (mix(exp2(5.0*a), exp2(5.0*b), fract(lod)) - 1.0) * environmentIntensity;
}
