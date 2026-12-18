# Using atk-mesh in a project

Install the tools using the [README](../README.md#install). Keep the tool source checkout separate from your consuming project. The consuming project needs the installed binaries and a model workspace directory.

## Project structure and responsibilities

| Component | Location | Responsibility |
| --- | --- | --- |
| Rust model library | [`src/lib.rs`](../src/lib.rs) and feature modules under `src/` | Owns mesh geometry, UVs, textures, rigs, clips, and model history. Validates edits and computes queries, sampled poses, captures, and exports. |
| Editor session | [`src/session.rs`](../src/session.rs) and [`src/workflow.rs`](../src/workflow.rs) | Runs commands against one model, stores resources and inspection presets, saves native projects, and records command replies, snapshots, and artifacts. |
| Server | [`src/server.rs`](../src/server.rs) and [`src/workspace_host.rs`](../src/workspace_host.rs) | Runs in editor mode for one locked workspace or in project viewer mode for a project root. Editor mode accepts JSON commands. Project viewer mode serves the web assets and saved model state. |
| CLI | [`src/cli.rs`](../src/cli.rs) | Reads JSON from arguments, files, or stdin, sends it to the selected server, and returns structured replies and exit status. Copies requested artifacts to local output paths. |
| Browser viewer | [`web/`](../web/) | Reads saved state. Owns the viewport camera, projection, display modes, visibility filters, and animation controls. Stores view preferences in the browser and renders the model with WebGL. |
| Tests | [`tests/`](../tests/) | Rust tests cover commands, persistence, captures, and exports. `viewer.mjs` covers browser rendering data and interaction. |

An agent sends a JSON command through `atk-mesh-cli` to an editor port. The editor validates the command, updates its model, and saves the resulting revision. The project viewer reads that saved revision on its own port. Use `atk-mesh-cli --debug` to record a session and `atk-mesh-cli --replay FILE` to inspect it.

### Where new features belong

- Implement anything that changes the saved model or affects exports and scripted results in the Rust model library. Expose it through the editor's JSON command API so agents and scripts can use the same operation.
- Keep CLI-specific work in the client. Flags, stdin, exit status, and local output paths belong here.
- Keep inspection and navigation in the viewer. The axis gizmo and projection toggle control the browser camera. CLI captures take explicit camera parameters, so the same request can be reproduced independently of the browser.
- Keep preview computation in the browser when it supports interactive playback or rendering. Rust and JavaScript each sample animation and render geometry for their respective outputs. When a behavior is shared, such as clip interpolation, UV orientation, or alpha cutout, define its semantics in the model or command contract and test both paths on representative inputs.
- If a future browser control edits a mesh, have it call the editor command API. The editor remains responsible for validation, undo, persistence, and recording.

## Connect an MCP client

For dynamic selection register `codex mcp add atk-mesh -- ABSOLUTE_ATK_PATH mcp mesh --cli ABSOLUTE_CLI_PATH`. Use `list_workspaces` with an absolute project root, then `select_workspace` with `project` and `session`. Set `create:true` only to create a fresh blank mesh. A failed switch clears the connection's target. Check `current_workspace` before resuming. The following fixed-target options remain available for dedicated clients.

Use the release `atk-mesh-cli` executable as a stdio server. Keep the matching `atk-mesh` editor beside it. For a client such as Codex, register the absolute executable path with one of these argument sets.

| Target | Server arguments |
| --- | --- |
| Existing named mesh | `--mcp --compact --project ROOT --session NAME` |
| Running mesh editor | `--mcp --compact --port PORT` |

The named mode checks `ROOT/.mesh/workspaces/NAME/project.json` and renews the matching editor lease on demand. A stopped editor starts headless. The editor owns saving, undo and idle expiry. For a fresh mesh, start a workspace as described below and use its editor port. The project viewer port only serves the browser and project context.

For Codex use `codex mcp add atk-mesh -- ABSOLUTE_CLI_PATH --mcp --compact --project ROOT --session NAME` with the intended project and workspace. This stores a persistent target. Confirm the target with `query_mesh` (kind `objects`) before editing.

In compact mode use `help` with an intent, then `mesh_schema` with the desired command name. Submit native commands under `mesh_edit.commands`. Optional `view` fields control the final capture. The editor runs the commands, an object query and a capture in a single ordered batch. Use `batch` to skip automatic feedback or `capture` to change the view independently. Omit `--compact` to expose the full tool catalog.

Successful steps persist on batch failure. Check `failed_command` (one-based) and `failed_stage`. When `edits_applied` is true, retry only the summary or capture. Use native transactions for changes that must succeed together.

MCP returns structured JSON and PNG image blocks. Each `image_content_index` points into the zero-based content array. Direct capture calls default to full image delivery. Explicit compact capture responses retain editor artifact paths. The regular CLI still supports `--output`.

## Start the project viewer and mesh editors

From your project root:

```powershell
atk-mesh --port 7878
```

The viewer uses its working directory as the project root. Pass `--project ROOT` to choose another root. Open http://127.0.0.1:7878 in your browser. Click the folder button or press Ctrl+P to search for a workspace. Use the arrow keys and Enter to select a result. Each tab shows the latest saved revision of its selected mesh.

List discovered meshes with `atk-mesh-cli --port 7878 --list-workspaces`. To edit a mesh, start a separate editor in another terminal. A new workspace starts empty with pending modeling requirements.

```powershell
atk-mesh --workspace .mesh/model --port 7879
```

Send commands to port 7879 for this mesh. Give each additional editor its own workspace and port so the processes can edit in parallel. Each editor locks its workspace for the duration of the process and exits after 30 idle minutes by default. Use `--idle-timeout SECONDS` to adjust the window or `--keep-open` to start pinned. The project viewer can still show the saved mesh after an editor exits.

Use `editor_lease` through the CLI or MCP to check the idle time remaining, renew it while working, or request `close_when_idle` when finished. A close request lets an active batch finish and save its receipts before releasing the workspace lock. On reopen, use the new editor port to fetch earlier job receipts. [Editor lifecycle commands](command-reference.md#editor-lifecycle)

For the design pattern and migration checks for other editor tools, see [Long-running editor sessions](long-running-editor-sessions.md).

The project viewer prints its browser URL. Each editor prints the address of its JSON API. The former `--headless` flag is accepted for compatibility.

The viewer binds to localhost by default. To share it on a trusted local network, add `--lan` to listen on all IPv4 interfaces. The startup output includes the localhost URL and a LAN URL hint with the selected port. From another device, replace `<host-LAN-IP>` with the host computer's LAN IPv4 address. The LAN viewer serves saved meshes and recordings without authentication.

Workspace editors bind to localhost and reject `--lan`. The CLI connects to localhost and copies artifacts using local file paths, so run it on the editor's machine. Use one command at a time when a sequence depends on returned IDs or revisions.

## Give Codex project instructions

Add this section to the consuming project's `AGENTS.md`, adjusting the directory and port for that project:

```markdown
## Mesh editing

- Use the installed `atk-mesh` and `atk-mesh-cli` tools for modeling.
- Use the read-only project viewer on port 7878. Discover meshes with `atk-mesh-cli --port 7878 --list-workspaces`.
- Reuse an editor for the intended mesh if one is running. Otherwise, start
  `atk-mesh --workspace PATH --port PORT` with a free port.
- Send commands to that editor via `atk-mesh-cli --port PORT`. Use `atk-mesh-cli --port PORT --batch --input FILE` for a prepared JSON array. The batch uses one CLI invocation and one HTTP request. Split the sequence where a later command needs a returned ID, revision, or review result.
- Discover the tool with `help`, then read `help` with `topic:"workflow"`.
  Read `topic:"command-api"` for commands; continue topic pages using `next_offset`.
- Read current object IDs with `query_mesh`. Use `query_resources` to find reference links and images and `query_reviews` for inspection setups.
- Register references and work-in-progress captures with `resource_add`. Use `reference_landmarks`, `fit_reference`, and `project_reference` to match a local reference image.
- Use `review_define` and `review_run` to repeat the same views, dimensions or clearance measurements before and after an edit.
- Check the CLI exit status and JSON `ok` value; inspect structured failure details.
```

See the [command reference](command-reference.md) for supported operations. Codex can inspect objects and their vertices:

```powershell
'{"command":"query_mesh","kind":"objects"}' | atk-mesh-cli --port 7879
'{"command":"query_mesh","kind":"vertices","object":1}' | atk-mesh-cli --port 7879
```

Object `1` is illustrative; use the actual returned ID. Add `revision` to editing requests when you need to reject edits against a changed document.

## Input, output and errors

`atk-mesh-cli` accepts a single JSON argument, piped stdin, or a command file:

```powershell
atk-mesh-cli --port 7879 --input commands/capture.json --output preview.png
'{"command":"save"}' | atk-mesh-cli --port 7879 --output geometry.json
'{"command":"export"}' | atk-mesh-cli --port 7879 --output model.fbx
```

The capture file contains one JSON object such as `{"command":"capture","yaw":35,"pitch":25}`. UTF-8 files with or without a BOM are supported. `--input -` or a positional `-` explicitly reads stdin. The legacy `atk-mesh-cli JSON OUTPUT` form remains supported. Relative command and output paths resolve from the client's working directory. Create destination directories before saving.

Use `atk-mesh-cli --port 7879 --batch --input commands/recipe.json` for a JSON array of 1–1024 commands. Piped stdin works with `--batch` too. The editor runs the array in order in one request and stops at the first failed command. Earlier edits remain applied. Read stdout as one JSON reply per attempted command, including a failed reply when present. Use the artifact paths in those replies for batch captures and saves. Use `--output` with a single command. Direct HTTP clients can post the same array to the editor's `/command` endpoint and read the ordered `replies` array. See the [command API](../README.md#command-api) for the HTTP response format.

The server uses `--port`, then `MESH_PORT`, then an available port assigned by the OS. A server port of `0` also requests an available port. Pass the printed port to `atk-mesh-cli --port PORT`. The CLI retains port 7878 as a fallback for fixed-port workflows. `atk-mesh --help` and `atk-mesh-cli --help` describe their options; `--version` reports the installed version.

Successful commands exit with status 0 and print a JSON response on stdout. Failed server commands exit with status 1 and still print their JSON response, including error and trace information, even when an output file was requested. Input, connection and local output failures exit with status 1 and write diagnostics to stderr; these failures may have no JSON response. A failed server command does not write the requested output file. An output copy failure can occur after the server has successfully executed and recorded a command, so inspect the result before retrying an edit.

Artifact extensions select the output: `.png` saves capture pixels; other capture paths save SVG; `.fbx` requests FBX export; `export` with `format:"obj"` saves OBJ. `save` writes the native mesh and appearance data. Other commands write result JSON. Existing output files are overwritten on success. Responses are compact by default; use paged `query_mesh` / `query_record` reads or `response:"full"` for exact detailed results.

For scripting, use stdin and check the exit code before consuming a successful result:

```python
import json
import subprocess

process = subprocess.run(
    ["atk-mesh-cli", "--port", "7879"],
    input=json.dumps({"command": "query_resources"}),
    text=True,
    capture_output=True,
)
if process.returncode:
    raise RuntimeError(process.stdout or process.stderr)
response = json.loads(process.stdout)
```

## Keep and back up your work

Copy the whole model workspace to preserve geometry, resources, inspection presets and session recordings across restarts. A standalone `save` output contains the native model and appearance data. Undo history lasts for the editing session.

Choose whether to version the workspace in your project or back it up separately. Recordings and captures can grow substantially; there is no automatic retention limit. Keep exported FBX/OBJ files in your normal asset pipeline. Import accepts static GLB and FBX geometry from files inside the workspace. FBX import converts units to meters. For supported features and limits, see the [command reference](command-reference.md).

## Current limits

If the shell runner cannot launch a new process but an existing editor and Node session remain available, send the same JSON to the editor's HTTP endpoint:

```javascript
const response = await fetch("http://127.0.0.1:7879/command", {
    method: "POST",
    headers: {"Content-Type": "application/json"},
    body: JSON.stringify({command: "query_resources"}),
});
const reply = await response.json();
if (!response.ok || reply.ok !== true) {
    throw new Error(JSON.stringify(reply));
}
console.log(reply);
```

This is an alternative transport to the same server; recordings and artifact paths still apply. Direct HTTP callers receive artifact paths and must copy files themselves when needed. A cold-start run on one Windows host observed new shell/child-process launches failing with Access denied / EPERM after server launch; that observation does not establish a atk-mesh defect or its cause. No fix or general diagnosis is claimed here.

Each editor handles requests sequentially for its own mesh. The project viewer reads saved revisions independently. See the README for topology, rendering, import and export limitations.

For tool development, run `cargo test --locked` and `npm test` in the tool checkout. The Rust CLI integration tests start an isolated server and temporary workspace. Legacy Python smoke scripts can replace the active model, so run them only against a disposable workspace on a separate port.

Start the editor with `--debug` to record all commands and replay snapshots as gzip JSON, regardless of build profile. Ordinary edits save to the project with no replay recording by default. Capture, comparison and review evidence still has trace records. The project and session index remain plain JSON. Existing gzip and plain JSON recordings are readable on the same replay routes. `--compress-recordings` is accepted as an alias for `--debug`.
