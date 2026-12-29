import { viewerCaptures } from './viewer-captures.js';
import { inspection } from './inspection.js';
import { still, reviewFeedback } from './review-feedback.js';
import { ModelViewer } from './renderer.js';
import { ObjectInspector } from './objects.js';
import { createAnimationSampler } from './animation.js';
import { ProjectBrowser } from './project-browser.js';

const element = id => document.getElementById(id);
let workspaceTarget = new URLSearchParams(window.location.search).get('workspace');
const queryFor = path => path === null ? '' : `?${new URLSearchParams({ workspace: path })}`;
let workspaceQuery = queryFor(workspaceTarget);
let pendingLevel = null;
let viewer = null;
let geometryKey = null;
let savedStateTag = null;
let timer = null;
let stopped = false;
let controller = null;
let events = null;
let eventsOpen = false;
let nextEventAttempt = 0;
let refreshPending = false;
let graphicsError = null;
let inspector = null;
let workspace = null;
let savedViewerSnapshot = null;
let captures = null;
let modelRevision = null;
let regionCache = null;
let workspaceMode = null;
let directProjects = false;
const projectBrowser = new ProjectBrowser(selectWorkspace, fuzzySearchScore);
let nextDiscovery = 0;
let animation = null;
let clipMatches = [];
let clipHighlight = -1;
let viewerMode = 'mesh';
const renderModes = { mesh: 'shaded', animation: 'vertex_color_shaded' };
const rigDisplay = { bones: false, hierarchy: false, joints: false, mesh: true };

function separateAxisEndpoints(endpoints) {
    // Keep the 26 px targets and their focus outlines clear of each other.
    const spacing = 34;
    for (let pass = 0; pass < 12; pass++) {
        let separated = true;
        for (let first = 0; first < endpoints.length; first++) {
            const a = endpoints[first];
            for (let second = first + 1; second < endpoints.length; second++) {
                const b = endpoints[second];
                const dx = b.x - a.x;
                const dy = b.y - a.y;
                const distance = Math.hypot(dx, dy);
                if (distance >= spacing - 0.01) { continue; }

                const adjustment = (spacing - distance) / 2;
                const x = distance > 0.01 ? dx / distance : 1;
                const y = distance > 0.01 ? dy / distance : 0;
                a.x -= x * adjustment;
                a.y -= y * adjustment;
                b.x += x * adjustment;
                b.y += y * adjustment;
                separated = false;
            }
        }
        if (separated) { break; }
    }
}

function setupCameraGizmo() {
    const directions = [
        ['right', 'axis-x', [1, 0, 0], Math.PI / 2, 0],
        ['left', 'axis-x', [-1, 0, 0], -Math.PI / 2, 0],
        ['top', 'axis-y', [0, 1, 0], 0, Math.PI / 2],
        ['bottom', 'axis-y', [0, -1, 0], 0, -Math.PI / 2],
        ['front', 'axis-z', [0, 0, 1], 0, 0],
        ['back', 'axis-z', [0, 0, -1], Math.PI, 0],
    ];
    const axes = directions.map(([name, color, direction, yaw, pitch]) => {
        const button = element(`camera-${name}`);
        const line = document.createElement('span');
        button.addEventListener('click', () => {
            viewer.setCameraAngles(yaw, pitch);
            viewer.turntable = false;
            element('turntable').setAttribute('aria-pressed', 'false');
            updateAxes();
        });
        return { button, line, color, direction };
    });
    element('camera-axis-lines').replaceChildren(...axes.map(axis => axis.line));

    let lastYaw = null;
    let lastPitch = null;
    function updateAxes() {
        const { yaw, pitch } = viewer;
        if (yaw === lastYaw && pitch === lastPitch) { return; }

        lastYaw = yaw;
        lastPitch = pitch;
        const right = [Math.cos(yaw), 0, -Math.sin(yaw)];
        const up = [-Math.sin(yaw) * Math.sin(pitch), Math.cos(pitch), -Math.cos(yaw) * Math.sin(pitch)];
        const facing = [Math.sin(yaw) * Math.cos(pitch), Math.sin(pitch), Math.cos(yaw) * Math.cos(pitch)];
        const endpoints = axes.map(axis => {
            const { direction } = axis;
            const project = basis => basis.reduce((sum, value, index) => sum + value * direction[index], 0);
            return { ...axis, depth: project(facing), x: 46 * project(right), y: -46 * project(up) };
        });
        separateAxisEndpoints(endpoints);
        for (const { button, line, color, depth, x, y } of endpoints) {
            const rear = depth < -0.0001 ? ' rear' : '';
            button.className = `camera-axis ${color}${rear}`;
            line.className = `camera-axis-line ${color}${rear}`;
            button.setAttribute('style', `transform: translate(calc(-50% + ${x}px), calc(-50% + ${y}px)); z-index: ${Math.round((depth + 1) * 10) + 1}`);
            button.setAttribute('aria-pressed', String(depth >= 1 - 1e-8));
            line.setAttribute('style', `width: ${Math.hypot(x, y)}px; transform: rotate(${Math.atan2(y, x)}rad)`);
        }
    }

    for (const [projection, orthographic] of [['perspective', false], ['orthographic', true]]) {
        element(projection).addEventListener('click', () => {
            viewer.setOrthographic(orthographic);
            syncProjectionButtons();
        });
    }
    syncProjectionButtons();
    updateAxes();
    return updateAxes;
}

