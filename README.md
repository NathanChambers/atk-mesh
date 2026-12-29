# atk-mesh

Build, edit, and inspect 3D meshes with an AI agent. Review saved models in a local browser viewer.

### Connecting from an agent

Use `list_workspaces` with the absolute project directory and pass the returned session ID unchanged to `select_workspace`. For example, `./sample` opens a standalone child folder, `.` opens the project directory itself and `sample` opens the managed session under `.mesh/workspaces`. Only managed sessions support creation. General `help` and `mesh_schema` work before selection. Select a workspace for geometry queries and edits.

### Native filesystem workspaces

New Mesh workspaces use schema 4. The viewer and editor read `mesh.toml` and its active `tree-<generation>/` directory. Keep these together with `textures/` when present. The first writable editor open of a JSON-only workspace creates a schema 4 tree in place. Read-only viewing leaves it unchanged. The original `project.json` stays at its pre-migration revision. All editor saves go to the tree. If both exist, the tree wins. A broken tree reports an error.

```powershell
$mesh = ".\target\release\atk-mesh-cli.exe"
& $mesh tree migrate .\legacy .\model
Get-Content .\model\mesh.toml
Get-Content .\model\tree-*\objects\index.tsv
& $mesh tree revise .\model .\selected select-box objects/1 top -2 0 -2 2 2 2
& $mesh tree revise .\selected .\edited move objects/1/selections/top 0 0.01 0
Get-Content .\edited\mesh.toml
```

Use fresh destination directories. Migration and revision preserve the current mesh and texture assets. Session recordings, workflow notes and unrelated files remain in the source. The viewer still serves JSON over HTTP for browser interoperability. It reconstructs the payload in memory.

The active generation owns the following data.

- `properties.toml` stores mesh properties. Each `objects/ID/object.toml` stores object properties.
- Owned `patches/NNNNNN/vertices.tsv`, `faces.tsv` and loose vertex pages store geometry. Each vertex has a single owner.
- `uvs.tsv`, `face_textures.tsv` and `vertex_colors.tsv`, when present, store ID-keyed attributes. Each second column contains one JSON value. Structured domains such as components, named selections, texture references and rig data have separate JSON files.
- The object index, patch bounds, shared rows, boundaries and selection previews are derived. Direct owner edits can leave these summaries stale until the next native save. Run `tree migrate` to rebuild them in a fresh directory. Use native commands for topology changes.

To edit files directly, close any writer first. Keep paths, IDs, counts and vertex ownership intact. The viewer watches the active generation. An editor that sees an external change rejects its save. A native save writes a complete new generation before replacing the manifest, then retires the preceding generation. Resolve the active directory from the manifest again after each save.

### Managed sparse saves (opt-in schema 5)

For repeated local edits, run `tree sparse SOURCE NEW` once, then use
`tree update NEW ...` or the editor. Schema 4 remains the default.
Use `tree migrate NEW EDITABLE` for a complete schema 4 copy, or
`tree sparse NEW COMPACT` to compact into another managed workspace.
Use fresh destinations. As with migration, keep the source for history.

**Use Mesh as the only writer.** The base files and derived previews under
`tree-<generation>/` describe the last full save. Mesh resolves current
positions and connectivity from the base and the published root in `mesh.toml` pointing into
`positions.log` and, when present, `positions.spare`. Keep these together with textures. Direct edits to managed files
are unsupported and changes outside the manifest can go undetected.
Use schema 4 when you need live TSV files or external edit detection.

An eligible local update reads the selection registry, object routes and
incident patches. It appends position pages (up to 256 vertex IDs per page)
and their index paths, then replaces the manifest. Unpublished tail data is
ignored. Local saves automatically recycle the two logs. Once the active
log reaches twice its size after setup or the last recycling pass (minimum
64 KiB), subsequent edits copy live pages into the other log. Each edit
budgets 32 KiB or twice its own writes, whichever is larger, plus space to
finish a page and its index path. After publishing the new root, Mesh can
empty the retired log. Both files take space during copying. This is a
growth threshold, not a disk quota. Idle workspaces do no cleanup.
`tree_files.maintenance_bytes` reports copying included in `bytes_written`.

Eligible meshes also get a connectivity index in the log at creation. It adds
storage and setup time. Compaction rebuilds that index and drops superseded
records. Full reads, exports and conversions still process the complete mesh.
Older schema 5 trees without this index use the full topology path until
a rebuild. Run `tree sparse OLD NEW` to opt into indexing immediately. Readers
that predate connectivity indexing cannot open the indexed manifest. Use
`tree migrate NEW EDITABLE` with the current CLI before sharing with them.

### Compact connectivity pages

