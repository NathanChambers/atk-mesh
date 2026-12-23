const clock = ms => {
    const seconds = Math.floor(ms / 1000);
    return Math.floor(seconds / 60) + ':' + String(seconds % 60).padStart(2, '0');
};

async function request(action, fields = {}) {
    const response = await fetch('/api/review-feedback', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ action, ...fields })
    });
    const reply = await response.json();
    if (!reply.ok) throw new Error(reply.error ?? 'Review request failed');
    return reply.result;
}

export function still(viewer, rect, limit = 4096) {
    const source = viewer.canvas;
    const image = document.createElement('canvas');
    const ratio = Math.min(1, limit / Math.max(source.width, source.height));
    image.width = Math.round(source.width * ratio);
    image.height = Math.round(source.height * ratio);
    const ctx = image.getContext('2d');
    const previous = viewer.cleanView;
    try {
        viewer.cleanView = true;
        viewer.render();
        ctx.drawImage(source, 0, 0, image.width, image.height);
    } finally {
        viewer.cleanView = previous;
        viewer.dirty = true;
    }
    if (rect) {
        const [x, y, right, bottom] = rect;
        ctx.strokeStyle = '#ffbe54';
        ctx.lineWidth = 3;
        ctx.strokeRect(x * image.width, y * image.height, (right - x) * image.width, (bottom - y) * image.height);
    }
    const jpeg = image.toDataURL('image/jpeg', 0.86);
    return jpeg.length > 1200000 && limit > 960 ? still(viewer, rect, limit / 2) : jpeg;
}