function syncProjectionButtons() {
    const { orthographic } = viewer;
    element('perspective').setAttribute('aria-pressed', String(!orthographic));
    element('orthographic').setAttribute('aria-pressed', String(orthographic));
}

function viewerSnapshot() {
    return JSON.stringify({
        camera: viewer.saveCamera(),
        grid: viewer.grid,
        turntable: viewer.turntable,
        viewerMode,
        renderModes: { ...renderModes },
        studio: { lightDirection: viewer.lightDirection, exposure: viewer.exposure, environmentIntensity: viewer.environmentIntensity },
        hiddenObjects: [...viewer.hiddenObjects].sort(),
        selectedObjects: [...inspector.selectedObjects].sort(),
        objectsOpen: element('objects-panel').hidden === false,
        expandedCollections: [...inspector.expandedCollections].sort(),
        rigDisplay,
        clip: animation === null ? null : { name: animation.name, time: animation.time },
    });
}

function saveWorkspaceView() {
    if (workspace === null || savedViewerSnapshot === null) { return; }

    const snapshot = viewerSnapshot();
    if (snapshot === savedViewerSnapshot) { return; }

    try {
        window.localStorage.setItem(`atk-mesh:workspace-view:1:${workspace}`, snapshot);
        savedViewerSnapshot = snapshot;
    } catch {
        // Viewing remains available if the browser disables storage or its quota is full.
    }
}

function restoreWorkspaceView() {
    let state;
    try {
        const saved = window.localStorage.getItem(`atk-mesh:workspace-view:1:${workspace}`)
            ?? window.localStorage.getItem(`gpt-mesh:workspace-view:1:${workspace}`);
        state = JSON.parse(saved);
    } catch {
        state = null;
    }
    if (state && typeof state === 'object') { applyViewerView(state); }
    else { selectRenderMode(renderModes[viewerMode]); }
}

function applyViewerView(state) {
    for (const control of document.querySelectorAll('[data-studio]')) {
        const value = state?.studio?.[control.dataset.studio];
        if (Number.isFinite(value)) {
            control.value = value;
            control.dispatchEvent(new Event('input'));
        }
    }
    if (state === null || typeof state !== 'object') { return; }

    viewer.restoreCamera(state.camera);
    syncProjectionButtons();
    for (const name of ['grid', 'turntable']) {
        if (typeof state[name] !== 'boolean') { continue; }

        viewer[name] = state[name];
        element(name).setAttribute('aria-pressed', String(viewer[name]));
    }
    const modes = new Set([...document.querySelectorAll('[data-render-mode]')].map(button => button.dataset.renderMode));
    for (const name of Object.keys(renderModes)) {
        const mode = state.renderModes?.[name];
        if (modes.has(mode) || isShaderOverride(mode)) { renderModes[name] = mode; }
    }
    for (const name of Object.keys(rigDisplay)) {
        const enabled = state.rigDisplay?.[name];
        if (typeof enabled !== 'boolean') { continue; }

        rigDisplay[name] = enabled;
        element(`animation-${name}`).setAttribute('aria-pressed', String(enabled));
    }
    viewer.showAllObjects();
    if (Array.isArray(state.hiddenObjects)) {
        for (const id of state.hiddenObjects) {
            if (typeof id === 'string') { viewer.setObjectVisible(id, false); }
        }
    }
    if (Array.isArray(state.expandedCollections)) {
        inspector.expandedCollections = new Set(state.expandedCollections.filter(id => typeof id === 'string'));
        inspector.setMesh(viewer.mesh);
    } else {
        inspector.updateVisibility();
    }
    inspector.selectObjects(Array.isArray(state.selectedObjects) ? state.selectedObjects : []);
    inspector.setOpen(state.objectsOpen === true);
    selectViewerMode(state.viewerMode === 'animation' ? 'animation' : 'mesh');
    selectRenderMode(renderModes[viewerMode]);
    if (typeof state.clip?.name === 'string' && Number.isFinite(state.clip.time)) {
        selectAnimation(state.clip.name, { time: Math.max(0, state.clip.time), playing: false });
    }
}

function showAnimationFrame() {
    if (viewerMode !== 'animation' || viewer.contextLost === true) { return; }

    let transforms = null;
    if (animation !== null) {
        const { samplePose, writeNormal, writeSurface, boneTransforms } = animation.sampler;
        viewer.setPose(samplePose(animation.time, true), writeNormal, writeSurface);
        if (rigDisplay.bones === true || rigDisplay.hierarchy === true || rigDisplay.joints === true) { transforms = boneTransforms(); }

        const time = element('animation-time');
        time.value = animation.time;
        time.setAttribute('aria-valuetext', `${animation.time.toFixed(2)} seconds`);
    }
    viewer.setRigPose(transforms, rigDisplay);
}

function availableClips(mesh) {
    return mesh?.motion?.clips ?? mesh?.rig?.clips ?? {};
}

