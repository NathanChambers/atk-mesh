import { measureMesh } from './geometry.js';

export function selectionMetrics(viewer, selected) {
    let triangles = 0;
    let total = 0;
    for (const group of viewer.groups) {
        total += group.count / 3;
        if (selected.has(group.object)) triangles += group.count / 3;
    }
    const points = viewer.posedVertices ?? viewer.mesh.vertices;
    const vertices = {};
    for (const id of selected) {
        for (const key of viewer.mesh.objects[id].vertices) vertices[key] = points[key];
    }
    const bounds = measureMesh({ vertices });
    const size = bounds.maximum.map((value, axis) => (value - bounds.minimum[axis]) * 1000);
    return { triangles, percent: total ? triangles * 100 / total : 0, size };
}

export function inspection(viewer, inspector, review) {
    const get = id => document.getElementById(id);
    const root = get('viewer');
    const canvas = viewer.canvas;
    const options = { signal: viewer.events.signal };
    const actions = get('selection-actions');
    const hint = get('hover-name');
    let press = null;
    let hoverTimer = null;
    let point = null;

    function update() {
        const ids = inspector.selectedObjects;
        const hidden = viewer.hiddenObjects.size;
        actions.hidden = !ids.size && !hidden;
        for (const button of actions.querySelectorAll('[data-needs-selection]')) button.hidden = !ids.size;
        get('selection-comment').hidden = !ids.size || !review;
        if (!ids.size) {
            get('selection-label').textContent = hidden ? hidden + ' hidden' : '';
            get('selection-metrics').textContent = '';
            return;
        }
        const first = viewer.mesh.objects[ids.values().next().value];
        get('selection-label').textContent = ids.size === 1 ? first.name : ids.size + ' selected';
        const { size, triangles, percent } = selectionMetrics(viewer, ids);
        const dimensions = size.map(n => Number(n.toFixed(2))).join(' × ');
        get('selection-metrics').textContent = dimensions + ' mm · ' + triangles.toLocaleString() + ' tris · ' + percent.toFixed(1) + '%';
    }

    function hover(id) {
        hint.hidden = !id;
        if (id) {
            hint.textContent = viewer.mesh.objects[id].name;
            hint.style.left = Math.max(4, Math.min(root.clientWidth - hint.offsetWidth - 6, point.x + 14)) + 'px';
            hint.style.top = Math.max(4, point.y - 34) + 'px';
        }
        if (viewer.hovered === id) return;
        viewer.hovered = id;
        viewer.dirty = true;
    }

    function cancelHover() {
        clearTimeout(hoverTimer);
        hoverTimer = null;
        hover(null);
    }

    function execute(action) {
        const ids = [...inspector.selectedObjects];
        cancelHover();
        if (action === 'present') {
            const active = root.classList.toggle('presenting');
            get('leave-presentation').hidden = !active;
            viewer.cleanView = active;
            viewer.dirty = true;
            return;
        }
        if (!viewer.mesh) return;
        if (action === 'home') {
            viewer.showAllObjects();
            viewer.frame();
            inspector.selectObjects([]);
        }
        if (action === 'clear') inspector.selectObjects([]);
        if (action === 'comment') review?.compose();
        if (!ids.length) return;
        if (action === 'frame') {
            for (const id of ids) viewer.setObjectVisible(id, true);
            viewer.frame(inspector.selectedObjects);
            inspector.updateVisibility();
        }
        if (action === 'solo') {
            viewer.isolateObjects(ids);
            viewer.frame();
            inspector.updateVisibility();
        }
        if (action === 'hide') {
            for (const id of ids) viewer.setObjectVisible(id, false);
            inspector.selectObjects([]);
        }
    }

    inspector.onSelection = update;
    canvas.addEventListener('pointerdown', event => {
        cancelHover();
        press = event.button === 0 && event.isPrimary ? { x: event.clientX, y: event.clientY } : null;
    }, options);
    canvas.addEventListener('pointermove', event => {
        if (press && Math.hypot(event.clientX - press.x, event.clientY - press.y) > 4) press = null;
        if (event.buttons || viewer.cleanView || event.pointerType === 'touch') return;
        point = { x: event.offsetX, y: event.offsetY, clientX: event.clientX, clientY: event.clientY };
        if (hoverTimer !== null) return;
        hoverTimer = setTimeout(() => {
            hoverTimer = null;
            hover(viewer.pickObject(point.clientX, point.clientY));
        }, 55);
    }, options);
    canvas.addEventListener('pointerup', event => {
        const click = press;
        press = null;
        if (!click || viewer.cleanView || event.button !== 0) return;
        if (Math.hypot(event.clientX - click.x, event.clientY - click.y) > 4) return;
        const id = viewer.pickObject(event.clientX, event.clientY);
        const ids = event.shiftKey ? new Set(inspector.selectedObjects) : new Set();
        if (id && ids.has(id)) ids.delete(id);
        else if (id) ids.add(id);
        inspector.selectObjects([...ids]);
    }, options);
    canvas.addEventListener('dblclick', () => {
        if (!viewer.cleanView) execute('frame');
    }, options);
    canvas.addEventListener('pointercancel', () => { press = null; }, options);
    canvas.addEventListener('pointerleave', cancelHover, options);
    canvas.addEventListener('wheel', cancelHover, options);
    viewer.events.signal.addEventListener('abort', cancelHover, { once: true });
    for (const button of root.querySelectorAll('[data-inspect]')) {
        button.addEventListener('click', () => execute(button.dataset.inspect), options);
    }
    document.addEventListener('keydown', event => {
        if (event.ctrlKey || event.metaKey || event.altKey || event.repeat || event.defaultPrevented) return;
        if (event.target.closest('input,textarea,select,[contenteditable=true]') || document.querySelector('dialog[open]')) return;
        if (event.key === 'Escape' && review?.cancelMark()) return;
        const key = event.key.toLowerCase();
        const shortcuts = { f: 'frame', home: 'home', h: event.shiftKey ? 'solo' : 'hide', c: 'comment', escape: 'clear', p: 'present' };
        const action = viewer.cleanView && key === 'escape' ? 'present' : shortcuts[key];
        if (!action || (viewer.cleanView && action !== 'present')) return;
        event.preventDefault();
        execute(action);
    }, options);
}
