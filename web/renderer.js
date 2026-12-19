import { buildMeshData, cameraMatrix, measureMesh, orthographic, perspective } from './geometry.js';
import { boneDisplayPoints } from './animation.js';

import studioPixels, { dfg } from './studio.js';

const attachmentColor = [65, 154, 66];
const textureChannels = ['normal', 'roughness', 'metallic', 'specular', 'occlusion'];

function inlinePixels(data) {
    if (Uint8Array.fromBase64) { return Uint8Array.fromBase64(data); }
    const binary = atob(data);
    const bytes = new Uint8Array(binary.length);
    for (let i = 0; i < binary.length; i++) { bytes[i] = binary.charCodeAt(i); }
    return bytes;
}

function matchesTexture(previous, next) {
    return next && previous.width === next.width && previous.height === next.height &&
        previous.filter === next.filter && previous.double_sided === next.double_sided &&
        previous.opacity === next.opacity && previous.alpha_cutoff === next.alpha_cutoff &&
        sameImage(previous.rgba_base64, next.rgba_base64) &&
        textureChannels.every(channel => sameImage(previous.maps?.[channel], next.maps?.[channel]));
}

function sameImage(a, b) {
    return a === b || (typeof a?.file === 'string' && a.file === b?.file);
}
const guideColors = {
    joint: [155, 108, 220],
    edge_flow: [38, 116, 225],
    crisp_transition: [220, 64, 34],
    blended_transition: [220, 146, 30],
    attachment_footprint: attachmentColor,
    attachment_axis: attachmentColor,
};

function formGuideSamples(guide) {
    const points = guide.points;
    const len = points.length;
    if (guide.interpolation !== 'spline' || len < 3) { return points; }

    const samples = [];
    const count = guide.closed ? len : len - 1;
    for (let index = 0; index < count; index++) {
        const a = points[guide.closed ? (index + len - 1) % len : Math.max(index - 1, 0)];
        const b = points[index];
        const c = points[(index + 1) % len];
        const d = points[guide.closed ? (index + 2) % len : Math.min(index + 2, len - 1)];
        for (let step = 0; step < 8; step++) {
            const t = step / 8;
            samples.push(b.map((start, axis) => {
                const end = c[axis];
                const startTangent = (end - a[axis]) * 0.5;
                const endTangent = (d[axis] - start) * 0.5;
                return ((2 * start - 2 * end + startTangent + endTangent) * t ** 3)
                    + ((3 * end - 3 * start - 2 * startTangent - endTangent) * t ** 2)
                    + startTangent * t + start;
            }));
        }
    }
    if (!guide.closed) { samples.push(points[len - 1]); }
    return samples;
}

const vertexSource = `#version 300 es
in vec3 position;
in vec3 normal;
in vec3 faceColor;
in vec3 objectColor;
in vec3 collectionColor;
in vec3 uvCoordinate;
in vec3 vertexColor;
uniform mat4 projection;
uniform mat4 camera;
uniform highp int mode;
uniform vec2 viewportSize;
out vec3 surfaceNormal;
out vec3 worldPosition;
out vec3 surfaceColor;
out vec3 surfaceObjectColor;
out vec3 surfaceCollectionColor;
out vec3 surfaceUv;
out vec3 surfacePaint;
void main() {
    surfaceNormal = normal;
    worldPosition = position;
    surfaceColor = faceColor;
    surfaceObjectColor = objectColor;
    surfaceCollectionColor = collectionColor;
    surfaceUv = uvCoordinate;
    surfacePaint = vertexColor;
    gl_Position = projection * camera * vec4(position, 1.0);
    // Arrow wing vertices carry the axis base in normal and the wing side in uvCoordinate.x.
    if (mode == 6 && uvCoordinate.x != 0.0) {
        vec4 base = projection * camera * vec4(normal, 1.0);
        if (base.w > 0.0 && gl_Position.w > 0.0) {
            vec2 delta = (gl_Position.xy / gl_Position.w - base.xy / base.w) * viewportSize * 0.5;
            float span = length(delta);
            if (span > 1.0) {
                vec2 direction = delta / span;
                vec2 wing = -direction + uvCoordinate.x * 0.5 * vec2(-direction.y, direction.x);
                gl_Position.xy += wing * min(6.0, span * 0.4) * 2.0 / viewportSize * gl_Position.w;
            }
        }
    }
    gl_PointSize = 8.0;
}`;

