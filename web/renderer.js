import { linkProgram, ScreenPipeline } from './screen-pipeline.js';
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

const attributes = ['position','normal','faceColor','objectColor','collectionColor','uvCoordinate','vertexColor'];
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
out vec3 rawPaint;
void main() {
    surfaceNormal = normal;
    worldPosition = position;
    surfaceColor = faceColor;
    surfaceObjectColor = objectColor;
    surfaceCollectionColor = collectionColor;
    surfaceUv = uvCoordinate;
    rawPaint = vertexColor;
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
in vec3 surfaceColor;
in vec3 surfaceObjectColor;
in vec3 surfaceCollectionColor;
uniform highp int mode;
uniform bool showGrid;
uniform vec3 groundCenter;
uniform float groundRadius;
uniform int surfaceMode;
uniform bool linearPaint;
in vec3 rawPaint;
${style ? 'uniform int styleSlot;\n' + style.source : ''}
uniform vec2 depthRange;

vec3 meshBase(vec3 texel);
bool paintOnly;
/* atk-surfaces */

vec3 meshBase(vec3 texel) {
    if (paintOnly) { return rawPaint; }
    return linearRgb(texel) * (linearPaint ? rawPaint : linearRgb(rawPaint));
}

vec3 encodePaint(vec3 c) {
    return mix(1.055 * pow(c, vec3(1.0 / 2.4)) - 0.055, c * 12.92, lessThanEqual(c, vec3(0.0031308)));
}

void main() {
    vec3 background = vec3(0.090, 0.102, 0.125);
    if (mode >= 100) {
        if (singleSided && !gl_FrontFacing) discard;
        if (hasTexture && texture(textureImage, vec2(surfaceUv.x, 1.0 - surfaceUv.y)).a < alphaCutoff) discard;
        highp int id = mode - 99;
        color = vec4(float(id & 255), float((id >> 8) & 255), float((id >> 16) & 255), 255.0) / 255.0;
        return;
    }
    if (mode == 7) { color = vec4(1.0, 0.72, 0.24, 1.0); return; }
    if (mode == 8) { color = vec4(1.0, 0.19, 0.32, 1.0); return; }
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
    // Encode after interpolation. Shared display shaders expect sRGB, PBR reads rawPaint.
    paintOnly = surfaceMode == 11 && linearPaint && !hasTexture;
    surfacePaint = linearPaint && surfaceMode != 11 ? encodePaint(rawPaint) : rawPaint;
    vec3 n = normalize(surfaceNormal);
    if (surfaceMode == 18) {
        vec3 ray = parallelView ? towardCamera : normalize(eye - worldPosition);
        float stripe = sin(36.0 * reflect(-ray, n).y);
        float width = max(fwidth(stripe), 0.02);
        color = vec4(vec3(0.08 + 0.85 * smoothstep(-width, width, stripe)), 1.0);
        return;
    }
    if (surfaceMode == 19) {
        float bend = length(fwidth(n)) / max(length(fwidth(worldPosition)), 0.000001);
        color = vec4(mix(vec3(0.09,0.2,0.35), vec3(1.0,0.73,0.2), bend / (bend + 4.0)), 1.0);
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
    /* atk-dispatch */
    if (surfaceMode == 10) { color = vec4(surfacePaint, 1.0); return; }
    if (surfaceMode == 8 || surfaceMode == 13) {
        if (surfaceUv.z < 0.5) { color = vec4(1.0, 0.0, 1.0, 1.0); return; }
        float cells = surfaceMode == 13 ? 48.0 : 8.0;
        float odd = mod(floor(surfaceUv.x * cells) + floor(surfaceUv.y * cells), 2.0);
        color = vec4(vec3(odd > 0.5 ? 48.0 / 255.0 : 224.0 / 255.0), 1.0);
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

const presets = /* atk-presets */[];
function styleMode(slot) {
    return presets.find(preset => preset.slot === slot)?.mode ?? 16;
}


export class ModelViewer {
    constructor(canvas) {
        this.canvas = canvas;
        let reason = '';
        const creationError = event => { reason = event.statusMessage || ''; };
        canvas.addEventListener('webglcontextcreationerror', creationError);
        this.gl = canvas.getContext('webgl2', { antialias: true, alpha: false });
        canvas.removeEventListener('webglcontextcreationerror', creationError);
        if (this.gl === null) {
            throw new Error('Could not start WebGL 2. Restart the browser and try again. ' + reason);
        }

        this.program = this.createProgram();
        this.locations = {};
        for (const name of ['styleSlot', 'projection', 'camera', 'viewportSize', 'eye', 'mode', 'showGrid', 'groundCenter', 'groundRadius', 'surfaceMode', 'linearPaint', 'towardCamera', 'depthRange', 'textureImage', 'singleSided', 'hasTexture', 'alphaCutoff', 'normalImage', 'roughnessImage', 'metallicImage', 'specularImage', 'hasNormal', 'hasRoughness', 'hasMetallic', 'hasSpecular', 'hasOcclusion', 'occlusionImage', 'studioImage', 'scatteringImage', 'keyDirectionPbr', 'environmentIntensity', 'exposure', 'parallelView']) {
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
        this.defaultSurface = 11;
        this.displayMode = 'shaded';
        this.lightDirection = 128;
        this.exposure = -0.6;
        this.environmentIntensity = 0.5;
        this.depthPoints = [];
        this.posedVertices = null;
        this.poseEdgesDirty = false;
        this.hiddenObjects = new Set();
        this.groups = [];
        this.uniformLinearPaint = false;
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
        if (this.pickBuffer) {
            this.gl.deleteFramebuffer(this.pickBuffer.target);
            this.gl.deleteRenderbuffer(this.pickBuffer.color);
            this.gl.deleteRenderbuffer(this.pickBuffer.depth);
            this.pickBuffer = null;
        }
        this.disposed = true;
        clearTimeout(this.restoreTimer);
        this.pipeline?.dispose();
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
        // The project response can arrive between context loss and restoration.
        // Retain the latest selection for the restore handler without compiling it.
        if (this.contextLost || this.gl.isContextLost()) {
            this.style = style;
            return;
        }
        if (this.style?.name !== style?.name || this.style?.source !== style?.source || this.style?.revision !== style?.revision) {
            let next;
            let pipeline;
            try {
                next = this.createProgram(style);
                pipeline = this.createPipeline(style);
            } catch (error) {
                if (this.gl.isContextLost()) {
                    this.style = style;
                    return;
                }
                if (next) { this.gl.deleteProgram(next); }
                throw error;
            }
            this.pipeline?.dispose();
            this.pipeline = pipeline;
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
        return linkProgram(this.gl, vertexSource, fragmentSource(style), attributes);
    }

    createPipeline(style) {
        return style?.passes?.length ? new ScreenPipeline(this.gl, style.passes, vertexSource, attributes) : null;
    }

    createGeometry(positions, normals = null, faceColors = null, objectColors = null, collectionColors = null, uvCoordinates = null, vertexColors = null) {
        if (this.contextLost) { return null; }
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
        this.defaultSurface = presets.find(preset => preset.name === mesh.default_shader)?.mode ?? 11;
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
        const firstPaint = this.groups[0]?.linearPaint ?? false;
        this.uniformLinearPaint = this.groups.every(group => group.linearPaint === firstPaint) ? firstPaint : null;
        this.hovered = null;
        this.edgeIssues = null;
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
        const targets = object instanceof Set ? object : new Set([String(object)]);
        const vertices = Object.fromEntries(Object.entries(this.posedVertices ?? this.mesh.vertices).filter(([id]) => {
            const owner = this.vertexOwners.get(id);
            return object === null ? this.isObjectVisible(owner) : targets.has(owner);
        }));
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
            this.restoreTimer = setTimeout(() => {
                canvas.dispatchEvent(new CustomEvent('viewer-error', {
                    detail: 'WebGL is still unavailable. Reload this tab to retry. If this continues, close other graphics-heavy tabs and restart the browser.'
                }));
            }, 8000);
        }, options);
        canvas.addEventListener('webglcontextrestored', () => {
            this.pickBuffer = null;
            clearTimeout(this.restoreTimer);
            try {
                this.program = this.createProgram();
                this.pipeline = this.createPipeline(this.style);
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
            } catch (error) {
                this.contextLost = true;
                canvas.dispatchEvent(new CustomEvent('viewer-error', {
                    detail: 'Could not restore WebGL. Reload this tab to retry. ' + error.message
                }));
                return;
            }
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

    pickObject(clientX, clientY) {
        if (!this.bounds || !this.showMesh || this.contextLost) return null;
        const gl = this.gl;
        const bounds = this.canvas.getBoundingClientRect();
        const x = Math.floor((clientX - bounds.left) * this.canvas.width / bounds.width);
        const y = this.canvas.height - 1 - Math.floor((clientY - bounds.top) * this.canvas.height / bounds.height);
        if (x < 0 || y < 0 || x >= this.canvas.width || y >= this.canvas.height) return null;

        const previous = gl.getParameter(gl.FRAMEBUFFER_BINDING);
        try {
            if (!this.pickBuffer) {
                const target = gl.createFramebuffer();
                gl.bindFramebuffer(gl.FRAMEBUFFER, target);
                const attach = (format, attachment) => {
                    const buffer = gl.createRenderbuffer();
                    gl.bindRenderbuffer(gl.RENDERBUFFER, buffer);
                    gl.renderbufferStorage(gl.RENDERBUFFER, format, 1, 1);
                    gl.framebufferRenderbuffer(gl.FRAMEBUFFER, attachment, gl.RENDERBUFFER, buffer);
                    return buffer;
                };
                const color = attach(gl.RGBA8, gl.COLOR_ATTACHMENT0);
                const depth = attach(gl.DEPTH_COMPONENT24, gl.DEPTH_ATTACHMENT);
                gl.bindRenderbuffer(gl.RENDERBUFFER, null);
                this.pickBuffer = { target, color, depth };
            }
            gl.bindFramebuffer(gl.FRAMEBUFFER, this.pickBuffer.target);
            this.render({ x, y });
            const pixel = new Uint8Array(4);
            gl.readPixels(0, 0, 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, pixel);
            const id = pixel[0] + pixel[1] * 256 + pixel[2] * 65536;
            return this.groups[id - 1]?.object ?? null;
        } finally {
            gl.bindFramebuffer(gl.FRAMEBUFFER, previous);
            gl.viewport(0, 0, this.canvas.width, this.canvas.height);
        }
    }

    render(pick = null) {
        const gl = this.gl;
        const modes = { reflection_stripes: 18, curvature: 19, simple_lit: 17, style: this.style ? 16 : this.defaultSurface, shaded: 0, topology: 0, normals: 1, depth: 2, silhouette: 3, orientation: 4, face_ids: 5, object_ids: 6, collection_ids: 7, uv_checker: 8, uv_fine: 13, painted: 14, painted_soft: 15, textured: 9, vertex_colors: 10, material: 11, vertex_color_shaded: 12 };
        const surfaceMode = modes[this.displayMode] ?? 0;
        const background = this.displayMode === 'depth' ? [0, 0, 0] : this.displayMode === 'silhouette' ? [1, 1, 1] : [0.090, 0.102, 0.125];
        gl.viewport(pick ? -pick.x : 0, pick ? -pick.y : 0, this.canvas.width, this.canvas.height);
        if (pick) gl.clearColor(0, 0, 0, 0);
        else gl.clearColor(...background, 1);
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
        if (surfaceMode === 18 || surfaceMode === 11 || surfaceMode === 15 || surfaceMode === 16 || surfaceMode === 17) {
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
        if (pick) {
            gl.bindVertexArray(this.surfaces.vertexArray);
            for (const [index, group] of this.groups.entries()) {
                if (!this.isObjectVisible(group.object)) continue;
                if (this.textures.get(group.texture)?.opacity === 0) continue;
                gl.uniform1i(this.locations.mode, 100 + index);
                this.drawGroup(gl.TRIANGLES, false, group);
            }
            gl.bindVertexArray(null);
            return;
        }
        const baseMode = surfaceMode === 16 ? styleMode(this.style.default) : surfaceMode;
        const litSurface = [0, 11, 12, 15, 16, 17].includes(baseMode);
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
            if (surfaceMode === 16 && this.pipeline) {
                try {
                    this.pipeline.render(this, camera, projection);
                } catch (error) {
                    this.pipeline.dispose();
                    this.pipeline = null;
                    this.canvas.dispatchEvent(new CustomEvent('viewer-error', { detail: error.message }));
                }
            }
            if (this.wireframe === true || this.displayMode === 'topology') {
                this.updatePoseEdges();
                gl.uniform1i(this.locations.mode, 2);
                gl.bindVertexArray(this.edges.vertexArray);
                this.drawVisible(gl.LINES, true);
            }
            if (this.displayMode === 'defects') {
                this.updatePoseEdges();
                gl.bindVertexArray(this.edges.vertexArray);
                this.edgeIssues ??= edgeIssues(this.mesh.faces, this.vertexOwners);
                let open = 0;
                let multiple = 0;
                for (const edge of this.edgeIssues) {
                    if (!this.isObjectVisible(edge.object)) continue;
                    if (edge.count === 1) open++;
                    else multiple++;
                    gl.uniform1i(this.locations.mode, edge.count === 1 ? 7 : 8);
                    gl.drawArrays(gl.LINES, edge.first, 2);
                }
                document.getElementById('active-mode').textContent = 'Orange: ' + open + ' open · Pink: ' + multiple + ' non-manifold';
            }
            if (this.displayMode !== 'defects' && !this.cleanView && (this.hovered || this.selection?.size)) {
                this.updatePoseEdges();
                gl.bindVertexArray(this.edges.vertexArray);
                for (const group of this.groups) {
                    if (!this.isObjectVisible(group.object)) continue;
                    if (group.object !== this.hovered && !this.selection?.has(group.object)) continue;
                    gl.uniform1i(this.locations.mode, group.object === this.hovered ? 7 : 3);
                    gl.drawArrays(gl.LINES, group.edgeFirst, group.edgeCount);
                }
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
        const uniformSurface = this.textures.size === 0 && this.uniformLinearPaint !== null;
        if (this.hiddenObjects.size === 0 && (edges === true || uniformSurface)) {
            this.gl.uniform1i(this.locations.singleSided, false);
            if (edges === false) { this.gl.uniform1i(this.locations.linearPaint, this.uniformLinearPaint); }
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
            this.gl.uniform1i(this.locations.linearPaint, group.linearPaint);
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

// Match the unique edge order emitted by buildMeshData.
export function edgeIssues(faces, owners) {
    const edges = new Map();
    for (const face of Object.values(faces)) {
        for (const [i, a] of face.entries()) {
            const b = face[(i + 1) % face.length];
            const key = a < b ? a + ':' + b : b + ':' + a;
            const edge = edges.get(key);
            if (edge) edge.count++;
            else edges.set(key, { first: edges.size * 2, object: owners.get(String(a)), count: 1 });
        }
    }
    return [...edges.values()].filter(edge => edge.count !== 2);
}