New managed saves write binary connectivity pages and lookup records in
`positions.log`. Each connectivity page holds up to 32 IDs. Positions retain
their exact floating-point bits and face vertices retain their winding.
Lookup records keep the full SHA-256 digest. Each page can be read or
replaced independently.

This build reads earlier JSON pages and compact pages in the same workspace.
For immediate space savings run
`tree sparse SOURCE NEW` into a fresh directory. This rebuilds the index
without copying old log records. Keep the source for history and rollback.
Use the current build for compact workspaces. Before using an older reader,
export a schema 4 copy with `tree migrate SOURCE EDITABLE`.

### Incremental saves

Use `tree update` to edit a native workspace in place with the editor closed. For example, after creating the selection above, run `& $mesh tree update .\selected move objects/1/selections/top 0 0.01 0`. Use `tree revise` for an independent destination.

For indexed workspaces, `tree update` can run a batch of `move`, `resize`, `fold` and `tension` on existing selections within one object. Each object's derived `routes.tsv` maps vertex ID ranges to all incident patches. Only the selected patches and their shared vertices participate in geometry validation and serialization. Bounds and overlapping selection previews are refreshed. The receipt reports the number of distinct patches under `tree_files.patches_processed`, or `null` for a full save. The live editor can reuse this save path for individual `move_vertices` commands while retaining its normal document inspection and undo.

Older trees and external changes detected by the file metadata stamp trigger a full save that rebuilds the index. Other topology operations, new selections, loose vertices, cross-object operations and meshes with global dependencies such as instances or rigs use the full path. In schema 4 both paths scan file metadata, recreate directories and hard-link unchanged files from the previous generation within the same workspace. When linking is unavailable they write fresh copies. The command reports tree file counts under `tree_files`. The `written` count includes fallback copies (`copied`), `reused` counts hard links and `bytes_written` excludes the manifest and textures.

### Local topology changes

Use current IDs from Mesh queries or from a materialized schema 4 workspace. Managed base TSVs can be stale. These examples assume a quad with face ID 12 and vertices 1, 2, 3, 4 in order. Each example starts with the original quad.

```powershell
& $mesh tree update .\model split-edge objects/1 1 2 0.5
& $mesh tree update .\model split-face objects/1 12 1 3
& $mesh tree update .\model inset objects/1 12 0.02 -- extrude objects/1 12 0.05
```

On an eligible managed tree, these four operations load the target vertices
and their incident faces across patch boundaries. The same command handlers
validate the local mesh. New faces inherit their parent patch ID. The save
appends modified connectivity pages and replaces the manifest without
rewriting base TSVs. `tree_files.patches_processed` counts distinct source
patches in the loaded neighborhood. `patches_repartitioned` stays null.
A batch can combine these operations on one object using existing targets.
The editor also uses this save path for explicit single-object edge splits,
face splits, insets and single-face extrusions. Editor inspection and undo
still use the full document.

UV bindings, vertex colors, rigs, instances, named paths or edge sets,
unsupported global metadata, and ambiguous local validation can require
the full document. The same applies to mixed operations and new targets
created earlier in a batch. Full saves rebuild the index when eligible.

On an indexed schema 4 tree, these commands repartition the patches containing changed faces. Neighbours sharing a vertex retain their face assignments while their boundaries, bounds and ownership records refresh. Distant patch IDs remain stable. Read `tree_files.patches_repartitioned` for the number of input patches repartitioned and `patches_processed` for the wider set including neighbours and new patches. Reopen the active generation after editing because local patch IDs and face membership can change.

Schema 4 topology commands still load and validate the whole document and process global attributes and indexes. The editor uses local repartitioning for individual edge splits, face splits, vertex splits, insets and extrusions. Mixed command batches, unavailable undo history, stale indexes and edits that remove faces or move existing vertices use a full rebuild. Independent `tree revise` outputs can group faces differently while representing the same mesh.

### Recovery and compatibility

For the pre-migration revision, copy the original `project.json` and any referenced `textures/` into a fresh directory. Open that copy to recover. Keep the current tree intact. Older tools that read the original JSON directly will see stale data. For a current portable copy, use `tree legacy SOURCE NEW`. For checked snapshot exchange, see `atk-mesh-cli tree help compatibility`.

### Legacy snapshot commands

For new checked exchanges use `tree export` (schema 3). The schema 1 and 2 writers
`tree export-json` and `tree export-pages` are deprecated for new workflows.
Keep using the matching writer for consumers that require its layout. Before
switching a reader, test its paths, ownership and edits against a fresh schema 3
export. Roll back by exporting from the unchanged source with the old writer.
All three writers and readers remain available. No removal is scheduled.
Review usage after at least one release with this notice before considering
removal. Require verified caller migration and retained read support.