function selectAnimation(name, previous = null) {
    const clips = availableClips(viewer.mesh);
    const clip = Object.hasOwn(clips, name) ? clips[name] : null;
    animation = clip === null ? null : {
        name, clip, sampler: createAnimationSampler(viewer.mesh, clip),
        time: Math.min(previous?.time ?? 0, clip.duration),
        playing: previous?.playing ?? viewerMode === 'animation',
    };
    element('animation-play').disabled = animation === null;
    element('animation-play').textContent = animation?.playing === true ? 'Pause' : 'Play';
    const clipName = element('animation-clip-name');
    clipName.textContent = animation?.name ?? 'Rest pose';
    clipName.title = clipName.textContent;
    for (const button of element('rigid-clips').children) {
        button.setAttribute('aria-pressed', String(button.textContent === name));
    }
    const time = element('animation-time');
    time.disabled = animation === null;
    time.max = clip?.duration ?? 1;
    time.value = animation?.time ?? 0;
    if (animation === null) {
        time.removeAttribute('aria-valuetext');
        if (viewer.contextLost === false) { viewer.setMesh(viewer.mesh); }
    }
    showAnimationFrame();
}

function syncAnimationControls(mesh) {
    const bones = mesh.rig?.bones ?? [];
    const clips = availableClips(mesh);
    const quick = element('rigid-clips');
    const names = Object.keys(clips);
    quick.hidden = !mesh.motion || !names.length || names.length > 3;
    element('skeleton-tools').hidden = !quick.hidden;
    quick.replaceChildren(...(quick.hidden ? [] : names.map(name => {
        const button = document.createElement('button');
        button.type = 'button';
        button.textContent = name;
        button.title = 'Play ' + name;
        button.addEventListener('click', () => selectAnimation(name));
        return button;
    })));
    element('animation-bones').disabled = !bones.some(bone => bone.tail != null);
    element('animation-hierarchy').disabled = !bones.some(bone => bone.parent != null);
    element('animation-joints').disabled = bones.length === 0;

    if (animation !== null) { selectAnimation(animation.name, animation); }
    else { showAnimationFrame(); }
    element('animation-clip-open').disabled = Object.keys(clips).length === 0;
    if (element('animation-clip-picker').open === true) { renderClipMatches(); }
}

function renderClipMatches() {
    const clips = availableClips(viewer.mesh);
    const search = element('animation-clip-search');
    const terms = search.value.trim().toLowerCase().split(/\s+/).filter(Boolean);
    clipMatches = [['', 'Rest pose'], ...Object.keys(clips).map(name => [name, name])]
        .map(([name, label]) => ({ name, label, score: fuzzySearchScore(label, terms) }))
        .filter(match => Number.isFinite(match.score))
        .sort((left, right) => left.score - right.score);
    const selected = animation?.name ?? '';
    const options = clipMatches.map(({ name, label }, index) => {
        const option = document.createElement('div');
        option.id = `animation-clip-option-${index}`;
        option.setAttribute('role', 'option');
        option.setAttribute('aria-selected', String(name === selected));
        option.title = label;
        const title = document.createElement('span');
        title.textContent = label;
        if (name !== '') {
            const duration = document.createElement('small');
            duration.textContent = `${Number(clips[name].duration.toPrecision(4))} s`;
            option.replaceChildren(title, duration);
        } else {
            option.replaceChildren(title);
        }
        option.addEventListener('mousedown', event => event.preventDefault());
        option.addEventListener('click', () => chooseClip(name));
        return option;
    });
    element('animation-clip-results').replaceChildren(...options);
    element('animation-empty').hidden = options.length > 0;
    const current = terms.length === 0 ? clipMatches.findIndex(match => match.name === selected) : -1;
    highlightClip(Math.max(0, current));
}

function highlightClip(index) {
    const search = element('animation-clip-search');
    const options = element('animation-clip-results').children;
    clipHighlight = options.length === 0 ? -1 : index;
    if (clipHighlight === -1) {
        search.removeAttribute('aria-activedescendant');
        return;
    }

    for (const [position, option] of Array.from(options).entries()) {
        if (position === index) { option.setAttribute('data-highlighted', ''); }
        else { option.removeAttribute('data-highlighted'); }
    }
    const active = options[index];
    search.setAttribute('aria-activedescendant', active.id);
    if (document.activeElement === search) { active.scrollIntoView({ block: 'nearest' }); }
}

function chooseClip(name) {
    if (viewer.mesh === null) { return; }

    selectAnimation(name);
    element('animation-clip-picker').close();
}

function seekAnimation(time) {
    if (animation === null) { return; }

    animation.time = Math.max(0, Math.min(animation.clip.duration, time));
    animation.playing = false;
    element('animation-play').textContent = 'Play';
    showAnimationFrame();
}

function advanceAnimation(seconds) {
    if (viewerMode !== 'animation' || animation?.playing !== true || seconds <= 0) { return; }

    animation.time += seconds;
    const { duration, looping } = animation.clip;
    if (animation.time >= duration) {
        animation.time = looping ? animation.time % duration : duration;
        if (!looping) {
            animation.playing = false;
            element('animation-play').textContent = 'Play';
        }
    }
    showAnimationFrame();
}

const shaderPicker = element('shader-picker');
const shaderOptions = element('shader-options');
let styleRequest = 0;
let projectLabel = 'Project default';

function isShaderOverride(mode) {
    return typeof mode === 'string' && /^(style|instance|shader):[a-zA-Z0-9_.-]{1,80}$/.test(mode);
}

