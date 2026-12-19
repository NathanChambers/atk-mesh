void atkPbr(vec3 n) {
    if (singleSided && !gl_FrontFacing) { discard; }
    if (surfaceUv.z < 0.5) { color = vec4(1.0, 0.0, 1.0, 1.0); return; }
    vec2 coordinates = vec2(surfaceUv.x, 1.0 - surfaceUv.y);
    vec4 texel = hasTexture ? texture(textureImage, coordinates) : vec4(vec3(0.5), 1.0);
    vec3 base = linearRgb(texel.rgb) * linearRgb(surfacePaint);
    float roughness = clamp(hasRoughness ? texture(roughnessImage, coordinates).r : 0.65, 0.045, 1.0);
    float metallic = hasMetallic ? texture(metallicImage, coordinates).r : 0.0;
    vec3 specular = hasSpecular ? texture(specularImage, coordinates).rgb : vec3(0.04);
    n = mappedNormal(n, coordinates);
    vec3 viewDirection = parallelView ? towardCamera : normalize(eye - worldPosition);
    if (!gl_FrontFacing) { n = -n; }
    float pi = 3.141592653589793;
    float alphaSquared = roughness * roughness * roughness * roughness;
    float viewFacing = max(dot(n, viewDirection), 0.0001);
    vec3 f0 = mix(specular, base, metallic);
    vec3 diffuseColor = base * (1.0 - metallic);

    vec2 brdf = texture(scatteringImage, vec2(roughness, viewFacing)).rg;
    float energy = max(brdf.x + brdf.y, 0.0001);
    vec3 compensation = 1.0 + f0 * (1.0 / energy - 1.0);
    vec3 direct = vec3(0.0);
    float lightFacing = dot(n, keyDirectionPbr);
    if (lightFacing > 0.0) {
        vec3 halfway = normalize(keyDirectionPbr + viewDirection);
        float halfwayFacing = max(dot(n, halfway), 0.0);
        float viewHalfway = max(dot(viewDirection, halfway), 0.0);
        float spread = halfwayFacing * halfwayFacing * (alphaSquared - 1.0) + 1.0;
        float distribution = alphaSquared / (pi * spread * spread);
        float visibility = 0.5 / (lightFacing * sqrt(viewFacing * viewFacing * (1.0 - alphaSquared) + alphaSquared) + viewFacing * sqrt(lightFacing * lightFacing * (1.0 - alphaSquared) + alphaSquared));
        vec3 fresnel = f0 + (1.0 - f0) * pow(1.0 - viewHalfway, 5.0);
        vec3 dielectric = specular + (1.0 - specular) * pow(1.0 - viewHalfway, 5.0);
        direct = ((1.0 - dielectric) * diffuseColor / pi + distribution * visibility * fresnel * compensation) * lightFacing * 2.5;
    }

    vec3 singleScatter = f0 * brdf.x + brdf.y;
    vec3 average = f0 + (1.0 - f0) / 21.0;
    vec3 lost = (1.0 - energy) * average;
    vec3 multiScatter = singleScatter * lost / (1.0 - lost);
    vec3 dielectricSingle = specular * brdf.x + brdf.y;
    vec3 dielectricLost = (1.0 - energy) * (specular + (1.0 - specular) / 21.0);
    vec3 diffuse = diffuseColor * (1.0 - dielectricSingle / (1.0 - dielectricLost));
    vec3 reflected = reflect(-viewDirection, n);
    float irradiance = room(n, 1.0);
    float radiance = room(normalize(mix(reflected, n, alphaSquared)), roughness);
    float ao = hasOcclusion ? texture(occlusionImage, coordinates).r : 1.0;
    float specularAo = clamp(pow(viewFacing + ao, exp2(-16.0 * roughness - 1.0)) - 1.0 + ao, 0.0, 1.0);
    vec3 indirect = ao * diffuse * irradiance + specularAo * (radiance * singleScatter + irradiance * multiScatter);
    if (texel.a < alphaCutoff) { discard; }
    color = vec4(displayRgb(direct + indirect), 1.0);
    return;
}
