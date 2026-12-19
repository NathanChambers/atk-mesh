# atk-mesh

Build, edit, and inspect 3D meshes with an AI agent. Review saved models in a local browser viewer.

### Textured workspaces

Keep `project.json` and its sibling `textures/` folder together when moving or backing up a workspace. Opening an older workspace in the editor moves embedded pixels into lossless PNGs. The editor shares identical images across channels and snapshots. It retains older images for recorded states. Treat these files as immutable and use `texture_import` to replace a texture. A missing or modified image prevents the affected project from opening.

Use the `save` command for a portable JSON artifact with embedded images. The viewer and command responses continue to supply complete texture data.

**Status:** Experimental and under active development. The command API and workspace format may change.

## Find modeling techniques

Run `atk-mesh-cli discover "layered fabric and compressed padding"` without an editor, or use `atk mesh discover "layered fabric and compressed padding"` in a project. The viewer offers the same search under Objects → Modeling techniques. In a session send `{"command":"help","intent":"layered fabric and compressed padding"}`. Use `*` to browse.

For regional guidance, send `{"command":"help","intent":"integrate a raised panel","object":1,"faces":[12,13]}` to an editor. Replace the IDs with current ones. Alternatively use `vertices` (includes incident faces) or `"region":"selection"`. The response summarizes the sampled faces, components and bounds. Perimeter edges include cuts through a larger surface. Open edges have only one face in the entire mesh. Separate sampled pieces can connect outside the region.

Read `result.suggestion` before shortening CLI replies. Offline builds summarize one optional cue, and live sessions suppress repeats. Cues describe commands seen during this run and do not establish geometry defects. Set `suggestions: false` on a request to skip it.

## What you can do

