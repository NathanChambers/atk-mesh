export class ProjectBrowser {
    constructor(openWorkspace, matchScore) {
        const element = id => document.getElementById(id);
        this.dialog = element('workspace-picker');
        this.search = element('workspace-search');
        this.results = element('workspace-results');
        this.empty = element('workspace-empty');
        this.folders = element('workspace-folders');
        this.folderSelect = element('workspace-folder-select');
        this.breadcrumbs = element('workspace-breadcrumbs');
        this.details = element('workspace-details');
        this.preview = element('workspace-detail-preview');
        this.detailName = element('workspace-detail-name');
        this.detailPath = element('workspace-detail-path');
        this.detailFolder = element('workspace-detail-folder');
        this.count = element('workspace-count');
        this.choose = element('workspace-choose');
        this.gridButton = element('workspace-grid');
        this.listButton = element('workspace-list');
        this.openWorkspace = openWorkspace;
        this.matchScore = matchScore;
        this.paths = [];
        this.matches = [];
        this.selection = -1;
        this.folder = '';
        this.grid = true;
        this.folderButtons = new Map();
        this.observer = typeof IntersectionObserver === 'function' ? new IntersectionObserver(entries => {
            for (const { target, isIntersecting } of entries) {
                if (isIntersecting === false) { continue; }
                target.src = target.getAttribute('data-source');
                this.observer.unobserve(target);
            }
        }, { root: this.results, rootMargin: '96px' }) : null;

        element('workspace-close').addEventListener('click', () => this.dialog.close());
        this.preview.addEventListener('error', () => this.preview.removeAttribute('src'));
        this.dialog.addEventListener('click', event => { if (event.target === this.dialog) { this.dialog.close(); } });
        this.dialog.addEventListener('close', () => { if (this.dialog.open === false) { this.observer?.disconnect(); } });
        this.search.addEventListener('input', () => this.render());
        this.search.addEventListener('keydown', event => this.navigate(event));
        this.folderSelect.addEventListener('change', () => this.selectFolder(this.folderSelect.value));
        this.detailFolder.addEventListener('click', () => {
            const path = this.matches[this.selection];
            if (path) { this.selectFolder(parentFolder(path)); }
        });
        this.gridButton.addEventListener('click', () => this.setGrid(true));
        this.listButton.addEventListener('click', () => this.setGrid(false));
        this.choose.addEventListener('click', () => this.openSelected());
        this.updateFolders();
    }

    setWorkspaces(paths) {
        if (paths.length === this.paths.length && paths.every((path, index) => path === this.paths[index])) { return; }

        this.paths = paths;
        this.updateFolders();
        if (this.dialog.open === true) { this.render(this.matches[this.selection]); }
    }

    open(current) {
        if (this.dialog.open === true) {
            this.search.focus();
            return;
        }

        this.search.value = '';
        this.preview.removeAttribute('src');
        this.dialog.showModal();
        this.render(current);
    }

    updateFolders() {
        const paths = new Set(['']);
        for (const workspace of this.paths) {
            for (let folder = parentFolder(workspace); folder; folder = parentFolder(folder)) {
                paths.add(folder);
            }
        }
        if (paths.has(this.folder) === false) { this.folder = ''; }

        const ordered = [...paths].sort(compareFolders);
        const options = [];
        this.folderButtons.clear();
        for (const path of ordered) {
            const depth = path ? path.split('/').length - 1 : 0;
            const label = path ? workspaceName(path) : 'All workspaces';
            const button = document.createElement('button');
            button.type = 'button';
            button.textContent = label;
            button.title = path || label;
            button.setAttribute('style', `--folder-indent: ${Math.min(depth, 5) * 11}px`);
            button.setAttribute('data-folder', path);
            button.addEventListener('click', () => this.selectFolder(path));
            this.folderButtons.set(path, button);
            const option = document.createElement('option');
            option.textContent = '　'.repeat(depth) + label;
            option.value = path;
            options.push(option);
        }
        this.folders.replaceChildren(...this.folderButtons.values());
        this.folderSelect.replaceChildren(...options);
        this.markFolder();
    }

    markFolder() {
        this.folderSelect.value = this.folder;
        for (const [path, button] of this.folderButtons) {
            button.setAttribute('aria-pressed', String(path === this.folder));
        }
        const names = this.folder ? this.folder.split('/') : [];
        const crumbs = ['All workspaces', ...names].map((name, index) => {
            const current = index === names.length;
            const crumb = document.createElement(current ? 'span' : 'button');
            crumb.textContent = name;
            if (current) {
                crumb.setAttribute('aria-current', 'location');
            } else {
                crumb.type = 'button';
                crumb.addEventListener('click', () => this.selectFolder(names.slice(0, index).join('/')));
            }
            return crumb;
        });
        this.breadcrumbs.replaceChildren(...crumbs);
    }

    selectFolder(path) {
        this.folder = path;
        this.markFolder();
        this.render();
    }

    setGrid(grid) {
        this.grid = grid;
        this.gridButton.setAttribute('aria-pressed', String(grid));
        this.listButton.setAttribute('aria-pressed', String(!grid));
        this.render(this.matches[this.selection]);
    }

    render(preferred) {
        const terms = this.search.value.trim().toLowerCase().split(/\s+/).filter(Boolean);
        this.matches = this.paths
            .filter(path => !this.folder || path === this.folder || path.startsWith(this.folder + '/'))
            .map(path => ({ path, score: this.matchScore(path, terms) }))
            .filter(match => Number.isFinite(match.score))
            .sort((left, right) => left.score - right.score)
            .map(match => match.path);
        this.results.setAttribute('data-layout', this.grid ? 'grid' : 'list');
        this.observer?.disconnect();
        const options = this.matches.map((path, index) => this.buildOption(path, index));
        this.results.replaceChildren(...options);
        this.results.scrollTop = 0;
        const count = options.length;
        this.count.textContent = count === 1 ? '1 workspace' : `${count} workspaces`;
        this.empty.hidden = count !== 0;
        this.empty.textContent = this.paths.length ? 'No matching workspaces.' : 'No saved workspaces in this project.';
        this.highlight(Math.max(0, this.matches.indexOf(preferred)));
    }

    buildOption(path, index) {
        const option = document.createElement('div');
        option.id = `workspace-option-${index}`;
        option.setAttribute('role', 'option');
        option.setAttribute('data-workspace', path);
        option.setAttribute('aria-selected', 'false');
        const name = document.createElement('strong');
        name.textContent = workspaceName(path);
        const location = document.createElement('span');
        location.textContent = path;
        location.title = path;
        const copy = document.createElement('div');
        copy.className = 'browser-card-copy';
        copy.replaceChildren(name, location);
        if (this.grid === true) {
            const tile = document.createElement('div');
            tile.className = 'browser-card-preview';
            const image = document.createElement('img');
            image.alt = '';
            image.width = 224;
            image.height = 160;
            const url = thumbnailUrl(path);
            if (this.observer) {
                image.setAttribute('data-source', url);
                this.observer.observe(image);
            } else {
                image.loading = 'lazy';
                image.src = url;
            }
            image.addEventListener('error', () => image.removeAttribute('src'));
            tile.replaceChildren(image);
            option.replaceChildren(tile, copy);
        } else {
            option.replaceChildren(copy);
        }
        option.addEventListener('click', () => this.highlight(index, false));
        option.addEventListener('dblclick', () => this.openSelected());
        return option;
    }

    highlight(index, scroll = true) {
        this.results.children[this.selection]?.setAttribute('aria-selected', 'false');
        const path = this.matches[index];
        this.selection = path ? index : -1;
        this.details.hidden = !path;
        this.choose.disabled = !path;
        this.search.removeAttribute('aria-activedescendant');
        if (!path) { return; }

        const option = this.results.children[index];
        option.setAttribute('aria-selected', 'true');
        this.search.setAttribute('aria-activedescendant', option.id);
        if (scroll) { option.scrollIntoView({ block: 'nearest' }); }
        this.detailName.textContent = workspaceName(path);
        this.detailPath.textContent = path;
        const folder = parentFolder(path);
        this.detailFolder.hidden = !folder || folder === this.folder;
        const url = thumbnailUrl(path);
        if (this.preview.getAttribute('src') !== url) {
            this.preview.setAttribute('src', url);
        }
    }

    navigate(event) {
        if (event.isComposing === true || this.selection === -1) { return; }
        if (event.key === 'Enter') {
            event.preventDefault();
            this.openSelected();
        } else if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
            event.preventDefault();
            const step = event.key === 'ArrowDown' ? 1 : -1;
            const count = this.matches.length;
            this.highlight((this.selection + step + count) % count);
        }
    }

    openSelected() {
        const path = this.matches[this.selection];
        if (path) { this.openWorkspace(path); }
    }
}

function parentFolder(path) {
    const separator = path.lastIndexOf('/');
    return separator === -1 ? '' : path.slice(0, separator);
}

function workspaceName(path) {
    return path === '.' ? 'Project root' : path.slice(path.lastIndexOf('/') + 1);
}

function compareFolders(first, second) {
    const left = first ? first.split('/') : [];
    const right = second ? second.split('/') : [];
    for (let index = 0; index < Math.min(left.length, right.length); index += 1) {
        const order = left[index].localeCompare(right[index]);
        if (order !== 0) { return order; }
    }
    return left.length - right.length;
}

function thumbnailUrl(path) {
    return '/workspace-thumbnail?' + new URLSearchParams({ workspace: path });
}