function updateShaderLabel(mode) {
    const label = element('shader-label');
    let title = '';
    for (const button of document.querySelectorAll('#shader-picker [data-render-mode], #shader-picker [data-pick]')) {
        const active = (button.dataset.pick ?? button.dataset.renderMode) === mode;
        button.setAttribute('aria-pressed', String(active));
        if (active) { title = mode === 'style' ? projectLabel : button.textContent; }
    }
    if (isShaderOverride(mode)) { title = mode.split(':')[1]; }
    label.textContent = title || 'Shader';
    shaderPicker.toggleAttribute('data-active', Boolean(title));
    const summary = shaderPicker.querySelector('summary');
    summary.title = title ? 'Shader: ' + title : 'Choose shader';
    summary.setAttribute('aria-label', summary.title);
}

function showShaderOptions(data) {
    projectLabel = data.active || (viewer.defaultSurface === 17 ? 'Simple Lit' : 'Standard PBR');
    shaderPicker.querySelector('[data-render-mode="style"]').textContent = 'Project default · ' + projectLabel;
    const options = [];
    for (const [kind, heading, names] of [
        ['style', 'Project styles', data.styles],
        ['instance', 'Material instances', data.instances],
        ['shader', 'Custom shaders', data.shaders]
    ]) {
        if (!names?.length) { continue; }
        const group = document.createElement('span');
        group.className = 'shader-heading';
        group.textContent = heading;
        options.push(group);
        for (const name of names) {
            const button = document.createElement('button');
            button.type = 'button';
            button.dataset.pick = kind + ':' + name;
            button.textContent = name;
            options.push(button);
        }
    }
    shaderOptions.replaceChildren(...options);
    updateShaderLabel(renderModes[viewerMode]);
}

window.addEventListener('focus', () => {
    if (viewer?.displayMode === 'style' || shaderPicker.open) { refreshStyle(); }
});
async function refreshStyle() {
    const ticket = ++styleRequest;
    const mode = renderModes[viewerMode];
    const pick = isShaderOverride(mode) ? mode : mode === 'style' ? 'project' : 'catalog';
    const params = new URLSearchParams({ pick });
    if (workspaceTarget !== null) { params.set('workspace', workspaceTarget); }
    try {
        const { result } = await checkedJson(await fetch('/project-style?' + params, { cache: 'no-store' }));
        if (ticket !== styleRequest) { return; }
        const data = result ?? { program: null };
        if (pick !== 'catalog') { viewer.setStyle(data.program); }
        showShaderOptions(data);
    } catch (error) {
        if (ticket !== styleRequest) { return; }
        if (isShaderOverride(mode)) {
            selectRenderMode('style');
        } else if (mode === 'style') {
            viewer.setStyle(null);
        }
        element('notice').textContent = 'Shader: ' + error.message;
        element('notice').hidden = false;
    }
}

function selectRenderMode(mode) {
    ++styleRequest;
    renderModes[viewerMode] = mode;
    viewer.displayMode = isShaderOverride(mode) ? 'style' : mode;
    if (document.body) element('active-mode').textContent = mode === 'shaded' ? 'Neutral clay' : mode.replaceAll('_', ' ');
    updateShaderLabel(mode);
    if (viewer.displayMode === 'style') { refreshStyle(); }
    viewer.dirty = true;
    const debug = element('debug-views');
    let debugActive = false;
    for (const button of document.querySelectorAll('[data-render-mode]')) {
        const active = button.dataset.renderMode === mode;
        button.setAttribute('aria-pressed', String(active));
        if (active === true && debug.contains(button)) { debugActive = true; }
    }
    debug.toggleAttribute('data-active', debugActive);
    debug.querySelector('summary').setAttribute('aria-label', debugActive ? 'Debug (active)' : 'Debug');
}

function selectViewerMode(mode) {
    if (mode === viewerMode) { return; }

    if (viewerMode === 'animation' && animation !== null) {
        animation.playing = false;
        element('animation-play').textContent = 'Play';
        if (viewer.contextLost === false) { viewer.setMesh(viewer.mesh); }
    }

    viewerMode = mode;
    if (mode === 'mesh') { viewer.setRigPose(null, { bones: false, joints: false, mesh: true }); }
    for (const button of document.querySelectorAll('[data-viewer-mode]')) {
        button.setAttribute('aria-pressed', String(button.dataset.viewerMode === mode));
    }
    element('animation-controls').hidden = mode !== 'animation';
    selectRenderMode(renderModes[mode]);
    if (mode === 'animation' && animation === null && viewer.mesh?.motion) {
        const rest = Object.entries(availableClips(viewer.mesh)).find(([, clip]) =>
            Object.values(clip.tracks).every(([key]) =>
                [...(key.rotation ?? []), ...(key.translation ?? [])].every(value => value === 0)));
        if (rest) { selectAnimation(rest[0], { time: 0, playing: false }); }
    }
    showAnimationFrame();
}

function setConnection(connected) {
    element('connection').textContent = connected === true ? 'Live' : 'Reconnecting';
    element('connection-dot').className = connected === true ? 'live' : 'offline';
}

