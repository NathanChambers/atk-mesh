---
name: atk-mesh
description: Create, edit, inspect, render, or export 3D meshes in atk-mesh. Use for modeling requests in a project, including turning existing artwork into a 3D asset, or when the user names atk-mesh.
---

# atk-mesh

Use `atk-mesh-cli --port EDITOR_PORT` when choosing or switching editors during a task. Use MCP tools already attached to the intended editor when available. Follow an explicit user preference for either transport. If atk-mesh cannot perform a required operation, explain the limitation and ask before switching to external authoring.

## Select the workspace

- When modeling from an existing design, look for editable source in the consuming project. For atk-vector, look under `.vector/sessions/` and pass the project and session to `atk-vector-cli`. Use `inspect` for part IDs, `bounds` for proportions, and `contours` for outlines. Map artboard points to the chosen model plane and scale before extrusion. Choose depth and bevel in atk-mesh. Open paths and holes need different treatment from solid outer polygons.

- Verify that `atk-mesh-cli` and `atk-mesh` are on PATH. If missing, use `cargo install --path . --locked` from the atk-mesh source checkout when installation is in scope.
- Use the workspace and editor port specified by the user or project. If a project viewer is running, list saved workspaces with `atk-mesh-cli --port VIEWER_PORT --list-workspaces`.
- Reuse a running editor for the intended workspace. Verify its workspace with `atk-mesh-cli --port EDITOR_PORT --list-workspaces` before editing if the port assignment is uncertain.
- When an editor is needed, run `atk-mesh --workspace PATH --port 0` from the consuming project and keep it available for the task. Read the assigned port from the startup output. Use a fresh workspace for a new model. If multiple existing workspaces fit the request, resolve the target before editing.
- When configuring a stdio MCP host, use `atk-mesh-cli --mcp --port EDITOR_PORT` as its launch command. For an HTTP MCP host, use `http://127.0.0.1:EDITOR_PORT/mcp`. Both target the running editor on that port.
- Pass the editor port explicitly for command requests. When the user wants a browser view, use the read-only project viewer started with `atk-mesh --project ROOT --port VIEWER_PORT` on a different port.
- Editors expire after 30 idle minutes by default. Use `editor_lease` with `action:"renew"` before extended work away from the editor. When done with an editor you launched for the task, request `action:"close_when_idle"` unless it needs to remain open. Active batch jobs finish before shutdown.

## Finish or revise a mesh

- Read `help` topic `silhouette-and-finish-pass` for image or description matching, blockout refinement, and silhouette revisions.
- Treat the current outline as editable unless the user explicitly approved it. List the recognizable shape and detail features, fix the largest visible mismatch first, and rerun the same view after editing. Do not call a blockout finished unless the user asked for a blockout.

## Use Form Guides

- Before filling a head with cross sections, build and review one eye opening, including the lid thickness and its connection into the brow and cheek. Use `quad_strip` with `sections` to carry shared edge IDs into each new strip. See `help` topic `build-and-revise-an-eyelid-strip` for the command sequence.

- Use `form_guide_set` when a world-space profile, cross-section or part boundary helps shape the asset. Choose the modeling sequence and level of finish from the brief and intended viewing distance.
- Use `capture` with `form_guides:true` to compare geometry against the guides from the views that define the shape. Guides stay fixed as you edit the mesh.
- For facial anatomy, establish front and profile silhouettes and fixed landmarks before detailing. Reuse the same `landmark_pairs` in both views of a saved review. Bind the mesh landmarks as the shape develops and check their width and depth before committing to dense features.
- Use `surface_add` when edge flow needs explicit control. Author each face and reuse existing vertex IDs at joins. Start with the lid, mouth, or other important feature paths when their connections determine the surrounding surface.

## Discover and use commands

- On a new asset, use visual_brief status and author a few requirements from the brief or reference: the part or join, visible target, basis, and a check that can reveal a mismatch. This is advisory, not a lock, approval or progress score. At visual review, record what the current capture shows with visual_brief review. Reshape the most important mismatch instead of treating a clean export as visual completion.

- For unfamiliar work, send `{"command":"help"}`, then read the relevant topics via `{"command":"help","topic":"workflow"}` or `{"command":"help","topic":"command-api"}`. Follow `next_offset` to read additional pages.
- Use `query_resources` and `query_reviews` to find saved references, work-in-progress images and inspection setups. Use `query_mesh` to find current object IDs and revision. Use the returned IDs and revision guards for edits that depend on the inspected state.
- Pass JSON via stdin or `--input FILE`. For example, PowerShell accepts `'{"command":"query_resources"}' | atk-mesh-cli --port 7879`.
- Batch commands with known inputs. Use MCP `batch` with a `commands` array or CLI `--batch --input FILE` with a prepared JSON array. Split batches where later commands depend on returned IDs, revisions, or review evidence. Earlier edits in a failed batch remain applied.
- For batches that may outlast a tool call, use `batch_submit` with a unique lowercase ID and poll `batch_status` with that ID. Reuse the same ID and identical commands if the submission reply is lost. Fetch individual replies with the one-based `reply` index.
- Standalone CLI and MCP `transaction` calls return job receipts immediately. Set a unique `job_id` before submitting, then poll `batch_status` and fetch `reply:1` for the transaction result. Use blocking mode only when the caller needs a synchronous reply.
- Check both the exit status and JSON reply. If a request times out, look up its `cli_request_id` in the workspace session recordings before retrying. If persistence fails, check `recording_error` and `persistence` to see whether the edit changed the model in memory and reached `project.json`.

## Review and deliver

- Use captures and measurements to verify the requested changes. Save a PNG with `atk-mesh-cli --port EDITOR_PORT --input CAPTURE_JSON --output PREVIEW.png` and open it when visual evidence matters.
- Use `review_define` and `review_run` when a part needs repeatable inspection. A preset with named cameras in `views` returns individual images and a labeled contact sheet. Keep useful captures and runs with `resource_add`.
- For close-up surfaces, pair a material overview with an isolated `reflection_stripes`, `shaded`, or `tessellation` view. Set `mode` and `visibility` on the named review view to repeat that check after an edit.
- Report the workspace and any requested artifact paths. Include a viewer link when a project viewer is running.

## Report CLI friction

- When a missing or broken command, documentation gap, or misleading workflow blocks progress, forces a meaningful workaround, or repeatedly misdirects the work, submit one report per distinct issue.
- Pipe a single `feedback_submit` request into `atk-mesh-cli`. Choose `missing_capability`, `command_issue`, `documentation`, or `workflow`. Provide `summary`, `goal`, and `observed`, including what you tried and any workaround. Add `suggestion` or `related` when useful. Omit credentials and sensitive project data.
- Check that the reply has `ok: true` and returns a report ID. The command works without an editor. If submission fails, mention it in your handoff and continue the task where possible.

```json
{"command":"feedback_submit","kind":"workflow","summary":"Document door swing reviews","goal":"Check clearance through the full swing","observed":"The guide covers the closed pose only","related":"help:workflow"}
```
- Add `--debug` to `atk-mesh-cli` when a command log is requested. Read the printed recording path with `--replay FILE` or use `--replay FILE --frame N` to inspect one snapshot.