const fragmentSource = style => `#version 300 es
precision highp float;
in vec3 surfaceNormal;
in vec3 worldPosition;
in vec3 surfaceColor;
in vec3 surfaceObjectColor;
in vec3 surfaceCollectionColor;
in vec3 surfaceUv;
in vec3 surfacePaint;
uniform sampler2D textureImage;
uniform bool singleSided;
uniform bool hasTexture;
uniform float alphaCutoff;
uniform sampler2D normalImage;
uniform sampler2D roughnessImage;
uniform sampler2D metallicImage;
uniform sampler2D specularImage;
uniform bool hasNormal;
uniform bool hasRoughness;
uniform bool hasMetallic;
uniform bool hasSpecular;
uniform sampler2D occlusionImage;
uniform bool hasOcclusion;
uniform sampler2D studioImage;
uniform sampler2D scatteringImage;
uniform vec3 keyDirectionPbr;
uniform float environmentIntensity;
uniform float exposure;
uniform bool parallelView;
uniform vec3 eye;
uniform highp int mode;
uniform bool showGrid;
uniform vec3 groundCenter;
uniform float groundRadius;
uniform int surfaceMode;
${style ? 'uniform int styleSlot;\n' + style.source : ''}
uniform vec3 towardCamera;
uniform vec2 depthRange;
out vec4 color;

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

void main() {
    vec3 background = vec3(0.090, 0.102, 0.125);
    if (mode == 3) {
        color = vec4(0.35, 0.82, 1.0, 1.0);
        return;
    }
    if (mode == 4) {
        if (length(gl_PointCoord - vec2(0.5)) > 0.5) { discard; }
        color = vec4(1.0, 0.76, 0.35, 1.0);
        return;
    }
    if (mode == 6) {
        color = vec4(surfaceColor, 1.0);
        return;
    }
    if (mode == 5) {
        color = vec4(0.49, 0.57, 0.68, 1.0);
        return;
    }
    if (mode == 2) {
        color = vec4(0.12, 0.17, 0.22, 1.0);
        return;
    }
    if (mode == 1) {
        vec2 offset = worldPosition.xz - groundCenter.xz;
        float distanceFromModel = length(offset) / groundRadius;
        float contact = exp(-dot(offset, offset) / (groundRadius * groundRadius * 0.24));
        vec3 ground = background + vec3(0.012) * exp(-distanceFromModel * 0.3);
        ground *= 1.0 - contact * 0.48;
        if (showGrid) {
            vec2 coordinates = worldPosition.xz / (groundRadius * 0.25);
            vec2 line = abs(fract(coordinates - 0.5) - 0.5) / max(fwidth(coordinates), vec2(0.0001));
            float grid = 1.0 - min(min(line.x, line.y), 1.0);
            ground += vec3(grid * 0.045 * exp(-distanceFromModel * 0.3));
        }
        float fade = exp(-distanceFromModel * distanceFromModel * 0.025);
        color = vec4(mix(background, ground, fade), 1.0);
        return;
    }
    vec3 n = normalize(surfaceNormal);
    if (surfaceMode == 14 || surfaceMode == 15) {
        if (singleSided && !gl_FrontFacing) { discard; }
        if (surfaceUv.z < 0.5) { color = vec4(1.0, 0.0, 1.0, 1.0); return; }
        vec2 uv = vec2(surfaceUv.x, 1.0 - surfaceUv.y);
        vec4 ink = hasTexture ? texture(textureImage, uv) : vec4(1.0);
        if (ink.a < alphaCutoff) { discard; }
        vec3 paint = ink.rgb * surfacePaint;
        if (surfaceMode == 15) {
            vec3 facing = gl_FrontFacing ? n : -n;
            float wrap = smoothstep(-0.62, 0.95, dot(facing, keyDirectionPbr));
            vec3 wash = mix(vec3(0.59, 0.60, 0.81), vec3(1.15, 1.10, 1.01), wrap);
            paint *= wash;
        }
        color = vec4(paint, 1.0);
        return;
    }
    ${style ? `if (surfaceMode == 16) {
        if (singleSided && !gl_FrontFacing) { discard; }
        vec2 coords = vec2(surfaceUv.x, 1.0 - surfaceUv.y);
        vec4 ink = hasTexture ? texture(textureImage, coords) : vec4(1.0);
        if (ink.a < alphaCutoff) { discard; }
        vec3 facing = gl_FrontFacing ? n : -n;
        vec3 viewDir = parallelView ? towardCamera : normalize(eye - worldPosition);
        color = vec4(atkShade(styleSlot, ink.rgb, surfacePaint, facing, viewDir, keyDirectionPbr, coords), 1.0);
        return;
    }` : ''}
    if (surfaceMode == 11) {
        if (singleSided && !gl_FrontFacing) { discard; }
        if (surfaceUv.z < 0.5) { color = vec4(1.0, 0.0, 1.0, 1.0); return; }
        vec2 coordinates = vec2(surfaceUv.x, 1.0 - surfaceUv.y);
        vec4 texel = hasTexture ? texture(textureImage, coordinates) : vec4(vec3(0.5), 1.0);
        vec3 base = linearRgb(texel.rgb) * linearRgb(surfacePaint);
        float roughness = clamp(hasRoughness ? texture(roughnessImage, coordinates).r : 0.65, 0.045, 1.0);
        float metallic = hasMetallic ? texture(metallicImage, coordinates).r : 0.0;
        vec3 specular = hasSpecular ? texture(specularImage, coordinates).rgb : vec3(0.04);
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
    if (surfaceMode == 10) { color = vec4(surfacePaint, 1.0); return; }
    if (surfaceMode == 8 || surfaceMode == 13 || surfaceMode == 9) {
        if (surfaceUv.z < 0.5) { color = vec4(1.0, 0.0, 1.0, 1.0); return; }
        if (surfaceMode == 8 || surfaceMode == 13) {
            float cells = surfaceMode == 13 ? 48.0 : 8.0;
            float odd = mod(floor(surfaceUv.x * cells) + floor(surfaceUv.y * cells), 2.0);
            color = vec4(vec3(odd > 0.5 ? 48.0 / 255.0 : 224.0 / 255.0), 1.0);
        } else if (hasTexture) {
            ivec2 size = textureSize(textureImage, 0);
            ivec2 pixel = ivec2(fract(surfaceUv.xy) * vec2(size));
            vec4 texel = texelFetch(textureImage, ivec2(pixel.x, size.y - 1 - pixel.y), 0);
            if (texel.a < alphaCutoff) { discard; }
            color = vec4(texel.rgb * surfacePaint, 1.0);
        } else { color = vec4(vec3(128.0 / 255.0), 1.0); }
        return;
    }
    if (surfaceMode == 1) {
        color = vec4(n * 0.5 + 0.5, 1.0);
        return;
    }
    if (surfaceMode == 2) {
        float span = depthRange.y - depthRange.x;
        float fraction = span > 0.0000001 ? clamp((dot(worldPosition, towardCamera) - depthRange.x) / span, 0.0, 1.0) : 0.5;
        color = vec4(vec3((32.0 + 223.0 * fraction) / 255.0), 1.0);
        return;
    }
    if (surfaceMode == 3) { color = vec4(0.0, 0.0, 0.0, 1.0); return; }
    if (surfaceMode == 4) { color = gl_FrontFacing ? vec4(vec3(180.0 / 255.0), 1.0) : vec4(220.0 / 255.0, 55.0 / 255.0, 40.0 / 255.0, 1.0); return; }
    if (surfaceMode == 5) { color = vec4(surfaceColor, 1.0); return; }
    if (surfaceMode == 7) { color = vec4(surfaceCollectionColor, 1.0); return; }
    if (surfaceMode == 6) { color = vec4(surfaceObjectColor, 1.0); return; }
    if (!gl_FrontFacing) { n = -n; }
    vec3 viewDirection = normalize(eye - worldPosition);
    vec3 keyDirection = normalize(vec3(-3.0, 5.0, 4.0));
    vec3 fillDirection = normalize(vec3(4.0, 2.0, 1.0));
    vec3 rimDirection = normalize(vec3(1.0, 3.0, -4.0));
    float key = max(dot(n, keyDirection), 0.0);
    float fill = max(dot(n, fillDirection), 0.0);
    float rim = max(dot(n, rimDirection), 0.0);
    vec3 ambient = vec3(0.12 + 0.20 * (n.y * 0.5 + 0.5));
    vec3 light = ambient + vec3(key * 0.8 + fill * 0.27 + rim * 0.38);
    float specular = pow(max(dot(n, normalize(keyDirection + viewDirection)), 0.0), 42.0) * 0.09;
    vec3 base = surfaceMode == 12 ? pow(surfacePaint, vec3(2.2)) * 0.45 : vec3(0.45);
    vec3 linearColor = base * light + specular;
    vec3 mapped = linearColor / (linearColor + vec3(0.65));
    color = vec4(pow(mapped, vec3(1.0 / 2.2)), 1.0);
}`;