function showState(state, fileKey = null) {
    const nextGeometryKey = fileKey ?? JSON.stringify([state.mesh.vertices, state.mesh.faces, state.mesh.objects, state.mesh.flat_faces, state.mesh.panel_normals, state.mesh.collections, state.mesh.primary_collections, state.mesh.uvs, state.mesh.textures, state.mesh.face_textures, state.mesh.vertex_colors, state.mesh.rig, state.mesh.motion, state.mesh.form_guides]);
    if (nextGeometryKey !== geometryKey) {
        const firstLoad = geometryKey === null;
        viewer.setMesh(state.mesh);
        if (firstLoad) {
            ++styleRequest;
            viewer.setStyle(null);
            shaderOptions.replaceChildren();
            projectLabel = 'Project default';
            renderModes.animation = state.mesh.motion && state.mesh.textures ? 'material' : 'vertex_color_shaded';
            renderModes.mesh = state.mesh.default_shader ? 'style' : 'shaded';
            if (workspace === null) { selectRenderMode(renderModes[viewerMode]); }
        }
        inspector.setMesh(state.mesh);
        syncAnimationControls(state.mesh);
        geometryKey = nextGeometryKey;
    }
    element('form-guides').hidden = Object.keys(state.mesh.form_guides || {}).length === 0;
    const revision = state.revision;
    modelRevision = revision;
    element('revision').textContent = revision === null ? '' : `rev ${revision}`;
    const vertexCount = Object.keys(state.mesh.vertices).length;
    const faceCount = Object.keys(state.mesh.faces).length;
    const objectCount = Object.keys(state.mesh.objects || {}).length;
    element('statistics').textContent = `${objectCount} objects · ${vertexCount.toLocaleString()} vertices · ${faceCount.toLocaleString()} faces · ${viewer.groups?.reduce((sum, group) => sum + group.count / 3, 0).toLocaleString()} tris`;
}

async function readJson(path, options) {
    const response = await fetch(path, options);
    return checkedJson(response);
}

async function checkedJson(response) {
    const data = await response.json();
    if (data.ok !== true) { throw new Error(data.error || 'Unable to read the model.'); }
    return data;
}

const techniques = element('techniques');
techniques.querySelector('form').addEventListener('submit', async event => {
    event.preventDefault();
    const intent = techniques.querySelector('input').value.trim();
    const output = techniques.querySelector('[role="status"]');
    const button = techniques.querySelector('button');
    button.disabled = true;
    output.textContent = 'Searching…';
    try {
        const data = await readJson('/api/techniques?intent=' + encodeURIComponent(intent));
        const cards = data.result.techniques;
        output.textContent = cards.length ? '' : 'Try describing a shape, contact or material. Use * to browse.';
        for (const card of cards) {
            const heading = document.createElement('strong');
            heading.textContent = card.technique;
            const description = document.createElement('p');
            description.textContent = card.approach;
            const commands = document.createElement('code');
            commands.textContent = card.commands.join(' · ');
            output.append(heading, description, commands);
        }
    } catch (error) {
        output.textContent = error.message;
    } finally {
        button.disabled = false;
    }
});

let explorerPaths = [];
function meshStructure() {
    const objects = viewer?.mesh?.objects ?? {};
    const used = new Set();
    const object = id => ({id, name: objects[id].name || id, members: [id]});
    const groups = Object.entries(viewer?.mesh?.collections ?? {}).map(([id, collection]) => {
        const members = collection.objects.map(String).filter(key => objects[key]);
        members.forEach(key => used.add(key));
        return {id: 'collection/' + id, name: collection.name, members, children: members.map(object)};
    });
    return [...groups, ...Object.keys(objects).filter(key => !used.has(key)).map(object)];
}

