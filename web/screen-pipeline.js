const geometryFragment = `#version 300 es
precision highp float;
precision highp int;
in vec3 surfaceNormal;
in vec3 surfaceUv;
uniform sampler2D colorMap;
uniform bool singleSided;
uniform float cutoff;
uniform uint objectKey;
uniform uint materialKey;
layout(location=0) out vec4 normals;
layout(location=1) out vec4 objects;
layout(location=2) out vec4 materials;
vec4 packId(uint key) {
    return vec4(vec3(uvec3(key,key>>8,key>>16)&255u)/255.0,1.0);
}
void main() {
    if (singleSided && !gl_FrontFacing) discard;
    if (cutoff >= 0.0 && texture(colorMap,vec2(surfaceUv.x,1.0-surfaceUv.y)).a < cutoff) discard;
    vec3 n = normalize(surfaceNormal);
    normals = vec4(0.5 + (gl_FrontFacing ? n : -n)*0.5,1.0);
    objects = packId(objectKey);
    materials = packId(materialKey);
}`;

const screenVertex = `#version 300 es
void main() {
    vec2 p = vec2((gl_VertexID << 1) & 2, gl_VertexID & 2);
    gl_Position = vec4(p*2.0-1.0,0.0,1.0);
}`;

export function linkProgram(gl, vertex, fragment, attributes = []) {
    const program = gl.createProgram();
    try {
        for (const [type, source] of [[gl.VERTEX_SHADER, vertex], [gl.FRAGMENT_SHADER, fragment]]) {
            const shader = gl.createShader(type);
            gl.shaderSource(shader, source);
            gl.compileShader(shader);
            gl.attachShader(program, shader);
            gl.deleteShader(shader);
            if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) {
                throw new Error(gl.getShaderInfoLog(shader));
            }
        }
        attributes.forEach((name, index) => gl.bindAttribLocation(program, index, name));
        gl.linkProgram(program);
        if (!gl.getProgramParameter(program, gl.LINK_STATUS)) { throw new Error(gl.getProgramInfoLog(program)); }
        return program;
    } catch (error) {
        gl.deleteProgram(program);
        throw error;
    }
}

function uniforms(gl, program, names) {
    return Object.fromEntries(names.map(name => [name, gl.getUniformLocation(program, name)]));
}

const inputs = ['sceneMap', 'originalMap', 'normalMap', 'depthMap', 'objectMap', 'materialMap'];

export class ScreenPipeline {
    constructor(gl, passes, vertex, attributes) {
        this.gl = gl;
        this.stages = [];
        this.textures = [];
        this.frames = [];
        try {
            this.geometry = linkProgram(gl, vertex, geometryFragment, attributes);
            this.locations = uniforms(gl, this.geometry, ['camera','projection','singleSided','cutoff','objectKey','materialKey']);
            for (const pass of passes) {
                const program = linkProgram(gl, screenVertex, pass.fragment);
                this.stages.push({ program, locations: uniforms(gl, program, [...inputs, 'projection']) });
            }
        } catch (error) {
            this.dispose();
            throw error;
        }
    }

    releaseTargets() {
        this.frames.forEach(frame => this.gl.deleteFramebuffer(frame));
        this.textures.forEach(texture => this.gl.deleteTexture(texture));
        this.frames = [];
        this.textures = [];
    }

    dispose() {
        this.releaseTargets();
        if (this.geometry) { this.gl.deleteProgram(this.geometry); }
        for (const stage of this.stages) { this.gl.deleteProgram(stage.program); }
    }