Use the checkout release CLI with a saved workspace directory. Choose fresh sibling paths for the tree and the edited workspace. Keep the source unchanged until you finish.

```powershell
$mesh = ".\target\release\atk-mesh-cli.exe"
& $mesh tree export .\model .\parts
Get-Content .\parts\objects\index.tsv
# Edit the files below, then apply the tree.
& $mesh tree apply .\model .\parts .\edited
```

Start with `objects/index.tsv` for object IDs, names and counts. Open a numeric directory such as `objects/1/`. Read `patches.tsv` there to find patches by XYZ bounds or follow the space-separated neighbor IDs. For example, neighbor 000001 means `patches/000001/` in this object. Bounds include shared vertices. Each patch grows across shared edges in breadth-first order, targeting 256 faces. Small fragments can merge along their strongest border up to 320 faces. Vertex motion preserves membership. Topology or ID changes can renumber patches.

| File | Contents | Editable |
|---|---|---|
| `object.toml` | Name, origin, counts and modeling properties | Only `name` |
| `patches/000000/faces.tsv` | Face ID and a space-separated list of ordered vertex IDs | No |
|  `patches/000000/vertices.tsv` | Owned vertex IDs and coordinates | XYZ positions only |
| `patches/000000/shared.tsv` | Optional snapshot of vertices owned elsewhere, with owner patch IDs | No |
| `patches/000000/boundary.tsv` | Optional crossing edges with local face, neighbor patch and adjacent face | No |
| `loose/000000.tsv` | Vertices without faces, paged separately when present | XYZ positions only |

To edit a shared vertex, follow its owner ID to that patch's `vertices.tsv`. Each vertex has one writable row. The lowest incident patch ID owns it. Neighbor links represent shared edges, so a vertex-only contact can refer to an owner outside the neighbor list.

Use UTF-8 and literal tabs between TSV fields. Keep the header. For example, to raise vertex 1 along Y, change the third field from 1 to 1.1.

```tsv
id	x	y	z
1	0	1.1	0
```

The index escapes backslashes, tabs and line breaks in names. Edit the original name in `object.toml`. Review history stays in the source. Leave the index, manifest, file set, row order and IDs intact. These files describe the exported snapshot and do not refresh while editing.

Apply checks the source fingerprint and reads the full tree. It routes changes through native rename and vertex movement with face validation, up to 16,384 changed vertices per object. A stale snapshot requires a fresh export. The output uses the source workspace format and includes its required textures. Session history, workflow notes and unrelated workspace files stay in the original. Export the edited workspace again for the next round. The tree alone is not a backup.

The default patch tree uses schema 3 with a read-only `manifest.toml`. Apply detects all three formats. `tree export-pages WORKSPACE TREE` produces schema 2 TSV pages and `tree export-json WORKSPACE TREE` produces schema 1 JSON. All three keep the existing saved project format.


### Named selections and tree commands

Use `tree revise SOURCE DESTINATION OP PATH ARGS` for an independent workspace. Separate operations with a standalone `--`. Resume from the input workspace to undo a batch. Use `tree update` for in-place edits with the editor closed.

For example, given object 1 with a straight through-wall along Z and a quad on that wall numbered 42, select both rims and resize them in a second workspace.

```powershell
& $mesh tree revise model selected select-wall objects/1 slot z 42
& $mesh tree revise selected resized resize objects/1/selections/slot xy 0.345 0.083
```

**`tree edit` is deprecated for independent edits.** Use `tree revise` to create a separate result or `tree update` to change a native workspace in place.

**Checked snapshot exchanges remain supported.** `tree edit WORKSPACE TREE NEW_WORKSPACE OP PATH ARGS` checks a clean schema 3 snapshot and exports a refreshed `tree/` alongside the result. Keep this path when you need fingerprint validation or a refreshed snapshot. Apply pending snapshot edits with `tree apply` before switching to native revisions. A native revision reads the saved workspace and skips the snapshot entirely.

