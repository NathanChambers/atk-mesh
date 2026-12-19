// Regenerate the neutral studio lookup with three@0.187.0, esbuild and Playwright.
const { buildSync } = require('esbuild');
const { chromium } = require('playwright');
const fs = require('node:fs');
const path = require('node:path');

async function bake() {
    const bundle = buildSync({
        stdin: {
            contents: "import * as THREE from 'three'; import {RoomEnvironment} from 'three/addons/environments/RoomEnvironment.js'; window.THREE=THREE; window.RoomEnvironment=RoomEnvironment;",
            resolveDir: __dirname
        },
        nodePaths: (process.env.NODE_PATH || '').split(path.delimiter),
        bundle: true,
        write: false
    });
    const browser = await chromium.launch({ executablePath: process.env.CHROME_PATH, args: ['--use-angle=swiftshader'] });
    try {
        const page = await browser.newPage();
        await page.addScriptTag({ content: bundle.outputFiles[0].text });
        const { bytes, dfg } = await page.evaluate(() => {
            const renderer = new THREE.WebGLRenderer();
            const generator = new THREE.PMREMGenerator(renderer);
            const room = generator.fromScene(new RoomEnvironment());
            if (room.texture.mipmaps.length !== 6) { throw new Error('Unexpected studio mip count'); }

            const target = new THREE.WebGLRenderTarget(256, 768);
            const material = new THREE.ShaderMaterial({
                uniforms: { room: { value: room.texture } },
                vertexShader: 'void main() { gl_Position = vec4(position.xy, 0., 1.); }',
                fragmentShader: `
                    uniform samplerCube room;
                    void main() {
                        vec2 uv = gl_FragCoord.xy / vec2(256., 128.);
                        float phi = (uv.x - 0.5) * 6.28318530718;
                        float latitude = (fract(uv.y) - 0.5) * 3.14159265359;
                        vec3 ray = vec3(sin(phi) * cos(latitude), sin(latitude), cos(phi) * cos(latitude));
                        vec3 light = textureLod(room, ray, floor(uv.y)).rgb;
                        gl_FragColor = vec4(log2(1. + light) / 5., 1.);
                    }`
            });
            renderer.setRenderTarget(target);
            renderer.render(new THREE.Mesh(new THREE.PlaneGeometry(2, 2), material), new THREE.Camera());
            const pixels = new Uint8Array(256 * 768 * 4);
            renderer.readRenderTargetPixels(target, 0, 0, 256, 768, pixels);
            const standard = new THREE.MeshStandardMaterial();
            const scene = new THREE.Scene();
            scene.environment = room.texture;
            scene.add(new THREE.Mesh(new THREE.PlaneGeometry(), standard));
            const camera = new THREE.OrthographicCamera(-1,1,1,-1,0.1,5);
            camera.position.z = 2;
            renderer.render(scene, camera);
            const lookup = renderer.properties.get(standard).uniforms.dfgLUT.value.image.data;
            const dfg = Array.from(lookup, value => Math.round(255 * THREE.DataUtils.fromHalfFloat(value)));
            return { bytes: Array.from(pixels.filter((_, index) => index % 4 === 0)), dfg };
        });
        if (!bytes.some(value => value > 50)) { throw new Error('Empty studio'); }
        const data = Buffer.from(bytes).toString('base64');
        if (dfg.length !== 512) { throw new Error('Unexpected DFG dimensions'); }
        const brdf = Buffer.from(dfg).toString('base64');
        fs.writeFileSync(path.join(__dirname, '../web/studio.js'), "export default '" + data + "';\nexport const dfg = '" + brdf + "';\n");
    } finally {
        await browser.close();
    }
}

bake();