// Built-in style bindings reuse the original sampling and lighting modes.
function styleMode(slot) {
    switch (slot) {
        case -1: return 11;
        case -2: return 14;
        case -3: return 15;
        case -4: return 9;
        default: return 16;
    }
}

export class ModelViewer {
    constructor(canvas) {
        this.canvas = canvas;
        this.gl = canvas.getContext('webgl2', { antialias: true, alpha: false });
        if (this.gl === null) { throw new Error('WebGL 2 is unavailable. Enable hardware acceleration or use a browser with WebGL 2 support.'); }

        this.program = this.createProgram();
        this.locations = {};
        for (const name of ['styleSlot', 'projection', 'camera', 'viewportSize', 'eye', 'mode', 'showGrid', 'groundCenter', 'groundRadius', 'surfaceMode', 'towardCamera', 'depthRange', 'textureImage', 'singleSided', 'hasTexture', 'alphaCutoff', 'normalImage', 'roughnessImage', 'metallicImage', 'specularImage', 'hasNormal', 'hasRoughness', 'hasMetallic', 'hasSpecular', 'hasOcclusion', 'occlusionImage', 'studioImage', 'scatteringImage', 'keyDirectionPbr', 'environmentIntensity', 'exposure', 'parallelView']) {
            this.locations[name] = this.gl.getUniformLocation(this.program, name);
        }
        this.mesh = null;
        this.origin = null;
        this.scale = 1;
        this.bounds = null;
        this.surfaces = null;
        this.edges = null;
        this.ground = null;
        this.rigGeometry = null;
        this.rigLineCount = 0;
        this.rigHierarchyCount = 0;
        this.rigJointCount = 0;
        this.showMesh = true;
        this.formGuideGeometry = null;
        this.showFormGuides = true;
        this.target = [0, 0, 0];
        this.distance = 3.5;
        this.yaw = Math.PI / 4;
        this.pitch = 0.22;
        this.orthographic = false;
        this.grid = false;
        this.turntable = false;
        this.wireframe = false;
        this.displayMode = 'shaded';
        this.lightDirection = 128;
        this.exposure = -0.6;
        this.environmentIntensity = 0.5;
        this.depthPoints = [];
        this.posedVertices = null;
        this.poseEdgesDirty = false;
        this.hiddenObjects = new Set();
        this.groups = [];
        this.textures = new Map();
        this.createDefaults();
        this.vertexOwners = new Map();
        this.dirty = true;
        this.disposed = false;
        this.contextLost = false;
        this.pointers = new Map();
        this.lastTime = null;
        this.animation = null;
        this.events = new AbortController();
        this.bindControls();
        this.resizeObserver = new ResizeObserver(() => { this.dirty = true; });
        this.resizeObserver.observe(canvas);
        this.animate = this.animate.bind(this);
        this.animation = requestAnimationFrame(this.animate);
    }

    dispose() {
        this.disposed = true;
        cancelAnimationFrame(this.animation);
        this.events.abort();
        this.resizeObserver.disconnect();
        this.deleteGeometry(this.surfaces);
        this.deleteGeometry(this.edges);
        this.deleteGeometry(this.ground);
        this.deleteGeometry(this.rigGeometry);
        this.deleteGeometry(this.formGuideGeometry);
        this.gl.deleteProgram(this.program);
        for (const texture of this.textures.values()) { this.deleteTexture(texture); }
        this.gl.deleteTexture(this.fallbackTexture);
        this.gl.deleteTexture(this.studioTexture);
        this.gl.deleteTexture(this.scatteringTexture);
    }

    createDefaults() {
        this.fallbackTexture = this.createTexture(1, 1, new Uint8Array([255, 255, 255, 255]));
        const gl = this.gl;
        this.studioTexture = gl.createTexture();
        gl.bindTexture(gl.TEXTURE_2D, this.studioTexture);
        gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
        gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
        gl.texImage2D(gl.TEXTURE_2D, 0, gl.R8, 256, 768, 0, gl.RED, gl.UNSIGNED_BYTE, inlinePixels(studioPixels));

        this.scatteringTexture = gl.createTexture();
        gl.bindTexture(gl.TEXTURE_2D, this.scatteringTexture);
        gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
        gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
        gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
        gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
        gl.texImage2D(gl.TEXTURE_2D, 0, gl.RG8, 16, 16, 0, gl.RG, gl.UNSIGNED_BYTE, inlinePixels(dfg));
    }

    setStyle(style) {
        if (this.style?.source !== style?.source) {
            const next = this.createProgram(style);
            this.gl.deleteProgram(this.program);
            this.program = next;
            for (const name of Object.keys(this.locations)) {
                this.locations[name] = this.gl.getUniformLocation(next, name);
            }
        }
        this.style = style;
        this.dirty = true;
    }

    createProgram(style = this.style) {
        const gl = this.gl;
        const fragment = fragmentSource(style);
        const shaders = [];
        for (const [type, source] of [[gl.VERTEX_SHADER, vertexSource], [gl.FRAGMENT_SHADER, fragment]]) {
            const shader = gl.createShader(type);
            gl.shaderSource(shader, source);
            gl.compileShader(shader);
            if (gl.getShaderParameter(shader, gl.COMPILE_STATUS) === false) { throw new Error(gl.getShaderInfoLog(shader)); }
            shaders.push(shader);
        }
        const program = gl.createProgram();
        for (const shader of shaders) { gl.attachShader(program, shader); }
        // Preserve VAO layouts across style swaps and context restoration.
        for (const [index, name] of ['position','normal','faceColor','objectColor','collectionColor','uvCoordinate','vertexColor'].entries()) {
            gl.bindAttribLocation(program, index, name);
        }
        gl.linkProgram(program);
        for (const shader of shaders) { gl.deleteShader(shader); }
        if (gl.getProgramParameter(program, gl.LINK_STATUS) === false) { throw new Error(gl.getProgramInfoLog(program)); }

        return program;
    }