| Command | Effect |
|---|---|
| `select-wall objects/ID NAME AXIS FACE` | Follow a closed band of quads across edges parallel to x, y or z. Choose a wall face, not a cap. An exterior wall can also match. |
| `select-box objects/ID NAME XMIN YMIN ZMIN XMAX YMAX ZMAX` | Save all object vertices inside the inclusive bounds, including disconnected parts. |
| `refine objects/ID LEVELS` | Evaluate 1â€“6 levels of Catmull-Clark subdivision on a separate object. The cage stays in the document. Select on the result. |
| `fold PATH AXIS U0 V0 U1 V1 WIDTH HEIGHT` | Displace along a positive axis around a tapered segment. Use signed height for ridges or valleys. U,V are Y,Z for X, Z,X for Y and X,Y for Z. Width is the distance to the first zero of the profile. |
| `tension PATH AXIS STRENGTH PASSES` | Smooth one coordinate toward edge neighbours, holding unselected vertices fixed. Strength is above zero through 1. Use 1â€“64 iterations. This is directional smoothing, with no cloth physics. |
| `conform PATH objects/ID AXIS DATUM GAP` | Project onto the outermost target triangles along x, y, z or a negative axis. The source plane at DATUM maps to the hit plus signed outward GAP. Relative axial thickness stays intact. Every selected vertex must hit. Check between samples for clipping. |
| `move PATH DX DY DZ` | Translate the named selection in mesh units. |
| `resize PATH PLANE WIDTH HEIGHT` | Set spans along xy, xz or yz about the bounding box center. Each side translates by half the span change. Centerline coordinates stay fixed. Use on rectangular profiles whose corners stay on their own sides of the centerlines. This preserves those corners without scaling their radii. |

Use lowercase names of up to 64 letters, digits, hyphens or underscores. Native named selections under `tree/objects/ID/selections/NAME` store exact vertex membership. Read-only `bounds.toml` and `vertices.tsv` files in the selection folder reflect the latest export. An operation can move up to 16,384 vertices. Native face validation runs on edits. Check clearance and intersections separately.

### Textured workspaces

For legacy projects keep `project.json` and its sibling `textures/` folder together when moving or backing up a workspace. Opening an older workspace in the editor moves embedded pixels into lossless PNGs. The editor shares identical images across channels and snapshots. It retains older images for recorded states. Treat these files as immutable and use `texture_import` to replace a texture. A missing or modified image prevents the affected project from opening.

Use the `save` command for a portable JSON artifact with embedded images. The viewer and command responses continue to supply complete texture data.

**Status:** Experimental and under active development. The command API and workspace format may change.

## Find modeling techniques

Run `atk-mesh-cli discover "layered fabric and compressed padding"` without an editor, or use `atk mesh discover "layered fabric and compressed padding"` in a project. The viewer offers the same search under Objects â†’ Modeling techniques. In a session send `{"command":"help","intent":"layered fabric and compressed padding"}`. Use `*` to browse.

For regional guidance, send `{"command":"help","intent":"integrate a raised panel","object":1,"faces":[12,13]}` to an editor. Replace the IDs with current ones. Alternatively use `vertices` (includes incident faces) or `"region":"selection"`. The response summarizes the sampled faces, components and bounds. Perimeter edges include cuts through a larger surface. Open edges have only one face in the entire mesh. Separate sampled pieces can connect outside the region.

Read `result.suggestion` before shortening CLI replies. Offline builds summarize one optional cue, and live sessions suppress repeats. Cues describe commands seen during this run and do not establish geometry defects. Set `suggestions: false` on a request to skip it.

## What you can do

- [Block out shapes with Form Guides](docs/workflow.md#blockout-with-form-guides) to establish silhouettes, cross-sections, and proportions before building geometry.
- Model with geometry edits, solid booleans, connected rim bevels, and creased subdivision.
- Inspect topology, measure geometry, review rendered captures, and preview materials and animation.
- Import FBX or GLB, unwrap and pack UVs, and export OBJ, FBX, GLB, or mesh-only STL.

See [parameterised construction recipes](docs/mesh-recipes.md) to regenerate panel and grip variants.

## Build a fresh mesh offline

Run `atk-mesh-cli --new-workspace .mesh/workspaces/one --file recipes/model.json --output assets/speaker.glb` from a project directory. The input is an ordered JSON array of native document commands. The CLI starts from an empty document and exports a GLB with its editable filesystem workspace. Both destinations must be new. The GLB can also live inside the new workspace.

Use `"as":"body"` on a document command and `{"ref":"body.object"}` in a later step, just as in an editor batch. Names are local to the recipe. Offline `intent` is metadata and cannot bind a result. Run `atk-mesh-cli discover --topic form-and-fit` for a continuous painted profile and checks before repeating a join.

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

For original manufactured assets run `atk-mesh-cli discover --brief "orbital relay with cylindrical hull, solar panels and painted markings"` or send `{"command":"help","intent":"...","brief":true}`. Follow the returned procedure and open `assembly-review` with the finished views. Use the full reference workflow for source matching and `critical-review` for complex assemblies or unresolved findings.

Reuse returned signatures. For missing commands, `atk-mesh-cli discover --commands revolve extrude_polygon capture` accepts 1–16 names and returns the same short signatures as MCP `mesh_schema` with `names`. Use a single `name` for full constraints. Use `summary:true` for compatible batches and retain the preview and spatial checks.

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