window.ATKExplorer?.mount({
    tool: 'mesh',
    current: () => workspaceTarget,
    version: () => modelRevision,
    assets: () => explorerPaths.map(id => {
        const parts = id.replaceAll('\\', '/').replace(/^\.mesh\/workspaces\//, '').split('/');
        const name = parts.pop();
        return {id, name, folder: parts.join('/'), uri: 'atk://mesh/mesh-' + name};
    }),
    open: item => selectWorkspace(item.id),
    structure: meshStructure,
    select: part => { inspector.setOpen(true); inspector.selectObjects(part.members); },
    actions: part => ({
        Isolate: () => viewer.isolateObjects(part.members),
        'Show all': () => viewer.showAllObjects(),
        Frame: () => { if (part.members.length) viewer.frame(part.members[0]); }
    })
});

async function discoverWorkspaces(options) {
    const data = await readJson('/workspaces', options);
    const firstDiscovery = workspaceMode === null;
    workspaceMode = data.result.mode;
    directProjects = data.result.project_file === true;
    const projectViewer = workspaceMode === 'viewer';
    element('workspace-open').hidden = !projectViewer;
    if (projectViewer === false) { return; }

    const paths = data.result.workspaces.map(workspace => workspace.path);
    explorerPaths = paths;
    syncLevels(paths);
    element('workspace-path').textContent = workspaceTarget ?? 'No workspace selected';
    element('workspace-path').title = workspaceTarget ?? '';
    projectBrowser.setWorkspaces(paths);
    if (!window.ATKExplorer && firstDiscovery && workspaceTarget === null && !new URLSearchParams(window.location.search).has('view_snapshots')) {
        openWorkspacePicker();
    }
}

function syncLevels(paths) {
    const picker = element('lod-level');
    const pattern = /^(.*\/)?lod(\d+)$/i;
    const current = workspaceTarget?.match(pattern);
    const levels = current ? paths.filter(path => {
        const match = path.match(pattern);
        return match && match[1] === current[1];
    }).sort((a, b) => a.localeCompare(b, undefined, { numeric: true })) : [];
    picker.hidden = levels.length < 2 || !levels.includes(workspaceTarget);
    if (picker.hidden) { return; }
    picker.replaceChildren(...levels.map(path => {
        const option = document.createElement('option');
        option.value = path;
        option.textContent = 'LOD ' + path.match(pattern)[2];
        return option;
    }));
    picker.value = pendingLevel ?? workspaceTarget;
}

function activateLevel(path) {
    saveWorkspaceView();
    events?.close();
    events = null;
    eventsOpen = false;
    workspaceTarget = workspace = path;
    workspaceQuery = queryFor(path);
    viewer.textureQuery = workspaceQuery;
    savedStateTag = null;
    regionCache = null;
    ++styleRequest;
    const url = new URL(window.location.href);
    url.searchParams.set('workspace', path);
    window.history.replaceState(null, '', url);
    element('workspace-path').textContent = path;
    element('workspace-path').title = path;
    window.dispatchEvent(new Event('atk-assets-changed'));
    connectUpdates();
}

function fuzzySearchScore(label, terms) {
    const name = label.toLowerCase();
    let score = 0;
    for (const term of terms) {
        const exact = name.indexOf(term);
        if (exact !== -1) {
            score += exact / (name.length + 1);
            continue;
        }

        let cursor = 0;
        for (const character of term) {
            const position = name.indexOf(character, cursor);
            if (position === -1) { return Infinity; }
            cursor = position + 1;
        }
        score += 1 + cursor / (name.length + 1);
    }
    return score;
}

function openWorkspacePicker() {
    const alreadyOpen = element('workspace-picker').open === true;
    projectBrowser.open(workspaceTarget);
    if (alreadyOpen) { return; }
    nextDiscovery = 0;
    if (typeof EventSource === 'function') { requestRefresh(); }
}

function selectWorkspace(path) {
    const picker = element('lod-level');
    if (!picker.hidden && [...picker.options].some(option => option.value === path)) {
        element('workspace-picker').close();
        picker.value = path;
        picker.dispatchEvent(new Event('change'));
        return;
    }
    if (path === workspaceTarget) {
        element('workspace-picker').close();
        return;
    }

    saveWorkspaceView();
    const url = new URL(window.location.href);
    url.searchParams.set('workspace', path);
    window.location.assign(url);
}

function requestRefresh() {
    if (stopped) { return; }
    clearTimeout(timer);
    if (controller !== null) {
        refreshPending = true;
    } else {
        refresh();
    }
}

function connectUpdates() {
    if (events !== null || typeof EventSource !== 'function' || Date.now() < nextEventAttempt) { return; }
    if (workspaceMode === 'viewer' && workspaceTarget === null) { return; }

    const query = workspaceMode === 'viewer' ? workspaceQuery : '';
    const stream = new EventSource('/api/events' + query);
    events = stream;
    stream.addEventListener('open', () => {
        eventsOpen = true;
        requestRefresh();
    });
    stream.addEventListener('change', requestRefresh);
    stream.addEventListener('error', () => {
        eventsOpen = false;
        if (stream.readyState === EventSource.CLOSED) {
            events = null;
            nextEventAttempt = Date.now() + 1000;
        }
        requestRefresh();
    });
}

async function refresh() {
    if (stopped === true) { return; }

    controller = new AbortController();
    const timeout = setTimeout(() => controller.abort(), 5000);
    let retrySnapshot = false;
    try {
        const options = { signal: controller.signal, cache: 'no-store' };
        if (workspaceMode === null || (element('workspace-picker').open === true && Date.now() >= nextDiscovery)) {
            await discoverWorkspaces(options);
            nextDiscovery = Date.now() + 5000;
        }
        if (stopped === true) { return; }

        connectUpdates();
        if (workspaceMode === 'viewer' && workspaceTarget === null) {
            element('notice').textContent = graphicsError ?? 'Choose a workspace with the folder button or Ctrl+P.';
            element('notice').hidden = false;
            setConnection(true);
            return;
        }

        const level = pendingLevel;
        const query = level !== null ? queryFor(level) : workspaceMode === 'viewer' ? workspaceQuery : '';
        if (level === null && workspaceMode === 'viewer' && eventsOpen === false) {
            const metadata = await readJson('/state/meta' + query, options);
            if (stopped === true) { return; }
            if (savedStateTag !== null && metadata.result.tag === savedStateTag) {
                setConnection(true);
                element('notice').hidden = graphicsError === null;
                return;
            }
        }

        const request = level !== null || savedStateTag === null ? options : { ...options, headers: { 'If-None-Match': savedStateTag } };
        if (directProjects) { clearTimeout(timeout); }
        const response = await fetch((directProjects ? '/viewer-project.json' : '/state') + query, request);
        if (stopped === true) { return; }
        if (response.status === 304) {
            setConnection(true);
            element('notice').hidden = graphicsError === null;
            return;
        }
        const tag = response.headers?.get('ETag');
        const data = directProjects && response.ok
            ? { result: await response.json(), workspace: level ?? workspaceTarget }
            : await checkedJson(response);
        if (stopped === true) { return; }

        if (level !== pendingLevel) { return; }
        if (level !== null) {
            pendingLevel = null;
            activateLevel(level);
        }
        element('objects-open').disabled = false;
        let restoreView = false;
        if (typeof data.workspace === 'string') {
            if (workspace !== data.workspace) {
                saveWorkspaceView();
                viewer.showAllObjects();
                inspector.resetExpansion();
                geometryKey = null;
                workspace = data.workspace;
                restoreView = true;
            }
            if (workspaceMode !== 'viewer') {
                const path = data.workspace.startsWith('\\\\?\\') ? data.workspace.slice(4) : data.workspace;
                element('workspace-path').textContent = path;
                element('workspace-path').title = path;
            }
        }
        element('model-name').textContent = workspaceMode === 'viewer' ? 'Saved model' : 'Live model';
        showState(data.result, directProjects && tag ? workspaceTarget + ':' + tag : null);
        if (level !== null) {
            if (viewer.displayMode === 'style') { refreshStyle(); }
            savedViewerSnapshot = viewerSnapshot();
        }
        if (restoreView === true) {
            restoreWorkspaceView();
            savedViewerSnapshot = viewerSnapshot();
        }
        await viewer.texturesReady;
        if (stopped) { return; }
        savedStateTag = response.headers?.get('ETag') ?? null;
        captures?.afterLoad();
        if (graphicsError !== null) { element('notice').textContent = graphicsError; }
        setConnection(true);
        element('notice').hidden = graphicsError === null;
    } catch (error) {
        if (stopped === true) { return; }

        if (pendingLevel !== null) {
            pendingLevel = null;
            element('lod-level').value = workspaceTarget;
        }
        setConnection(false);
        element('notice').hidden = false;
        if ((error instanceof TypeError && /fetch|network|load failed/i.test(error.message)) || error.name === 'AbortError') {
            retrySnapshot = true;
            element('notice').textContent = geometryKey === null ? 'Waiting for the mesh server. Retrying automatically…' : 'Connection interrupted. Showing the last model; retrying automatically…';
        } else {
            element('notice').textContent = error.message;
        }
        if (graphicsError !== null) { element('notice').textContent = graphicsError; }
    } finally {
        clearTimeout(timeout);
        controller = null;
        if (stopped === false) {
            if (refreshPending === true) {
                refreshPending = false;
                timer = setTimeout(refresh, 0);
            } else if (retrySnapshot === true || (eventsOpen === false && (workspaceMode !== 'viewer' || workspaceTarget !== null || typeof EventSource !== 'function'))) {
                timer = setTimeout(refresh, document.hidden === true ? 2000 : 400);
            } else if (element('workspace-picker').open === true) {
                timer = setTimeout(refresh, 5000);
            }
        }
    }
}

function initialize() {
    try {
        viewer = new ModelViewer(element('viewport'));
        viewer.textureQuery = workspaceQuery;
    } catch (error) {
        element('notice').textContent = error.message;
        element('connection').textContent = 'Viewer unavailable';
        document.querySelectorAll('button').forEach(button => { button.disabled = true; });
        return;
    }
    inspector = new ObjectInspector(viewer);
    element('lod-level').addEventListener('change', event => {
        pendingLevel = event.target.value === workspaceTarget ? null : event.target.value;
        requestRefresh();
    });
    captures = viewerCaptures({ tool: 'atk-mesh', capture: captureContext, restore: restoreCapture, thumbnail: () => still(viewer, null, 180) });
    const review = workspaceTarget !== null && reviewFeedback(viewer, inspector, captureContext, applyViewerView);
    if (document.body) inspection(viewer, inspector, review || null);
    const updateCameraGizmo = setupCameraGizmo();
    viewer.onAnimationFrame = seconds => {
        updateCameraGizmo();
        advanceAnimation(seconds);
    };
    const clipSearch = element('animation-clip-search');
    const clipPicker = element('animation-clip-picker');
    element('animation-clip-open').addEventListener('click', () => {
        clipSearch.value = '';
        clipPicker.showModal();
        renderClipMatches();
    });
    clipPicker.addEventListener('click', event => { if (event.target === clipPicker) { clipPicker.close(); } });
    clipSearch.addEventListener('input', renderClipMatches);
    clipSearch.addEventListener('keydown', event => {
        if (event.isComposing === true || clipHighlight === -1) { return; }

        if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
            event.preventDefault();
            const step = event.key === 'ArrowDown' ? 1 : -1;
            highlightClip((clipHighlight + step + clipMatches.length) % clipMatches.length);
        } else if (event.key === 'Enter') {
            event.preventDefault();
            chooseClip(clipMatches[clipHighlight].name);
        }
    });
    element('animation-play').addEventListener('click', event => {
        if (animation === null) { return; }

        animation.playing = !animation.playing;
        if (animation.playing === true && animation.time === animation.clip.duration) { animation.time = 0; }
        event.target.textContent = animation.playing ? 'Pause' : 'Play';
    });
    element('animation-time').addEventListener('input', event => {
        seekAnimation(Number(event.target.value));
    });
    for (const name of Object.keys(rigDisplay)) {
        const button = element(`animation-${name}`);
        button.addEventListener('click', () => {
            rigDisplay[name] = !rigDisplay[name];
            button.setAttribute('aria-pressed', String(rigDisplay[name]));
            showAnimationFrame();
        });
    }
    const picker = element('workspace-picker');
    element('workspace-open').addEventListener('click', openWorkspacePicker);
    const settings = element('viewer-settings');
    for (const control of document.querySelectorAll('[data-studio]')) {
        const name = control.dataset.studio;
        const suffix = { lightDirection: '\u00b0', exposure: ' EV', environmentIntensity: '' }[name];
        control.addEventListener('input', () => {
            viewer[name] = control.valueAsNumber;
            control.previousElementSibling.textContent = control.value + suffix;
            viewer.dirty = true;
        });
    }
    const settingsButton = element('settings-button');
    element('objects-open').addEventListener('click', () => {
        settings.open = false;
        const focusTarget = element('objects-panel').hidden ? settingsButton : element('objects-close');
        focusTarget.focus();
    });
    element('objects-close').addEventListener('click', () => settingsButton.focus());
    element('form-guides').addEventListener('click', () => {
        viewer.showFormGuides = viewer.showFormGuides === false;
        viewer.dirty = true;
        element('form-guides').setAttribute('aria-pressed', String(viewer.showFormGuides));
    });
    for (const name of ['grid', 'turntable']) {
        element(name).addEventListener('click', () => {
            viewer[name] = viewer[name] === false;
            viewer.dirty = true;
            element(name).setAttribute('aria-pressed', String(viewer[name]));
        });
    }
    for (const button of document.querySelectorAll('[data-viewer-mode]')) {
        button.addEventListener('click', () => selectViewerMode(button.dataset.viewerMode));
    }
    shaderPicker.addEventListener('toggle', () => {
        if (shaderPicker.open) { refreshStyle(); }
    });
    shaderOptions.addEventListener('click', event => {
        const choice = event.target.closest('[data-pick]');
        if (!choice) { return; }
        selectRenderMode(choice.dataset.pick);
        shaderPicker.open = false;
        shaderPicker.querySelector('summary').focus();
    });
    const disclosures = document.querySelectorAll('.toolbar-disclosure');
    for (const button of document.querySelectorAll('[data-render-mode]')) {
        button.addEventListener('click', () => {
            selectRenderMode(button.dataset.renderMode);
            const debug = button.closest('details');
            if (debug === null) { return; }

            debug.open = false;
            debug.querySelector('summary').focus();
        });
    }
    document.addEventListener('click', event => {
        for (const disclosure of disclosures) {
            if (disclosure.contains(event.target) === false) { disclosure.open = false; }
        }
    });
    document.addEventListener('keydown', event => {
        if (workspaceMode === 'viewer' && event.key.toLowerCase() === 'p' && (event.ctrlKey || event.metaKey) && !event.altKey && !event.shiftKey) {
            event.preventDefault();
            openWorkspacePicker();
            return;
        }
        if (event.key === 'Escape' && picker.open === false) {
            for (const disclosure of disclosures) {
                if (disclosure.open === false) { continue; }

                disclosure.open = false;
                if (disclosure.contains(event.target)) { disclosure.querySelector('summary').focus(); }
            }
        }
    });
    element('viewport').addEventListener('viewer-error', event => {
        graphicsError = event.detail;
        element('notice').hidden = false;
        element('notice').textContent = graphicsError;
    });
    element('viewport').addEventListener('viewer-restored', () => {
        showAnimationFrame();
        graphicsError = null;
        element('notice').hidden = true;
    });
    document.addEventListener('visibilitychange', () => {
        viewer.lastTime = null;
        if (document.hidden === true) { saveWorkspaceView(); }
    });
    window.addEventListener('pagehide', () => {
        saveWorkspaceView();
        stopped = true;
        clearTimeout(timer);
        controller?.abort();
        events?.close();
        inspector.dispose();
        viewer.dispose();
    });
    window.addEventListener('pageshow', event => { if (event.persisted === true) { window.location.reload(); } });
    refresh();
}