export function reviewFeedback(viewer, inspector, capture, restore) {
    const open = document.getElementById('review-open');
    if (!open || !document.body) return;
    if (!['localhost', '127.0.0.1'].includes(window.location.hostname)) return;
    open.hidden = false;
    const panel = document.createElement('aside');
    panel.id = 'review-panel';
    panel.hidden = true;
    panel.setAttribute('aria-label', 'Review feedback');
    panel.innerHTML = `
        <div class="row"><strong>Review</strong><button data-close aria-label="Close review">Close</button></div>
        <form>
            <div class="row"><button type="button" data-record>Start recording</button><output>0:00</output></div>
            <div class="row"><button type="button" data-select>Select objects</button><button type="button" data-mark aria-pressed="false">Mark region</button></div>
            <div class="row"><div data-target></div><button type="button" data-clear hidden>Clear selection</button></div>
            <textarea aria-label="Review comment" placeholder="What should change here?" maxlength="2000" rows="3" required></textarea>
            <button class="primary" type="submit">Queue comment</button>
        </form>
        <div role="status"></div>
        <div class="row"><strong>Timeline</strong><button data-refresh>Refresh</button></div>
        <div class="row"><button data-prev>Previous</button><button data-next>Next</button><small data-counts></small></div>
        <div data-list></div>
        <section hidden>
            <div class="row"><strong data-state></strong><button data-back>Back to recording</button></div>
            <p data-body></p><p data-selection></p><img alt="Original review frame">
            <button data-compare>Compare with current model</button>
            <div data-playback><div class="row"><button data-play>Replay</button><span data-time></span></div>
            <input type="range" aria-label="Review timeline" min="0" value="0"></div>
            <p data-history></p>
            <textarea data-response aria-label="Reply" maxlength="2000" placeholder="Add a reply"></textarea>
            <button data-reply>Reply</button>
            <div class="row"><button data-accept>Accept</button><button data-reopen>Reopen</button></div>
        </section>`;
    const layer = document.createElement('div');
    layer.id = 'review-region';
    const box = document.createElement('div');
    layer.append(box);
    viewer.canvas.parentElement.append(layer, panel);
    const find = selector => panel.querySelector(selector);
    const form = find('form');
    const text = find('textarea');
    const detail = find('section');
    const record = find('[data-record]');
    const mark = find('[data-mark]');
    const clear = find('[data-clear]');
    const slider = find('input');
    const status = message => { find('[role=status]').textContent = message; };
    let recording = null;
    let frozen = null;
    let active = null;
    let timer = null;
    let play = null;
    let start = null;
    let pending = false;
    let generation = 0;

    function resetMark() {
        frozen = null;
        start = null;
        box.hidden = true;
        layer.classList.remove('drawing');
        mark.textContent = 'Mark region';
        mark.setAttribute('aria-pressed', 'false');
    }

    function stopPlayback() {
        clearTimeout(play);
        play = null;
        find('[data-play]').textContent = 'Replay';
    }

    function stopRecording() {
        if (recording && !recording.stopped) {
            recording.stopped = true;
            recording.end = Math.round(performance.now() - recording.start);
        }
        record.textContent = 'Start recording';
        record.setAttribute('aria-pressed', 'false');
    }

    function sample() {
        if (panel.hidden || pending) return;
        if (active) {
            if (!find('[data-playback]').hidden && active.context.revision !== capture()?.revision) {
                stopPlayback();
                find('[data-playback]').hidden = true;
                find('[data-compare]').hidden = false;
                status('Model changed. Showing the original frame only.');
            }
            return;
        }
        const context = capture();
        if (!context) return;
        const names = context.selected_objects.map(id => viewer.mesh.objects[id]?.name ?? id);
        const label = frozen ? 'Marked frame · ' + frozen.label : names.join(', ') || 'Whole view';
        if (find('[data-target]').textContent !== label) find('[data-target]').textContent = label;
        clear.hidden = Boolean(frozen) || names.length === 0;
        if (!recording || recording.stopped || frozen) return;
        if (context.revision !== recording.revision) {
            stopRecording();
            recording = null;
            status('Model changed. Start a new recording.');
            return;
        }
        const ms = Math.round(performance.now() - recording.start);
        find('output').textContent = clock(ms);
        const key = JSON.stringify(context.state);
        if (key === recording.key) return;
        recording.key = key;
        recording.frames.push({ ms, state: context.state });
        if (recording.frames.length >= 599) {
            stopRecording();
            status('Segment full. Queue a comment to save it.');
        }
    }

    function begin() {
        const context = capture();
        if (!context) return status('Open a saved model first.');
        resetMark();
        recording = { id: crypto.randomUUID(), start: performance.now(), frames: [], revision: context.revision };
        record.textContent = 'Stop recording';
        record.setAttribute('aria-pressed', 'true');
        status('Orbit or select parts. Queue each comment to save its timeline.');
        sample();
    }

    function frame(rect) {
        const context = capture();
        if (!context || viewer.contextLost) throw new Error('Wait for the model to load.');
        const ms = recording ? recording.end ?? Math.round(performance.now() - recording.start) : 0;
        const names = context.selected_objects.map(id => viewer.mesh.objects[id]?.name ?? id);
        context.selected_names = names;
        context.viewport = [viewer.canvas.width, viewer.canvas.height];
        return { context, rect, image: still(viewer, rect), at_ms: ms, label: names.join(', ') || 'Whole view' };
    }

    const point = event => {
        const bounds = viewer.canvas.getBoundingClientRect();
        const clamp = value => Math.max(0, Math.min(1, value));
        return [clamp((event.clientX - bounds.left) / bounds.width), clamp((event.clientY - bounds.top) / bounds.height)];
    };
    function rectangle(event) {
        const [x, y] = point(event);
        return [Math.min(x, start[0]), Math.min(y, start[1]), Math.max(x, start[0]), Math.max(y, start[1])];
    }
    layer.onpointerdown = event => {
        if (start || event.button !== 0) return;
        start = point(event);
        layer.setPointerCapture(event.pointerId);
    };
    layer.onpointermove = event => {
        if (!start) return;
        const [x, y, right, bottom] = rectangle(event);
        box.hidden = false;
        Object.assign(box.style, { left: x * 100 + '%', top: y * 100 + '%', width: (right-x)*100 + '%', height: (bottom-y)*100 + '%' });
    };
    layer.onpointercancel = resetMark;
    layer.onpointerup = event => {
        if (!start) return;
        const rect = rectangle(event);
        start = null;
        if (rect[2]-rect[0] < .005 || rect[3]-rect[1] < .005) {
            box.hidden = true;
            return status('Drag a rectangle across the model.');
        }
        try {
            frozen = frame(rect);
            layer.classList.remove('drawing');
            mark.textContent = 'Clear region';
            status('Frame captured. The comment uses this view.');
            text.focus();
        } catch (error) {
            resetMark();
            status(error.message);
        }
    };
    mark.onclick = () => {
        if (frozen || layer.classList.contains('drawing')) {
            resetMark();
            status('');
            return;
        }
        layer.classList.add('drawing');
        mark.setAttribute('aria-pressed', 'true');
        mark.textContent = 'Cancel region';
        status('Drag a rectangle across the model.');
    };
    viewer.canvas.addEventListener('pointerdown', () => { box.hidden = true; });
    viewer.canvas.addEventListener('wheel', () => { box.hidden = true; });
    find('[data-select]').onclick = () => inspector.setOpen(true);
    clear.onclick = () => {
        inspector.selectObjects([]);
        sample();
    };
    record.onclick = () => {
        if (!recording || recording.stopped) return begin();
        stopRecording();
        status('Stopped. Queue a comment to save the last segment.');
    };

    let queue = [];
    let polling = false;
    async function refresh(background = false) {
        if (background && (pending || polling || document.hidden || play !== null)) return;
        const context = capture();
        if (!context) return;
        polling = true;
        const ticket = ++generation;
        try {
            const items = await request('list', { session: context.session });
            if (ticket !== generation) return;
            if (background && JSON.stringify(items) === JSON.stringify(queue)) return;
            queue = items;
            const count = state => items.filter(item => item.status === state).length;
            const outstanding = items.length - count('accepted');
            open.textContent = outstanding ? 'Review (' + outstanding + ')' : 'Review';
            open.title = find('[data-counts]').textContent = count('queued') + ' queued · ' + count('claimed') + ' claimed · ' + count('review') + ' ready';
            const list = find('[data-list]');
            list.replaceChildren();
            if (!items.length) list.textContent = 'No comments yet';
            let previous = null;
            for (const item of items) {
                if (item.recording !== previous) {
                    const heading = document.createElement('small');
                    heading.textContent = new Date(item.created * 1000).toLocaleString();
                    list.append(heading);
                    previous = item.recording;
                }
                const button = document.createElement('button');
                button.textContent = clock(item.at_ms) + ' · ' + item.status + (item.stale ? ' · earlier revision' : '') + ' — ' + item.comment.slice(0, 52);
                button.dataset.id = item.id;
                button.hidden = active?.id === item.id;
                button.onclick = () => load(item.id);
                list.append(button);
            }
            if (active && items.some(item => item.id === active.id && item.version !== active.version)) await load(active.id, true);
        } catch (error) { status(error.message); }
        finally { polling = false; }
    }

    form.onsubmit = async event => {
        event.preventDefault();
        if (pending || !text.value.trim()) return;
        if (layer.classList.contains('drawing')) return status('Draw or cancel the region first.');
        pending = true;
        const controls = [...form.elements];
        for (const control of controls) control.disabled = true;
        try {
            const source = frozen ?? frame(null);
            if (recording && source.context.revision !== recording.revision) throw new Error('Model changed. Start a new recording.');
            const frames = [...(recording?.frames ?? []), { ms: source.at_ms, state: source.context.state }];
            const item = { ...source, recording: recording?.id ?? crypto.randomUUID(), frames, id: crypto.randomUUID(), comment: text.value.trim() };
            await request('create', item);
            text.value = '';
            resetMark();
            if (recording?.stopped) recording = null;
            if (recording) {
                recording.frames = [];
                recording.key = null;
            }
            status('Queued for review');
            await refresh();
        } catch (error) { status(error.message); }
        finally {
            pending = false;
            for (const control of controls) control.disabled = false;
        }
    };

    function seek(index) {
        if (capture()?.revision !== active.context.revision) return stopPlayback();
        const frame = active.frames[index];
        slider.value = index;
        find('[data-time]').textContent = clock(frame.ms) + ' / ' + clock(active.at_ms);
        restore({ ...frame.state, objectsOpen: false, turntable: false });
    }
    slider.oninput = () => { stopPlayback(); seek(Number(slider.value)); };
    find('[data-play]').onclick = () => {
        if (play !== null) return stopPlayback();
        find('[data-play]').textContent = 'Pause';
        const step = index => {
            if (capture()?.revision !== active.context.revision) return stopPlayback();
            seek(index);
            const next = active.frames[index + 1];
            if (!next) return stopPlayback();
            play = setTimeout(() => step(index + 1), Math.min(1500, next.ms - active.frames[index].ms));
        };
        step(Number(slider.value) === active.frames.length - 1 ? 0 : Number(slider.value));
    };

    async function load(id, sync = false) {
        if (pending) return;
        if (recording && !recording.stopped) return status('Stop recording before replay.');
        if (frozen) return status('Queue or clear the marked region before replay.');
        const ticket = ++generation;
        try {
            const item = await request('get', { id, media: true });
            if (ticket !== generation) return;
            stopPlayback();
            resetMark();
            if (active?.id !== id) find('[data-response]').value = '';
            active = item;
            for (const button of panel.querySelectorAll('[data-list] button')) button.hidden = button.dataset.id === id;
            form.hidden = true;
            detail.hidden = false;
            find('[data-state]').textContent = item.status + ' · r' + item.context.model_revision;
            find('[data-body]').textContent = item.comment;
            const names = item.context.selected_names?.join(', ') || 'Whole view';
            find('[data-selection]').textContent = names + ' · ' + clock(item.at_ms);
            find('img').src = item.image;
            find('[data-history]').textContent = item.history.map(event => new Date(event.at * 1000).toLocaleString() + ' · ' + ({ claim: 'Claimed', submit: 'Ready for review', reply: 'Reply', release: 'Released', accept: 'Accepted', reopen: 'Reopened' }[event.action] ?? event.action) + ' ' + event.note).join('\n');
            find('[data-accept]').hidden = item.status !== 'review';
            find('[data-reopen]').hidden = !['review','accepted'].includes(item.status);
            const changed = item.stale || item.context.revision !== capture()?.revision;
            find('[data-playback]').hidden = changed;
            find('[data-compare]').hidden = !changed;
            status(changed ? 'Earlier revision. Showing the original frame only.' : '');
            slider.max = item.frames.length - 1;
            if (!changed && !sync) seek(item.frames.length - 1);
        } catch (error) { status(error.message); }
    }

    function back() {
        ++generation;
        stopPlayback();
        active = null;
        for (const button of panel.querySelectorAll('[data-list] button')) button.hidden = false;
        detail.hidden = true;
        form.hidden = false;
        status('');
    }
    for (const [selector, delta] of [['[data-prev]', -1], ['[data-next]', 1]]) {
        find(selector).onclick = () => {
            if (!queue.length) return;
            const index = queue.findIndex(item => item.id === active?.id);
            load(queue[((index < 0 && delta < 0 ? 0 : index) + delta + queue.length) % queue.length].id);
        };
    }
    find('[data-reply]').onclick = async () => {
        const input = find('[data-response]');
        const { id, version } = active;
        if (!input.value.trim()) return input.focus();
        try {
            await request('reply', { id, version, note: input.value.trim() });
            if (active?.id === id) input.value = '';
            await refresh();
        } catch (error) { status(error.message); }
    };
    find('[data-compare]').onclick = async () => {
        const item = active;
        const original = find('img');
        await original.decode();
        if (active !== item) return;
        restore({ ...item.context.state, camera: item.context.camera, turntable: false, objectsOpen: false });
        await new Promise(requestAnimationFrame);
        const canvas = viewer.canvas;
        const { width, height } = canvas;
        const dialog = document.createElement('dialog');
        dialog.id = 'review-comparison';
        dialog.innerHTML = '<div>Original / Current <button>Close</button></div><div class="pair"><img alt="Current"><img alt="Original"></div><input type="range" aria-label="Comparison split" value="50">';
        const [after, before] = dialog.querySelectorAll('img');
        before.src = item.image;
        try {
            canvas.width = original.naturalWidth;
            canvas.height = original.naturalHeight;
            after.src = still(viewer, item.rect);
        } finally {
            canvas.width = width;
            canvas.height = height;
            viewer.dirty = true;
        }
        const split = dialog.querySelector('input');
        split.oninput = () => before.style.clipPath = 'inset(0 ' + (100 - split.value) + '% 0 0)';
        split.oninput();
        dialog.querySelector('button').onclick = () => dialog.close();
        dialog.onclose = () => dialog.remove();
        document.body.append(dialog);
        dialog.showModal();
    };
    for (const action of ['accept','reopen']) {
        find('[data-' + action + ']').onclick = async () => {
            try {
                const { id, version } = active;
                await request(action, { id, version });
                back();
                await refresh();
            } catch (error) { status(error.message); }
        };
    }
    find('[data-refresh]').onclick = () => { back(); refresh(); };
    find('[data-back]').onclick = back;
    open.onclick = () => {
        panel.hidden = !panel.hidden;
        open.setAttribute('aria-expanded', String(!panel.hidden));
        if (panel.hidden) {
            clearInterval(timer);
            stopRecording();
            resetMark();
            back();
            return;
        }
        refresh();
        timer = setInterval(sample, 250);
    };
    find('[data-close]').onclick = open.onclick;
    resetMark();
    const poll = setInterval(() => refresh(true), 3500);
    viewer.events.signal.addEventListener('abort', () => { clearInterval(poll); clearInterval(timer); stopPlayback(); });
    return {
        compose() {
            if (panel.hidden) open.click();
            if (active) back();
            sample();
            text.focus();
        },
        cancelMark() {
            if (!frozen && !layer.classList.contains('drawing')) return false;
            resetMark();
            return true;
        }
    };
}