- [Block out shapes with Form Guides](docs/workflow.md#blockout-with-form-guides) to establish silhouettes, cross-sections, and proportions before building geometry.
- Model with geometry edits, solid booleans, connected rim bevels, and creased subdivision.
- Inspect topology, measure geometry, review rendered captures, and preview materials and animation.
- Import FBX or GLB, unwrap and pack UVs, and export OBJ, FBX, GLB, or mesh-only STL.

See [parameterised construction recipes](docs/mesh-recipes.md) to regenerate panel and grip variants.

## Build a fresh mesh offline

Run `atk-mesh-cli --new-workspace .mesh/workspaces/one --file recipes/model.json --output assets/speaker.glb` from a project directory. The input is an ordered JSON array of native document commands. The CLI starts from an empty document and exports a GLB with its editable project.json workspace. Both destinations must be new. The GLB can also live inside the new workspace.

No editor, port or background process is needed. Invalid commands and failed exports stop before writing either output. A later filesystem failure can leave partial files. Use a fresh destination after inspecting any such failure. Use a live editor for existing workspaces, session resources, recordings and jobs.

## Install

Install a stable Rust toolchain. From the atk-mesh source checkout, run:

```sh
cargo install --path . --locked
```

Cargo installs `atk-mesh-cli` for your agent and `atk-mesh` for the browser viewer. Both go in Cargo's bin directory, usually `~/.cargo/bin`.

## Use with an agent

Add the [`atk-mesh` skill](.agents/skills/atk-mesh/SKILL.md) using your agent's skill installation instructions. Open the agent in your project directory and give it a task.

Search offline with `atk-mesh-cli discover "your task"`. Use the returned `read.topic` in `atk-mesh-cli discover --topic TOPIC`. If a page has a numeric `next_offset`, append that number after the topic to continue.

> Create a simple low-poly crate in a fresh workspace, capture a preview, and export it as GLB.

## Open the viewer

Run `atk-mesh` from your project directory and open the printed URL. The project browser shows thumbnails of saved meshes in their existing project folders. Search by name or path, switch to the compact list, or use the arrow keys and Enter to open a workspace. Use the folder button or Ctrl+P to reopen the browser. The read-only viewer follows saved updates and lets you orbit the model, switch render modes, or preview an animation.

To open the viewer from another device on a trusted local network, run `atk-mesh --lan --port 7878` and use `http://<host-LAN-IP>:7878` with the host computer's IPv4 address. By default, the viewer listens only on localhost.

## Learn more

- [Command reference](docs/command-reference.md) for modeling, import, export, and debug recordings.
- [Modeling workflow](docs/workflow.md) for inspection, review, and exports.
- [Image-based reconstruction](docs/reconstruction.md) for reference guides and depth or full-volume reconstruction.
- [Material handoff](docs/material-handoff.md) for GLB, face colour bakes and an industrial paint recipe.
- [Project integration](docs/project-integration.md) for workspace layout and editor setup.
- [Mesh MCP](docs/project-integration.md#connect-an-mcp-client) for direct command calls, managed editor sessions and inline previews.

## Related tools

- [atk-audio](https://github.com/NathanChambers/atk-audio)
- [atk-ui](https://github.com/NathanChambers/atk-ui)

## License

[MIT](LICENSE)

## Viewer snapshots

Open **Snapshots** to save the current view. Leave the name blank for a short default. Use **Copy reference** to paste an exact snapshot ID into an agent request, **Restore** to return to a saved view, or **Delete** to remove the snapshot.

Mesh captures include the active workspace, camera, display mode, object selection and visibility, and the selected animation position when available. Use Ctrl or Command while clicking object names to select several objects.

The CLI and MCP expose `list_viewer_sessions`, `viewer_context`, `list_viewer_snapshots`, and `viewer_snapshot`. Pass the copied ID as `id` to `viewer_snapshot`. Snapshots live in a separate viewer metadata directory and preserve the authored model. A snapshot reports whether its model revision has changed.
Mesh also supports these read-only requests offline with `atk-mesh-cli --project ROOT`. Existing running-viewer queries can use `--port PORT`.


## Anatomy editing

Keep a welded control cage as the editable object. Register a PNG with
`resource_add` and `kind:"reference"`, using `view` for the saved
orthographic camera, crop, and optional `reference_opacity`. Adjust these saved
settings with `reference_view`.
The image is independent of the cage and is used for visual comparison.

Select or save a loop with the existing selection or region commands. Run
`shape_region` with explicit `vertices` or the active selection. A zero radius
affects just those vertices. A positive radius spreads the edit along connected
edges in workspace units. Use `pinned` for landmarks and explicit
`mirror_pairs:[[source,opposite],...]` to reflect deltas across X. Supply one
operation per call.

```json
{"command":"shape_region","object":1,"vertices":[12,13],"delta":[0.015,0,0],"radius":0.045,"pinned":[22],"mirror_pairs":[[12,31],[13,32]]}
{"command":"shape_region","object":1,"vertices":[12,13],"radial_scale":1.08,"center":[0.2,1.3,0],"axis":[1,0,0]}
{"command":"shape_region","object":1,"vertices":[12,13],"relax":0.3,"pinned":[22]}
{"command":"shape_region","object":1,"vertices":[12,13],"slide":0.25,"rails":[[12,32],[13,33]]}
```

Preview each edit without creating geometry in the saved workspace. Use
`layout:"overlay"` for a silhouette comparison, or `side_by_side` with
`show_cage:true` for a shaded PNG with through-surface cage lines. A posed
preview reuses the cage's interpolated skin weights and the existing clip.
Replace the IDs, reference and clip name with those in your workspace.

```json
{"command":"compare_reference","reference":"front-reference","layout":"overlay","reference_opacity":0.6,"subdivision":{"source":1,"levels":2}}
{"command":"compare_reference","reference":"front-reference","layout":"side_by_side","subdivision":{"source":1,"levels":2,"show_cage":true}}
{"command":"capture","clip":"Bend test","time":0.6,"subdivision":{"source":1,"levels":2,"show_cage":true}}
```

Save previews with the usual CLI `--output preview.png`. Generate previews
on demand after edits. Preview vertex IDs are temporary and preview captures
do not create a selection view. Use the regular subdivision command when a
permanent derived mesh is needed.