    createGeometry(positions, normals = null, faceColors = null, objectColors = null, collectionColors = null, uvCoordinates = null, vertexColors = null) {
        const gl = this.gl;
        const vertexArray = gl.createVertexArray();
        gl.bindVertexArray(vertexArray);
        const buffers = [];
        for (const [name, data] of [['position', positions], ['normal', normals], ['faceColor', faceColors], ['objectColor', objectColors], ['collectionColor', collectionColors], ['uvCoordinate', uvCoordinates], ['vertexColor', vertexColors]]) {
            const attribute = gl.getAttribLocation(this.program, name);
            if (data === null) { gl.disableVertexAttribArray(attribute); gl.vertexAttrib3f(attribute, 0, 1, 0); continue; }

            const buffer = gl.createBuffer();
            gl.bindBuffer(gl.ARRAY_BUFFER, buffer);
            gl.bufferData(gl.ARRAY_BUFFER, data, gl.STATIC_DRAW);
            gl.enableVertexAttribArray(attribute);
            gl.vertexAttribPointer(attribute, 3, gl.FLOAT, false, 0, 0);
            buffers.push(buffer);
        }
        gl.bindVertexArray(null);
        return { vertexArray, buffers, count: positions.length / 3 };
    }

    deleteGeometry(geometry) {
        if (geometry === null) { return; }

        for (const buffer of geometry.buffers) { this.gl.deleteBuffer(buffer); }
        this.gl.deleteVertexArray(geometry.vertexArray);
    }

