#version 300 es
precision highp float;
precision highp int;
uniform highp sampler2D sceneMap;
uniform highp sampler2D originalMap;
uniform highp sampler2D normalMap;
uniform highp sampler2D depthMap;
uniform highp sampler2D objectMap;
uniform highp sampler2D materialMap;
uniform mat4 projection;
out vec4 resultColor;

float distanceAt(ivec2 p) {
    float z = texelFetch(depthMap,p,0).r * 2.0 - 1.0;
    return (projection[3][2] - z * projection[3][3]) / (projection[2][2] - z * projection[2][3]);
}

vec3 compose(ivec2 p) {
    ivec2 size = textureSize(sceneMap,0);
    vec3 screen = vec3(gl_FragCoord.xy,0.0);
    vec3 uv = vec3(screen.xy / vec2(size),0.0);
    vec3 base = texelFetch(sceneMap,p,0).rgb;
    vec3 original = texelFetch(originalMap,p,0).rgb;
    vec4 surface = texelFetch(normalMap,p,0);
    vec3 coverage = vec3(surface.a);
    vec3 normal = surface.rgb * 2.0 - 1.0;
    vec3 depth = vec3(distanceAt(p));
    vec3 objectId = texelFetch(objectMap,p,0).rgb;
    vec3 materialId = texelFetch(materialMap,p,0).rgb;
    vec3 depthEdge = vec3(0.0), normalEdge = vec3(0.0), silhouette = vec3(0.0);
    vec3 objectEdge = vec3(0.0), materialEdge = vec3(0.0);
    vec3 blur = base;
    for (int y=-1; y<=1; ++y) {
        for (int x=-1; x<=1; ++x) {
            if (x==0 && y==0) continue;
            ivec2 q = clamp(p + ivec2(x,y) * PASS_RADIUS, ivec2(0), size-1);
            blur += texelFetch(sceneMap,q,0).rgb;
            vec4 other = texelFetch(normalMap,q,0);
            silhouette = max(silhouette,vec3(abs(other.a-surface.a)));
            if (surface.a < 0.5 || other.a < 0.5) continue;
            float neighbor = distanceAt(q);
            float delta = abs(neighbor-depth.x) / max(0.0001,max(abs(neighbor),abs(depth.x)));
            depthEdge = max(depthEdge,vec3(delta));
            normalEdge = max(normalEdge,vec3(1.0-clamp(dot(normalize(normal),normalize(other.rgb*2.0-1.0)),0.0,1.0)));
            if (objectId != texelFetch(objectMap,q,0).rgb) objectEdge = vec3(1.0);
            if (materialId != texelFetch(materialMap,q,0).rgb) materialEdge = vec3(1.0);
        }
    }
    blur /= 9.0;
    GRAPH_BODY
}
void main() {
    ivec2 p = ivec2(gl_FragCoord.xy);
    resultColor = vec4(compose(p),texelFetch(sceneMap,p,0).a);
}
