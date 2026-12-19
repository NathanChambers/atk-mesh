vec3 simpleLit(vec3 base, vec3 paint, vec3 n, vec3 light, float ao, float ambient, float ev) {
    vec3 sky = mix(vec3(0.22, 0.19, 0.17), vec3(0.48, 0.53, 0.60), n.y * 0.5 + 0.5);
    vec3 lighting = sky * ambient * ao + vec3(0.78 * max(dot(n, light), 0.0));
    return clamp(base * paint * sqrt(lighting * exp2(ev)), 0.0, 1.0);
}