    createTexture(width, height, pixels, filter) {
        const gl = this.gl;
        const texture = gl.createTexture();
        gl.bindTexture(gl.TEXTURE_2D, texture);
        gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, filter === 'linear' ? gl.LINEAR_MIPMAP_LINEAR : gl.NEAREST);
        gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, filter === 'linear' ? gl.LINEAR : gl.NEAREST);
        gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.REPEAT);
        gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.REPEAT);
        if (ArrayBuffer.isView(pixels)) {
            gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, width, height, 0, gl.RGBA, gl.UNSIGNED_BYTE, pixels);
        } else {
            gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, pixels);
        }
        if (filter === 'linear') { gl.generateMipmap(gl.TEXTURE_2D); }
        return texture;
    }

    syncTextures(mesh) {
        // The restoration handler rebuilds the mesh and starts the uploads.
        if (this.contextLost) { return; }
        for (const [name, texture] of this.textures) {
            if (!matchesTexture(texture.source, mesh.textures?.[name])) {
                this.deleteTexture(texture);
                this.textures.delete(name);
            }
        }
        for (const [name, texture] of Object.entries(mesh.textures || {})) {
            if (this.textures.has(name) === true) { continue; }

            const entry = { source: { ...texture, maps: { ...texture.maps } }, maps: {}, singleSided: texture.double_sided === false,
                opacity: texture.opacity ?? 1, alphaCutoff: texture.alpha_cutoff ?? -1, controller: new AbortController() };
            this.textures.set(name, entry);
            const jobs = [this.loadImage(entry, texture.rgba_base64, entry, 'handle')];
            for (const channel of textureChannels) {
                const image = texture.maps?.[channel];
                if (image !== undefined) { jobs.push(this.loadImage(entry, image, entry.maps, channel)); }
            }
            entry.ready = Promise.all(jobs).catch(error => {
                if (entry.controller.signal.aborted || this.contextLost) { return; }
                this.canvas.dispatchEvent(new CustomEvent('viewer-error', { detail: 'Texture ' + name + ': ' + error.message }));
            });
        }
        this.texturesReady = Promise.all([...this.textures.values()].map(texture => texture.ready));
    }

    async loadImage(entry, image, target, key) {
        const { width, height, filter } = entry.source;
        if (typeof image === 'string') {
            target[key] = this.createTexture(width, height, inlinePixels(image), filter);
            return;
        }
        if (!/^textures\/[a-f0-9]{64}\.png$/.test(image?.file)) { throw new Error('Invalid texture reference'); }
        const { signal } = entry.controller;
        const response = await fetch('/' + image.file + this.textureQuery, { signal });
        if (!response.ok) { throw new Error('Could not load ' + image.file); }
        const bitmap = await createImageBitmap(await response.blob(), { colorSpaceConversion: 'none', premultiplyAlpha: 'none' });
        try {
            if (signal.aborted || this.contextLost) { return; }
            if (bitmap.width !== width || bitmap.height !== height) { throw new Error('Unexpected image dimensions'); }
            target[key] = this.createTexture(width, height, bitmap, filter);
            this.dirty = true;
        } finally {
            bitmap.close();
        }
    }

    deleteTexture(texture) {
        texture.controller.abort();
        if (texture.handle) { this.gl.deleteTexture(texture.handle); }
        for (const handle of Object.values(texture.maps || {})) { this.gl.deleteTexture(handle); }
    }

    setMesh(mesh) {
        const bounds = measureMesh(mesh);
        const firstModel = this.origin === null;
        if (firstModel === true) {
            this.origin = bounds.center;
            this.scale = bounds.radius;
        }
        const data = buildMeshData(mesh, this.origin, this.scale);
        const surfaces = this.createGeometry(data.positions, data.normals, data.faceColors, data.objectColors, data.collectionColors, data.uvCoordinates, data.vertexColors);
        const edges = this.createGeometry(data.edges);
        this.deleteGeometry(this.surfaces);
        this.deleteGeometry(this.edges);
        this.surfaces = surfaces;
        this.edges = edges;
        this.setFormGuides(mesh.form_guides || {});
        this.groups = data.groups;
        this.depthPoints = Object.entries(mesh.vertices).map(([id, point]) => ({ id, object: data.owners.get(id), point: point.map((value, axis) => (value - this.origin[axis]) / this.scale) }));
        this.dirty = true;
        this.poseBuffers = data.poseSources === null ? null : {
            sources: data.poseSources,
            positions: data.positions,
            normals: data.normals.slice(),
            restNormals: data.normals,
            edges: data.edges,
        };
        this.posedVertices = null;
        this.poseEdgesDirty = false;

        this.syncTextures(mesh);
        const center = bounds.center.map((value, axis) => (value - this.origin[axis]) / this.scale);
        const groundY = (bounds.minimum[1] - this.origin[1]) / this.scale - 0.002;
        const radius = bounds.radius / this.scale;
        const size = radius * 40;
        const x = center[0];
        const z = center[2];
        const groundPositions = new Float32Array([x-size, groundY, z-size, x-size, groundY, z+size, x+size, groundY, z+size, x-size, groundY, z-size, x+size, groundY, z+size, x+size, groundY, z-size]);
        const ground = this.createGeometry(groundPositions);

        this.deleteGeometry(this.ground);
        this.ground = ground;
        this.mesh = mesh;
        this.vertexOwners = data.owners;
        this.hiddenObjects = new Set([...this.hiddenObjects].filter(id => Object.hasOwn(mesh.objects || {}, id)));
        this.bounds = { center, radius, groundY };
        if (firstModel === true) { this.frame(); }
    }

    setPose(vertices, writeNormal, writeSurface) {
        if (this.poseBuffers === null) { return; }

        const { sources, positions, normals, restNormals } = this.poseBuffers;
        if (writeSurface !== undefined) {
            writeSurface(sources.surface, restNormals, positions, normals, this.origin, this.scale);
        } else {
            const [originX, originY, originZ] = this.origin;
            const inverseScale = 1 / this.scale;
            for (let index = 0; index < sources.surface.length; index++) {
                const vertex = sources.surface[index];
                const point = vertices[vertex];
                const offset = index * 3;
                positions[offset] = (point[0] - originX) * inverseScale;
                positions[offset + 1] = (point[1] - originY) * inverseScale;
                positions[offset + 2] = (point[2] - originZ) * inverseScale;
                writeNormal(vertex, restNormals, offset, normals);
            }
        }
        const gl = this.gl;
        gl.bindBuffer(gl.ARRAY_BUFFER, this.surfaces.buffers[0]);
        gl.bufferSubData(gl.ARRAY_BUFFER, 0, positions);
        gl.bindBuffer(gl.ARRAY_BUFFER, this.surfaces.buffers[1]);
        gl.bufferSubData(gl.ARRAY_BUFFER, 0, normals);
        this.posedVertices = vertices;
        this.poseEdgesDirty = true;
        this.dirty = true;
    }

    updatePoseEdges() {
        if (this.poseEdgesDirty === false) { return; }

        const { sources, edges } = this.poseBuffers;
        const [originX, originY, originZ] = this.origin;
        const inverseScale = 1 / this.scale;
        for (let index = 0; index < sources.edge.length; index++) {
            const point = this.posedVertices[sources.edge[index]];
            const offset = index * 3;
            edges[offset] = (point[0] - originX) * inverseScale;
            edges[offset + 1] = (point[1] - originY) * inverseScale;
            edges[offset + 2] = (point[2] - originZ) * inverseScale;
        }

        const gl = this.gl;
        gl.bindBuffer(gl.ARRAY_BUFFER, this.edges.buffers[0]);
        gl.bufferSubData(gl.ARRAY_BUFFER, 0, edges);
        this.poseEdgesDirty = false;
    }

    setRigPose(transforms, { bones, hierarchy = false, joints, mesh }) {
        this.showMesh = mesh;
        this.rigLineCount = 0;
        this.rigHierarchyCount = 0;
        this.rigJointCount = 0;
        this.dirty = true;
        if (this.contextLost === true || (bones === false && hierarchy === false && joints === false)) { return; }

        const skeleton = this.mesh?.rig?.bones ?? [];
        if (skeleton.length === 0) { return; }

        const origins = new Map(skeleton.map(bone => [bone.name, transforms?.get(bone.name)?.origin ?? bone.position]));
        const points = [];
        const append = point => {
            for (let axis = 0; axis < 3; axis++) { points.push((point[axis] - this.origin[axis]) / this.scale); }
        };
        if (bones === true) {
            for (const bone of skeleton) {
                if (bone.tail == null) { continue; }

                const [head, tail, ...ring] = boneDisplayPoints(bone, transforms?.get(bone.name));
                for (let index = 0; index < ring.length; index++) {
                    const shoulder = ring[index];
                    append(head);
                    append(shoulder);
                    append(shoulder);
                    append(tail);
                    append(shoulder);
                    append(ring[(index + 1) % ring.length]);
                }
            }
            this.rigLineCount = points.length / 3;
        }
        if (hierarchy === true) {
            for (const bone of skeleton) {
                if (bone.parent == null) { continue; }

                append(origins.get(bone.parent));
                append(origins.get(bone.name));
            }
            this.rigHierarchyCount = points.length / 3 - this.rigLineCount;
        }
        if (joints === true) {
            for (const bone of skeleton) { append(origins.get(bone.name)); }
            this.rigJointCount = skeleton.length;
        }

        const data = new Float32Array(points);
        if (this.rigGeometry?.count !== data.length / 3) {
            this.deleteGeometry(this.rigGeometry);
            this.rigGeometry = this.createGeometry(data);
        } else {
            this.gl.bindBuffer(this.gl.ARRAY_BUFFER, this.rigGeometry.buffers[0]);
            this.gl.bufferSubData(this.gl.ARRAY_BUFFER, 0, data);
        }
    }

    isObjectVisible(id) {
        return this.hiddenObjects.has(String(id)) === false;
    }

    setObjectVisible(id, visible) {
        const key = String(id);
        if (Object.hasOwn(this.mesh?.objects || {}, key) === false) { return; }

        if (visible === true) { this.hiddenObjects.delete(key); }
        else { this.hiddenObjects.add(key); }
        this.dirty = true;
    }

    showAllObjects() {
        this.hiddenObjects.clear();
        this.dirty = true;
    }

    isolateObjects(ids) {
        const visible = new Set(ids.map(String));
        this.hiddenObjects = new Set(Object.keys(this.mesh?.objects || {}).filter(id => visible.has(id) === false));
        this.dirty = true;
    }

    frame(object = null) {
        if (this.bounds === null) { return; }

        const aspect = Math.max(this.canvas.clientWidth / Math.max(this.canvas.clientHeight, 1), 0.1);
        const halfAngle = Math.min(Math.PI / 8, Math.atan(Math.tan(Math.PI / 8) * aspect));
        const vertices = Object.fromEntries(Object.entries(this.mesh.vertices).filter(([id]) => object === null ? this.isObjectVisible(this.vertexOwners.get(id)) : this.vertexOwners.get(id) === String(object)));
        if (Object.keys(vertices).length === 0) { return; }

        const bounds = measureMesh({ vertices });
        this.target = bounds.center.map((value, axis) => (value - this.origin[axis]) / this.scale);
        this.distance = bounds.radius / this.scale / Math.sin(halfAngle) * 1.3;
        this.dirty = true;
    }

    saveCamera() {
        const target = this.target.map((value, axis) => this.origin[axis] + value * this.scale);
        return { target, distance: this.distance * this.scale, yaw: this.yaw, pitch: this.pitch, orthographic: this.orthographic };
    }

    restoreCamera(camera) {
        const { target, distance, yaw, pitch } = camera ?? {};
        if (!Array.isArray(target) || target.length !== 3 || ![...target, distance, yaw, pitch].every(Number.isFinite)) { return; }

        const localTarget = target.map((value, axis) => (value - this.origin[axis]) / this.scale);
        const localDistance = distance / this.scale;
        if (!localTarget.every(Number.isFinite) || !Number.isFinite(localDistance) || localDistance <= 0) { return; }

        this.target = localTarget;
        this.distance = localDistance;
        this.yaw = yaw;
        this.pitch = Math.max(-Math.PI / 2, Math.min(Math.PI / 2, pitch));
        this.orthographic = camera.orthographic === true;
        this.dirty = true;
    }

    setCameraAngles(yaw, pitch) {
        this.yaw = yaw;
        this.pitch = pitch;
        this.dirty = true;
    }

    setOrthographic(enabled) {
        this.orthographic = enabled;
        this.dirty = true;
    }

    bindControls() {
        const canvas = this.canvas;
        const options = { signal: this.events.signal };
        canvas.addEventListener('contextmenu', event => event.preventDefault(), options);
        canvas.addEventListener('pointerdown', event => {
            event.preventDefault();
            canvas.focus();
            canvas.setPointerCapture(event.pointerId);
            this.pointers.set(event.pointerId, { x: event.clientX, y: event.clientY });
        }, options);
        canvas.addEventListener('pointermove', event => {
            const previous = this.pointers.get(event.pointerId);
            if (previous === undefined) { return; }

            const dx = event.clientX - previous.x;
            const dy = event.clientY - previous.y;
            const other = [...this.pointers.entries()].find(([id]) => id !== event.pointerId);
            if (other !== undefined) {
                const point = other[1];
                const oldDistance = Math.hypot(previous.x - point.x, previous.y - point.y);
                const newDistance = Math.hypot(event.clientX - point.x, event.clientY - point.y);
                if (newDistance > 1) { this.zoom(oldDistance / newDistance); }
                this.pan(dx / 2, dy / 2);
            } else if (event.buttons === 2 || event.buttons === 4 || event.shiftKey === true) {
                this.pan(dx, dy);
            } else {
                this.yaw -= dx * 0.006;
                this.pitch = Math.max(-1.5, Math.min(1.5, this.pitch + dy * 0.006));
            }
            this.pointers.set(event.pointerId, { x: event.clientX, y: event.clientY });
            this.dirty = true;
        }, options);
        const release = event => { this.pointers.delete(event.pointerId); };
        canvas.addEventListener('pointerup', release, options);
        canvas.addEventListener('pointercancel', release, options);
        canvas.addEventListener('lostpointercapture', release, options);
        canvas.addEventListener('wheel', event => {
            event.preventDefault();
            const units = event.deltaMode === 1 ? 16 : event.deltaMode === 2 ? canvas.clientHeight : 1;
            this.zoom(Math.exp(Math.max(-1, Math.min(1, event.deltaY * units * 0.001))));
        }, { ...options, passive: false });
        canvas.addEventListener('webglcontextlost', event => {
            event.preventDefault();
            this.contextLost = true;
            this.texturesReady = new Promise(resolve => {
                canvas.addEventListener('viewer-restored', () => resolve(this.mesh ? this.texturesReady : undefined), { once: true });
            });
            for (const texture of this.textures.values()) { texture.controller.abort(); }
            canvas.dispatchEvent(new CustomEvent('viewer-error', { detail: 'Graphics context lost. Waiting for the browser to restore it…' }));
        }, options);
        canvas.addEventListener('webglcontextrestored', () => {
            this.program = this.createProgram();
            for (const name of Object.keys(this.locations)) { this.locations[name] = this.gl.getUniformLocation(this.program, name); }
            this.surfaces = null;
            this.edges = null;
            this.ground = null;
            this.rigGeometry = null;
            this.formGuideGeometry = null;
            this.contextLost = false;
            this.textures.clear();
            this.createDefaults();
            if (this.mesh !== null) { this.setMesh(this.mesh); }
            canvas.dispatchEvent(new CustomEvent('viewer-restored'));
        }, options);
    }

    zoom(factor) {
        const radius = this.bounds?.radius ?? 1;
        this.distance = Math.max(radius * 0.02, Math.min(radius * 100, this.distance * factor));
        this.dirty = true;
    }

    pan(dx, dy) {
        const amount = 2 * this.distance * Math.tan(Math.PI / 8) / Math.max(this.canvas.clientHeight, 1);
        const right = [Math.cos(this.yaw), 0, -Math.sin(this.yaw)];
        const up = [-Math.sin(this.pitch) * Math.sin(this.yaw), Math.cos(this.pitch), -Math.sin(this.pitch) * Math.cos(this.yaw)];
        this.target = this.target.map((value, axis) => value - right[axis] * dx * amount + up[axis] * dy * amount);
        this.dirty = true;
    }

    animate(time) {
        if (this.disposed === true) { return; }

        const elapsed = this.lastTime === null ? 0 : (time - this.lastTime) / 1000;
        this.lastTime = time;
        if (this.contextLost === false && document.hidden === false) {
            this.onAnimationFrame?.(elapsed);
        }
        if (this.turntable === true && this.pointers.size === 0 && document.hidden === false) {
            this.yaw += Math.min(elapsed, 0.1) * 0.22;
            this.dirty = true;
        }
        const ratio = Math.min(window.devicePixelRatio || 1, 2);
        const width = Math.max(1, Math.round(this.canvas.clientWidth * ratio));
        const height = Math.max(1, Math.round(this.canvas.clientHeight * ratio));
        if (this.canvas.width !== width || this.canvas.height !== height) {
            this.canvas.width = width;
            this.canvas.height = height;
            this.dirty = true;
        }
        if (this.dirty === true && this.contextLost === false && document.hidden === false) {
            this.render();
            this.dirty = false;
        }
        this.animation = requestAnimationFrame(this.animate);
    }

    render() {
        const gl = this.gl;
        const modes = { style: this.style ? 16 : 11, shaded: 0, topology: 0, normals: 1, depth: 2, silhouette: 3, orientation: 4, face_ids: 5, object_ids: 6, collection_ids: 7, uv_checker: 8, uv_fine: 13, painted: 14, painted_soft: 15, textured: 9, vertex_colors: 10, material: 11, vertex_color_shaded: 12 };
        const surfaceMode = modes[this.displayMode] ?? 0;
        const background = this.displayMode === 'depth' ? [0, 0, 0] : this.displayMode === 'silhouette' ? [1, 1, 1] : [0.090, 0.102, 0.125];
        gl.viewport(0, 0, this.canvas.width, this.canvas.height);
        gl.clearColor(...background, 1);
        gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
        if (this.bounds === null) { return; }

        const eye = [this.target[0] + Math.sin(this.yaw) * Math.cos(this.pitch) * this.distance, this.target[1] + Math.sin(this.pitch) * this.distance, this.target[2] + Math.cos(this.yaw) * Math.cos(this.pitch) * this.distance];
        const camera = cameraMatrix(eye, this.target, this.yaw);
        const centerDistance = Math.hypot(...eye.map((value, axis) => value - this.bounds.center[axis]));
        const near = Math.max(this.bounds.radius * 0.0001, centerDistance - this.bounds.radius * 1.5);
        const far = Math.max(near + 1, centerDistance + this.bounds.radius * 100);
        const aspect = this.canvas.width / this.canvas.height;
        const projection = this.orthographic ? orthographic(this.distance * Math.tan(Math.PI / 8), aspect, -far, far) : perspective(Math.PI / 4, aspect, near, far);
        gl.useProgram(this.program);
        gl.activeTexture(gl.TEXTURE7);
        gl.bindTexture(gl.TEXTURE_2D, this.scatteringTexture);
        gl.uniform1i(this.locations.scatteringImage, 7);
        gl.activeTexture(gl.TEXTURE6);
        gl.bindTexture(gl.TEXTURE_2D, this.studioTexture);
        gl.uniform1i(this.locations.studioImage, 6);
        if (surfaceMode === 11 || surfaceMode === 15 || surfaceMode === 16) {
            const angle = this.lightDirection * Math.PI / 180;
            gl.uniform3fv(this.locations.keyDirectionPbr, [0.8 * Math.cos(angle), 0.8 * Math.sin(angle), 0.6]);
            gl.uniform1f(this.locations.environmentIntensity, this.environmentIntensity);
            gl.uniform1f(this.locations.exposure, this.exposure);
            gl.uniform1i(this.locations.parallelView, this.orthographic);
            gl.uniform3fv(this.locations.towardCamera, eye.map((value, axis) => (value - this.target[axis]) / this.distance));
        }
        gl.activeTexture(gl.TEXTURE0);
        gl.bindTexture(gl.TEXTURE_2D, this.fallbackTexture);
        gl.uniform1i(this.locations.textureImage, 0);
        gl.uniform1i(this.locations.hasTexture, false);
        gl.uniform1f(this.locations.alphaCutoff, -1);
        for (const name of ['hasNormal', 'hasRoughness', 'hasMetallic', 'hasSpecular', 'hasOcclusion']) { gl.uniform1i(this.locations[name], false); }
        gl.uniformMatrix4fv(this.locations.projection, false, projection);
        gl.uniformMatrix4fv(this.locations.camera, false, camera);
        gl.uniform3fv(this.locations.eye, eye);
        gl.uniform1i(this.locations.showGrid, this.grid);
        gl.uniform3fv(this.locations.groundCenter, this.bounds.center);
        gl.uniform1f(this.locations.groundRadius, this.bounds.radius);
        gl.uniform1i(this.locations.surfaceMode, surfaceMode === 16 ? styleMode(this.style.default) : surfaceMode);
        gl.uniform1i(this.locations.styleSlot, this.style?.default ?? -1);
        if (this.displayMode === 'depth') {
            const towardCamera = [Math.sin(this.yaw) * Math.cos(this.pitch), Math.sin(this.pitch), Math.cos(this.yaw) * Math.cos(this.pitch)];
            let minimumDepth = Infinity;
            let maximumDepth = -Infinity;
            for (const { id, object, point } of this.depthPoints) {
                if (this.isObjectVisible(object) === false) { continue; }

                const posed = this.posedVertices?.[id];
                const depth = posed === undefined
                    ? point.reduce((sum, value, axis) => sum + value * towardCamera[axis], 0)
                    : posed.reduce((sum, value, axis) => sum + (value - this.origin[axis]) * towardCamera[axis], 0) / this.scale;
                minimumDepth = Math.min(minimumDepth, depth);
                maximumDepth = Math.max(maximumDepth, depth);
            }

            gl.uniform3fv(this.locations.towardCamera, towardCamera);
            gl.uniform2fv(this.locations.depthRange, Number.isFinite(minimumDepth) ? [minimumDepth, maximumDepth] : [0, 0]);
        }
        gl.enable(gl.DEPTH_TEST);
        gl.disable(gl.CULL_FACE);
        const baseMode = surfaceMode === 16 ? styleMode(this.style.default) : surfaceMode;
        const litSurface = [0, 11, 12, 15, 16].includes(baseMode);
        if (litSurface === true && eye[1] > this.bounds.groundY) {
            const groundProjection = this.orthographic ? projection : perspective(Math.PI / 4, aspect, this.bounds.radius * 0.001, far);
            gl.uniformMatrix4fv(this.locations.projection, false, groundProjection);
            gl.depthMask(false);
            gl.uniform1i(this.locations.mode, 1);
            gl.bindVertexArray(this.ground.vertexArray);
            gl.drawArrays(gl.TRIANGLES, 0, this.ground.count);
            gl.depthMask(true);
            gl.uniformMatrix4fv(this.locations.projection, false, projection);
        }
        if (this.showMesh === true) {
            gl.uniform1i(this.locations.mode, 0);
            gl.enable(gl.POLYGON_OFFSET_FILL);
            gl.polygonOffset(1, 1);
            gl.bindVertexArray(this.surfaces.vertexArray);
            this.drawVisible(gl.TRIANGLES, false);
            gl.disable(gl.POLYGON_OFFSET_FILL);
            if (this.wireframe === true || this.displayMode === 'topology') {
                this.updatePoseEdges();
                gl.uniform1i(this.locations.mode, 2);
                gl.bindVertexArray(this.edges.vertexArray);
                this.drawVisible(gl.LINES, true);
            }
        }
        if (this.rigGeometry !== null && this.rigLineCount + this.rigHierarchyCount + this.rigJointCount > 0) {
            gl.disable(gl.DEPTH_TEST);
            gl.bindVertexArray(this.rigGeometry.vertexArray);
            if (this.rigHierarchyCount > 0) {
                gl.uniform1i(this.locations.mode, 5);
                gl.drawArrays(gl.LINES, this.rigLineCount, this.rigHierarchyCount);
            }
            if (this.rigLineCount > 0) {
                gl.uniform1i(this.locations.mode, 3);
                gl.drawArrays(gl.LINES, 0, this.rigLineCount);
            }
            if (this.rigJointCount > 0) {
                gl.uniform1i(this.locations.mode, 4);
                gl.drawArrays(gl.POINTS, this.rigLineCount + this.rigHierarchyCount, this.rigJointCount);
            }
        }
        if (this.showFormGuides && this.formGuideGeometry !== null) {
            gl.disable(gl.DEPTH_TEST);
            gl.uniform1i(this.locations.mode, 6);
            gl.uniform2f(this.locations.viewportSize, this.canvas.clientWidth || 1, this.canvas.clientHeight || 1);
            gl.bindVertexArray(this.formGuideGeometry.vertexArray);
            gl.drawArrays(gl.LINES, 0, this.formGuideGeometry.count);
        }
        gl.bindVertexArray(null);
    }

    setFormGuides(guides) {
        const positions = [];
        const colors = [];
        const arrowBases = [];
        const arrowSides = [];
        for (const guide of Object.values(guides)) {
            const rgb = guideColors[guide.marking] ?? [0, 130, 122];
            const color = rgb.map(channel => channel / 255);
            const samples = formGuideSamples(guide).map(point => point.map((value, axis) => (value - this.origin[axis]) / this.scale));
            const addVertex = (point, side = 0, tint = color) => {
                positions.push(...point);
                colors.push(...tint);
                arrowBases.push(...samples[0]);
                arrowSides.push(side, 0, 0);
            };

            const count = guide.closed ? samples.length : samples.length - 1;
            for (let i = 0; i < count; i++) {
                addVertex(samples[i]);
                addVertex(samples[(i + 1) % samples.length]);
            }
            if (guide.thickness) {
                const { direction, widths } = guide.thickness;
                const steps = count / (guide.closed ? guide.points.length : guide.points.length - 1);
                const unit = direction.map(value => value / Math.hypot(...direction));
                for (const sign of [-1, 1]) {
                    const side = samples.map((point, index) => {
                        const span = Math.floor(index / steps);
                        const start = widths[span % widths.length];
                        const end = widths[(span + 1) % widths.length];
                        const width = start + (end - start) * (index % steps) / steps;
                        return point.map((value, axis) => value + sign * unit[axis] * width / (2 * this.scale));
                    });
                    for (let i = 0; i < count; i++) {
                        addVertex(side[i]);
                        addVertex(side[(i + 1) % side.length]);
                    }
                }
            }
            for (const [i, frame] of (guide.joints ?? []).entries()) {
                const pivot = samples[i];
                const endpoint = (vector, sign) => pivot.map((value, axis) => value + sign * vector[axis] / this.scale);
                const axisColor = [40 / 255, 168 / 255, 195 / 255];
                addVertex(endpoint(frame.axis, -1), 0, axisColor);
                addVertex(endpoint(frame.axis, 1), 0, axisColor);
                if (frame.pad) {
                    const padColor = [230 / 255, 155 / 255, 56 / 255];
                    addVertex(pivot, 0, padColor);
                    addVertex(endpoint(frame.pad, 1), 0, padColor);
                }
            }
            if (guide.marking === 'attachment_axis' && samples.length === 2) {
                for (const side of [-1, 1]) {
                    addVertex(samples[1]);
                    addVertex(samples[1], side);
                }
            }
        }
        this.deleteGeometry(this.formGuideGeometry);
        this.formGuideGeometry = positions.length > 0 ? this.createGeometry(new Float32Array(positions), new Float32Array(arrowBases), new Float32Array(colors), null, null, new Float32Array(arrowSides)) : null;
    }

    drawVisible(mode, edges) {
        if (this.hiddenObjects.size === 0 && (edges === true || this.textures.size === 0)) {
            this.gl.uniform1i(this.locations.singleSided, false);
            this.gl.drawArrays(mode, 0, edges === true ? this.edges.count : this.surfaces.count);
            return;
        }

        const translucent = [];
        for (const group of this.groups) {
            if (this.isObjectVisible(group.object) === false) { continue; }
            const opacity = this.textures.get(group.texture)?.opacity ?? 1;
            if (edges === false && opacity < 1) {
                if (opacity > 0) { translucent.push(group); }
                continue;
            }
            this.drawGroup(mode, edges, group);
        }
        if (translucent.length === 0) { return; }
        const gl = this.gl;
        gl.enable(gl.BLEND);
        gl.blendFunc(gl.CONSTANT_ALPHA, gl.ONE_MINUS_CONSTANT_ALPHA);
        gl.depthMask(false);
        for (const group of translucent) {
            gl.blendColor(0, 0, 0, this.textures.get(group.texture).opacity);
            this.drawGroup(mode, edges, group);
        }
        gl.depthMask(true);
        gl.disable(gl.BLEND);
    }

    drawGroup(mode, edges, group) {
        if (edges === false) {
            if (this.displayMode === 'style' && this.style) {
                const { bindings } = this.style;
                const slot = Object.hasOwn(bindings, group.texture) ? bindings[group.texture] : this.style.default;
                this.gl.uniform1i(this.locations.surfaceMode, styleMode(slot));
                this.gl.uniform1i(this.locations.styleSlot, slot);
            }
            const texture = this.textures.get(group.texture);
            this.gl.activeTexture(this.gl.TEXTURE0);
            this.gl.bindTexture(this.gl.TEXTURE_2D, texture?.handle || this.fallbackTexture);
            this.gl.uniform1i(this.locations.hasTexture, texture?.handle !== undefined);
            this.gl.uniform1i(this.locations.singleSided, texture?.singleSided === true);
            this.gl.uniform1f(this.locations.alphaCutoff, texture?.alphaCutoff ?? -1);
            for (const [index, channel] of textureChannels.entries()) {
                const handle = texture?.maps?.[channel];
                const title = channel[0].toUpperCase() + channel.slice(1);
                this.gl.activeTexture(this.gl.TEXTURE0 + index + 1);
                this.gl.bindTexture(this.gl.TEXTURE_2D, handle || this.fallbackTexture);
                this.gl.uniform1i(this.locations[channel + 'Image'], index + 1);
                this.gl.uniform1i(this.locations['has' + title], handle !== undefined);
            }
            this.gl.activeTexture(this.gl.TEXTURE0);
        }
        this.gl.drawArrays(mode, edges === true ? group.edgeFirst : group.first, edges === true ? group.edgeCount : group.count);
    }
}