    resize(width, height) {
        if (width === this.width && height === this.height) { return; }
        this.releaseTargets();
        const gl = this.gl;
        const texture = (format = gl.RGBA8) => {
            const handle = gl.createTexture();
            this.textures.push(handle);
            gl.bindTexture(gl.TEXTURE_2D, handle);
            gl.texStorage2D(gl.TEXTURE_2D, 1, format, width, height);
            gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST);
            gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
            return handle;
        };
        const frame = (colors, depth) => {
            const handle = gl.createFramebuffer();
            this.frames.push(handle);
            gl.bindFramebuffer(gl.FRAMEBUFFER, handle);
            const attachments = colors.map((map, index) => {
                const target = gl.COLOR_ATTACHMENT0 + index;
                gl.framebufferTexture2D(gl.FRAMEBUFFER, target, gl.TEXTURE_2D, map, 0);
                return target;
            });
            if (depth) { gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.DEPTH_ATTACHMENT, gl.TEXTURE_2D, depth, 0); }
            gl.drawBuffers(attachments);
            if (gl.checkFramebufferStatus(gl.FRAMEBUFFER) !== gl.FRAMEBUFFER_COMPLETE) {
                throw new Error('Screen pass framebuffer is incomplete');
            }
            return handle;
        };
        // Mesh uses an opaque WebGL canvas, so the copy target must be RGB.
        this.original = texture(gl.RGB8);
        this.normal = texture();
        this.objects = texture();
        this.materials = texture();
        this.depth = texture(gl.DEPTH_COMPONENT24);
        this.metadata = frame([this.normal, this.objects, this.materials], this.depth);
        this.scratch = [];
        for (let i = 0; i < Math.min(2, this.stages.length - 1); i++) {
            const map = texture();
            this.scratch.push({ map, frame: frame([map]) });
        }
        gl.bindFramebuffer(gl.FRAMEBUFFER, null);
        this.width = width;
        this.height = height;
    }

    drawGeometry(viewer, camera, projection) {
        const gl = this.gl;
        const loc = this.locations;
        gl.bindFramebuffer(gl.FRAMEBUFFER, this.metadata);
        gl.clearColor(0, 0, 0, 0);
        gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
        gl.useProgram(this.geometry);
        gl.uniformMatrix4fv(loc.camera, false, camera);
        gl.uniformMatrix4fv(loc.projection, false, projection);
        gl.bindVertexArray(viewer.surfaces.vertexArray);
        const objects = new Map();
        const materials = new Map();
        for (const group of viewer.groups) {
            if (!viewer.isObjectVisible(group.object)) { continue; }
            const texture = viewer.textures.get(group.texture);
            if (texture?.opacity === 0) { continue; }
            if (!objects.has(group.object)) { objects.set(group.object, objects.size + 1); }
            if (!materials.has(group.texture)) { materials.set(group.texture, materials.size + 1); }
            gl.uniform1ui(loc.objectKey, objects.get(group.object));
            gl.uniform1ui(loc.materialKey, materials.get(group.texture));
            gl.uniform1i(loc.singleSided, texture?.singleSided === true);
            gl.uniform1f(loc.cutoff, texture?.alphaCutoff ?? -1);
            gl.bindTexture(gl.TEXTURE_2D, texture?.handle || viewer.fallbackTexture);
            gl.drawArrays(gl.TRIANGLES, group.first, group.count);
        }
    }

    render(viewer, camera, projection) {
        const gl = this.gl;
        gl.activeTexture(gl.TEXTURE0);
        try {
            this.resize(gl.drawingBufferWidth, gl.drawingBufferHeight);
            gl.bindTexture(gl.TEXTURE_2D, this.original);
            gl.copyTexSubImage2D(gl.TEXTURE_2D, 0, 0, 0, 0, 0, this.width, this.height);
            this.drawGeometry(viewer, camera, projection);
            gl.bindVertexArray(null);
            gl.disable(gl.DEPTH_TEST);
            let scene = this.original;
            for (const [i, stage] of this.stages.entries()) {
                const target = i === this.stages.length - 1 ? null : this.scratch[i % 2];
                gl.bindFramebuffer(gl.FRAMEBUFFER, target?.frame ?? null);
                gl.useProgram(stage.program);
                gl.uniformMatrix4fv(stage.locations.projection, false, projection);
                const maps = [scene, this.original, this.normal, this.depth, this.objects, this.materials];
                for (const [unit, map] of maps.entries()) {
                    gl.activeTexture(gl.TEXTURE0 + unit);
                    gl.bindTexture(gl.TEXTURE_2D, map);
                    gl.uniform1i(stage.locations[inputs[unit]], unit);
                }
                gl.drawArrays(gl.TRIANGLES, 0, 3);
                scene = target?.map;
            }
        } finally {
            gl.bindFramebuffer(gl.FRAMEBUFFER, null);
            gl.activeTexture(gl.TEXTURE0);
            gl.enable(gl.DEPTH_TEST);
            gl.useProgram(viewer.program);
        }
    }
}