function selectedRegion(ids) {
    const key = JSON.stringify([savedStateTag, ids]);
    if (regionCache?.key === key) return regionCache.region;
    const selected = new Set(ids);
    const min = [Infinity, Infinity, Infinity], max = [-Infinity, -Infinity, -Infinity];
    if (selected.size > 0) {
        for (const [id, point] of Object.entries(viewer.mesh?.vertices ?? {})) {
            if (!selected.has(viewer.vertexOwners.get(id))) continue;
            for (let axis = 0; axis < 3; axis++) {
                min[axis] = Math.min(min[axis], point[axis]);
                max[axis] = Math.max(max[axis], point[axis]);
            }
        }
    }
    const region = min.every(Number.isFinite) ? { min, max, space: 'model' } : null;
    regionCache = { key, region };
    return region;
}

function captureContext() {
    if (workspaceMode !== 'viewer' || workspaceTarget === null || savedStateTag === null) return null;
    const state = JSON.parse(viewerSnapshot());
    return {
        session: workspaceTarget,
        revision: savedStateTag,
        model_revision: modelRevision,
        mode: viewerMode,
        selected_objects: state.selectedObjects,
        hidden_objects: state.hiddenObjects,
        visible_objects: Object.keys(viewer.mesh?.objects ?? {}).filter(id => viewer.isObjectVisible(id)),
        region: selectedRegion(state.selectedObjects),
        camera: state.camera,
        state,
    };
}

function restoreCapture(capture) {
    const { context } = capture;
    if (context.session !== workspaceTarget) {
        const url = new URL(location.href);
        url.searchParams.set('workspace', context.session);
        url.searchParams.set('view_snapshot', capture.id);
        location.assign(url);
        return;
    }

    const state = capture.stale
        ? { ...context.state, hiddenObjects: [], selectedObjects: [], expandedCollections: [], clip: null }
        : context.state;
    applyViewerView(state);
}

initialize();
