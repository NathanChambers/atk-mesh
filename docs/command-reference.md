# atk-mesh command reference

## Repeated edits and material transfer

Use MCP `mesh_schema` with `search` for up to six matching command signatures, `names` for a known set, or `name` and optional `action` for complete parameters. Use `help` with `intent` for workflow guidance.

Compact MCP object queries return ID, name and vertex count. Use `{"command":"query_mesh","kind":"objects","fields":["name","bounds","face_count"],"limit":32}` for measured rows. IDs are always included. Filter with `ids` or `collection` and follow `next_offset`. Omit fields and set `response:"full"` for the original objects with context and links. Only reuse `if_revision` for an identical query in the same session.

Compact MCP defect pages keep all requested findings and use counts for the scope and topology lists. Explicit `offset:0` starts the first page. Use `response:"full"` for scope IDs and component lists. In native CLI requests use `response:"compact"` to opt into short object records or counted defect scope.

For a measured recess on a grid-like shell use `{"command":"deform","action":"region","object":1,"footprint":{"side":"+Z","center":[0,0],"size":[1,0.5]},"depth":0.05}`. The side selects one half of the object bounds. Center and size use the remaining world axes in XYZ order. Use a single exposed surface. Folded layers are not visibility filtered. The rim fits nearby rows, so it can include vertices just outside the rectangle. Positive depth moves the curved floor inward. Optional `transition` sets a ramp width in world units. Check the result with `inspect_defects` for intersections. For strict inclusive selection alone use `select_box` with object and footprint.

MCP `mesh_schema` accepts `command` as an alias for `name` and an optional family `action`. A mixed `names` list returns valid entries alongside individual lookup errors.

Compact MCP `pick` shows the selection overlay inline by default. Review it before editing. Use the returned `apply` as the first command in `mesh_edit` or `batch`. Large selections use a temporary reference in `select` or `selection_define`. The editor retains the eight most recent large picks until the revision changes or the session ends. Recapture and pick again if expired. Older editors return `apply.commands` to run together instead. Request `response:"full"` for explicit IDs.

Keep one editor open for the entire session and reuse its port. With MCP, keep the same project and session selected. After an initial `query_mesh` with `kind:"objects"`, clients can repeat that exact query with `if_revision` set to the cached revision. Reuse the cached result only when the reply has `unchanged:true`. Discard the cache when switching editors or changing query parameters.

Use `help` with an intent such as "rounded box cylinder primitives" for short command signatures alongside techniques. For signatures alone use `mesh_schema` with `search`. Exact command phrases return one signature. Use `names` for a known set or `name` for the full schema.

Compact MCP `mesh_edit` automatically summarizes groups of two or more summary-compatible edits without bindings or response overrides. Read `completed`, `result` (revision, counts and validation) and `preview` (inline image). Use `query_mesh` for object IDs or `view.response:"full"` for individual replies. Set `summary:true` explicitly to summarize single edits, collection changes and edits with bindings. Queries and incompatible steps retain individual replies. Set `summary:false` to disable automatic summaries. With `save_once:true`, compatible unbound groups skip intermediate inspection. A failed preview after successful edits reports `edits_applied`.

Use one help intent such as `revolve and paint with object_move` to get construction guidance, related signatures and an executable example. Each array entry is a native JSON object. Put arguments beside the command name.

Include additional command names such as `query_mesh` in the intent to retrieve up to 16 signatures in one call. Use `help` with `topic:"skill"` for the quick start. Reuse returned signatures before looking up full schemas.

Check `spatial.status` before finishing. Resolve `needs_repair` by correcting unintended contact and checking the new revision. Use a single profile through all color changes on one turned form. For `unchecked`, complete the inspection with `inspect_defects`. The status `intentional` means all reported contacts have explicit allowances and the scan completed. The status `clear` means a complete scan found no surface issues. Neither status covers solid containment.

After a successful revision change, `mesh_edit` returns `spatial` for the entire saved mesh alongside the preview. This surface check uses the same intersection rules as `inspect_defects`. It skips meshes above 2,048 triangles and tests up to 50,000 candidate pairs. Check `complete` before treating zero findings as clear. The highest-ranked pair reports its intentional count. Inspect overlapping joins with `inspect_defects` and `group_by:"object_pair"`. Enclosed solids and material displacement are outside the surface test. Plain `batch` skips automatic inspection.

Compact MCP `mesh_edit` fits visible geometry in orthographic previews. Supply `view.center`, `view.zoom` or `view.fit:false` to keep manual framing. Use `fit:true` for a standalone static capture. Compact MCP captures include the PNG inline. A batch containing `vertex_color_set` previews vertex colors unless you specify a mode.

The `revolve` axis accepts X, Y or Z in either case. For a solid of revolution use Y up, a counterclockwise radius/height profile starting and ending on the axis, and omit `closed_profile`. A clockwise profile automatically reverses face winding, including partial sweep caps. The operation reports `winding_corrected:true` and keeps input ring and band order. Reserve `closed_profile:true` for loops away from the axis. Put each command name and its arguments in the same object. This batch paints the entire object, then the second ring without querying vertices.

```json
{"commands":[
  {"command":"revolve","as":"body","name":"Body","segments":8,"profile":[[0,0],[1,0],[1,2],[0,2]]},
  {"command":"vertex_color_set","object":{"ref":"body.object"},"color":[1,0.9,0.8]},
  {"command":"vertex_color_set","ranges":[{"ref":"body.rings.1"}],"color":[1,0.4,0.3]}
]}
```

For visual iteration, group commands in one `mesh_edit` up to the next decision that needs an image. The compact MCP client sends the PNG once and replaces capture object vertex lists with counts. Request `view.response:"full"` on mesh_edit or `response:"full"` on capture for the SVG and vertex lists. Use `save_once:true` on mesh_edit to persist the completed prefix at the end, even if a later command fails. Leave it off when intermediate saves matter. This does not merge undo steps.

With compact MCP, use `mesh_schema` with `names` for parameter lists for up to 16 commands. Use `name` for a complete schema when choosing values. Reuse the editor's active selection or named selections and batch bindings instead of returning IDs to the model and sending them back.

Compact `mesh_edit` reports operation IDs, selection counts and final mesh checks. Its object list is limited to reported IDs on the current page. Request `query_mesh` with `kind:"objects"` for inventory. Set `view.response:"full"` before editing to retain the usual step replies and full preview metadata. Use `batch` for commands that need their individual results without automatic feedback.

Direct compact `inspect_defects` shows overall checks and examples from the first page. Repeat at the same revision with `offset:0` for that complete page, then follow `next_offset`. Explicit pagination and native batch queries preserve details. Check `complete` before interpreting a clean result.

Use an explicit batch object to opt into smaller replies and fewer saves.

```json
{"command":"batch","compact":true,"save_once":true,"commands":[
  {"command":"material_import","session":"olive","material_revision":1},
  {"command":"texture_assign","object":1,"texture":"olive"}
]}
```

- With `compact`, merge `common_result` into each successful step's result when present. Per-step operations, revisions and errors stay in `replies`.
- With `save_once`, successful edits are written at batch exit, including the successful prefix on a command failure. Step revisions and undo history are preserved. A process crash before the save can lose the entire batch. Debug sessions retain per-step saves. Check `persistence` on write failure and inspect the editor before retrying.
- `material_import` reads a current packed-ORM bake from the same project's Materials session and snapshots its color, normal and unpacked ORM channels as one texture. The destination name defaults to the session. Choose a fresh `name` for a new version. Optional `revision` guards the Mesh edit separately from `material_revision`.

### Summary receipts and bulk assignments

Use `summary:true` when the caller only needs the completed step count, final revision, mesh counts and validation. This takes precedence over `compact`. Supported steps are `collection_create`, `collection_update`, `collection_delete`, `object_delete`, `solid_boolean`, `object_duplicate`, `vertex_color_set`, `query_mesh`, `mold_panel`, `extrude_polygon`, `object_profile`, `object_instance`, `object_move`, `object_rotate`, `object_scale`, `revolve`, `sweep`, `object_create_box`, `object_add_box`, `uv_project`, `material_import`, `texture_assign` and `texture_assign_many`. Unsupported commands and step-level response overrides reject the batch before editing.

On successful summary batches, each `query_mesh` returns a `queries` entry with its one-based `step` and the `result` at that step. A query observes only preceding edits. Use `as` and `ref` to target a duplicate within the same batch. Omit `name` on `object_duplicate` to generate a unique name such as `Rod Copy` or `Rod Copy 2`. Explicit names must still be unique.

Pair `summary:true` with `save_once:true` to inspect once at batch exit for edit-only batches without bindings. Each edit still checks its revision and validates the mesh. Named bindings and debug sessions retain per-step inspection. If a step fails, check the one-based `failed_command` before retrying. Earlier successful edits remain applied. Use regular batches when per-step operation IDs, suggestions or captures are needed.

```json
{"command":"batch","summary":true,"save_once":true,"commands":[
  {"command":"texture_assign_many","assignments":[
    {"objects":[1,2,3],"texture":"olive"},
    {"objects":[1],"faces":[25,26],"texture":"marked"}
  ]}
]}
```

`texture_assign_many` applies up to 1024 object scopes in order as one revision and one undo step. Later assignments override earlier ones. A face list requires a single object. Use a null texture to clear assignments. Invalid scopes or textures roll back the entire command.

## Modeling families

Use a family as command and a single action. Put the action's fields at the top level. Ask `{"command":"help","family":"connect","action":"strip"}` for a focused schema. Omit action from help to compare routes.

| Family | Actions |
|---|---|
| `deform` | region, section, grab, stroke, profile, offset, radial, taper, stretch, pivot |
| `connect` | strip, loft, loops, faces, extend |
| `fit` | clearance, guides, chain, reference |
| `retopologize` | preview, patch, reroute, triangulate |
| `refine` | optimize, relax, triangles, subdivide |

For a fixed cage use deform for intentional shape changes, fit for external constraints and refine with optimize for bounded redistribution. The offset, radial and taper actions read the active selection. Use connect with strip and ID loops for an existing seam. Coordinate sections create new points. Retopologize replaces connectivity inside an explicit disk. Subdivide creates a separate object. Whole-object remesh_surface stays separate because it discards IDs.

Use preview:true on edits to inspect impact on a copy before applying. Read faces_added, faces_removed, faces_rewired, vertices_added, vertices_removed, vertices_moved and max_move (surviving vertices in model units). Retopologize with action preview already previews guided patches. Use that action with feature, fit_sheet:true and ridge_patch.sheet.charts for an attached fold. Review impact, sections and the returned apply. Execute apply verbatim at the same revision. Preview an entire transaction at the transaction level.

```json
{"command":"connect","action":"strip","name":"Panel","sections":[[[0,0,0],[1,0,0]],[[0,1,0],[1,1,0]]],"preview":true}
{"command":"refine","action":"subdivide","source":1,"levels":1,"name":"Check","preview":true}
```

Existing recordings and examples using the earlier single-command spelling still run. In public calls translate the operation using the table below and retain its arguments.

- deform — `shape_region` → `region`, `shape_section` → `section`, `sculpt_grab` → `grab`, `sculpt_stroke` → `stroke`, `sculpt_profile` → `profile`, `radial_offset` → `offset`, `radial_profile` → `radial`, `taper` → `taper`, `stretch_band` → `stretch`, `rake_opening` → `pivot`
- connect — `quad_strip` → `strip`, `loft` → `loft`, `bridge_loops` → `loops`, `bridge_faces` → `faces`, `extend_boundary` → `extend`
- fit — `fit_surface` → `clearance`, `fit_form_guides` → `guides`, `align_to_guide` → `chain`, `conform_surface` → `reference`
- retopologize — `preview_patch` → `preview`, `replace_patch` → `patch`, `reroute_edge_flow` → `reroute`, `retriangulate_region` → `triangulate`
- refine — `optimize_surface` → `optimize`, `fair_surface` → `fair`, `relax_surface` → `relax`, `improve_triangulation` → `triangles`, `subdivision_surface` → `subdivide`

## Structural modeling

Define an editable continuous field independently of the polygon budget. Inspect sections first. Preview a cage, review its fit, then submit the returned apply unchanged. A preview never edits the document.

```json
{"command":"define_structure","name":"shell","recipe":{"bounds":[[-1.5,-1.5,-1.5],[1.5,1.5,1.5]],"parts":[{"id":"body","kind":"box","center":[0,0,0],"radii":[1,0.8,0.45],"radius":0.15},{"id":"bowl","kind":"depression","center":[0,0,0.45],"radii":[0.65,0.55,0.65],"blend":0.05}],"constraints":[{"kind":"wall","start":[0,0,-0.22],"end":[0,0,-0.41],"margin":0.01}]}}
{"command":"inspect_structure","name":"shell","probes":[[0,0,-0.2]],"sections":[[[0,0,-1],[0,0,1]]],"slice":{"center":[0,0,0],"normal":[0,1,0],"up":[0,0,1],"width":2.8}}
{"command":"preview_structure","name":"shell","options":{"spacing":0.085,"fit":2,"redistribute":true}}
```

**Shape.** Bounds are [minimum,maximum] with room around the solid. Parts combine in order. Each needs a unique id and kind. Use blend for a smooth join, subtract:true for a cutter and offset for translation. All lengths are in model units.

- volume and depression use center and three positive radii. A depression cuts the preceding solid. box uses half extents in radii and optional fillet radius.
- ridge, roll and attachment sweep a round section along a path or a named form guide in guide. Set radius or give full widths at every sample. Use closed:true for a loop. Branch by joining paths with blend. An attachment bridges existing parts. Place the roll along a free sheet boundary.
- sheet and fold thicken equal-length rows of 3D points around their middle surface. Use at least two rows, positive thickness and closed:true to wrap the columns. Trace a fold from the root through its bend to the return. Keep gaps wider than the local sampling step. Geometry is a union of thick surfaces. Check separation after meshing.

**Constraints.** Each wall requires solid material over start to end, while clearance and depth require empty space. Specify margin, priority 0 (highest) to 3, adjust as a list of part IDs and travel as a maximum displacement vector. A locked part never moves. For a deep recess lock the cutter, reserve the void and move a backing part under a wall constraint. The bounded search tries translations along permitted vectors and reports the best sampled margins, moves, shortfalls and conflict locations. Each segment has 33 constraint samples. Add lines at likely thin spots. The field value is an approximate distance. Use section interval lengths to check wall thickness. A failed recipe preview returns no apply. For example, one constraint can be {"kind":"wall","start":[0,0,-0.22],"end":[0,0,-0.5],"adjust":["body"],"travel":[0,0,-0.15]}.

**Review.** inspect_structure lists names when name is omitted. For a saved name, read probes for normals, principal directions and nearby parts. Sections return alternating solid and open intervals in start-to-end order. Save svg from slice as text to see the reference with scale and numbered probes. For a shaded image before any topology exists pass view with the same center, normal, up, width and optional pixel size (32..512). Decode view.png_base64. Probe crosses include hidden points. This view samples the field, so check narrow gaps with sections. A preview with recipe only evaluates define_structure. Add options to preview building the first cage or regenerating the bound one. include_geometry:true returns positions and zero-based quads. The fit report measures sampled field residuals at one Catmull–Clark subdivision and the angle of the closest incident edge to a principal direction. Check base and subdivided wire and silhouette as well. A small residual can miss an entire feature.

**Production.** build_structure uses the saved name and options. Set spacing to a positive length and fit to 0..8 correction steps. Every accepted output passes base and one-level intersection checks. Choose one layout.

- Automatic closed surface cells. Use density entries with center, radius and factor 1..5 to refine coordinate bands. redistribute:true attempts valence-reducing quad rotations and surface relaxation. Inspect ambiguous_samples for sign changes needed to resolve diagonal contacts. Reduce spacing when thin features disappear. This mode can have many poles.
- A network object with normal and guides (form guide names) produces an open chart on the first surface visible along the normal. Use projected polylines, closed loops and branch lines ending on other routes. The graph splits crossings, solves integer counts and shares edge vertices. Supply counts keyed by guide for minimum divisions per segment. Four-sided cells match opposite counts. Large loops divisible by four default to a grid cap with a configurable corner sample offset. Other regions use even counts and spokes to a pole. Supply poles as an ordered array of 3D locations for non-four-sided regions or accept their centers. Inspect layout.regions and layout.junctions. Use relax_depth 0..12 for abrupt changes of height. A single chart cannot see around an undercut.
- A seed object with object, faces, origin, normal, up, scale, max_move and optional falloff fits an existing quad disk in place. The local z axis points along normal, y along projected up. Scale is world units per model unit. The perimeter is fixed and falloff is a number of edge rings. max_move is a world distance. The seed fit compares the isolated disk subdivision while validation checks the whole object.

**Editing.** Redefine by name to replace the recipe. The existing cage remains until regenerate_structure. That command resolves live guide dependencies, reuses options by default, and accepts pinned vertex IDs or a world center and radius. Partial changes leave dirty set. Use retopology:true for a full standalone layout replacement with new IDs. External edits to a bound cage block regeneration. Inspect guides_changed and externally_edited before rebuilding. forget_structure leaves the mesh and detaches its recipe. Treat guide snapshots, solved field and output as a unit when saving the project.

## Surface references and local regeneration

Documents have no fixed limit on the number of form guides or control points per guide. Thickness accepts one width or one per control point. Networks have no fixed chart or projected segment count. The generated cage still has a 16,000-point budget. Reduce edge sampling if the result is too dense.

For structural modeling, trace the fixed attachment and the free return separately. Use form_guide_set roles, a weighted sheet outline and variable sections. Preview a ridge_patch with a unique feature name and commit via replace_patch. Change guides and regenerate_feature locally with center, radius and pinned vertex IDs. Check the underside and wire before detailing. Freeze accepted faces with freeze_surface before changing connectivity. Compare matching faces with inspect_topology and a reference, then try bounded conform_surface or optimize_surface. Inspect the worst pair, poles and a subdivided view. A low distance alone cannot certify edge flow.

- form_guide_set accepts role boundary, ridge, valley, fold, attachment, free_edge, flow or landmark. A parent names an existing guide and restricts joined relief routes. Valley heights become negative and flow routes have zero height. Clear metadata with null. A weighted sheet outline accepts sections ordered by at (0..1 around the sampled outline). Supply thickness, release (0 attached to 1 free), projection, roll_degrees (±75), curvature (0.25..2), clearance (nominal minimum) and inset (0.2..0.8). Repeat the first key at 1 for a smooth wrap. Use [] to clear.
- Omit sheet.release when every section supplies release. For broad relief use ridge_patch.guide_fields with names of open three-control ridge or valley guides. In the patch frame the first point sets horizontal radius and baseline depth, the second sets peak position and absolute depth relative to baseline, and the third sets vertical radius and horizontal shear above the peak. The role determines the sign.
- replace_patch with feature and ridge_patch stores the original disk interior and recipe. query_surfaces lists names, recipes, face IDs and stale connectivity. regenerate_feature takes name and optionally a full ridge_patch override. The default keeps connectivity and IDs. Local masks affect this edit only. Use retopology:true to replace the full interior with new IDs. Rebuilds use the original host and current boundary in world coordinates. forget_surface removes a named record.
- freeze_surface takes name, object and optional faces. Use matching object and faces on inspect_topology with reference and optional guide. Upper bounds in targets apply to poles, faces, aspect_p95, aspect_max, angle_error_p95, density_p95, normal_jump_p95, smoothing_p95 (estimated one-step subdivision motion), alignment_p95, guide_gap_p95, deviation_p95 and deviation_max. Distances sample triangle corners, midpoints and centroid in both directions. Inspect failed and worst pairs. Edits reject failed targets.
- conform_surface requires reference. optimize_surface uses the starting region by default and scores aspect, angles and density over 1..12 iterations. Both require object and positive max_move and keep the perimeter fixed. Supply pinned IDs and optional center plus radius for a smooth local falloff. A zero changed count means no movement was accepted.

Ask `{"command":"help","intent":"build a creature with six eyes and a split jaw"}` for modeling techniques, pitfalls and relevant commands. Search uses local keyword matches. Use `"intent":"*"` for the full list, or an exact technique name to narrow the results. Read the returned help topics for the command contracts.

A local mesh workspace for iterative AI editing. Rust owns the document; the plain JavaScript browser and JSON CLI use the same command endpoint. No Node build step is needed.

## Composition

In batch, batch_submit and transaction, bind a step with "as" and reuse its full result via {"ref":"name.path"} inside later arguments. Use zero-based indices, e.g. "rim.items.0.vertices" or "band.rings.1". Edit outputs such as "rise.cap_faces" are shorthand for "rise.operation.cap_faces". Inspect returned fields when unsure. Names are local to one list. Batch supports reads and writes and keeps successful edits on failure. Transaction is atomic and edits only. Use wait:true for a synchronous transaction.

```json
{"command":"batch","commands":[{"command":"query_boundaries","object":1,"as":"rim"},{"command":"selection_define","name":"hem","kind":"path","closed":true,"vertices":{"ref":"rim.items.0.vertices"}},{"command":"inspect_loop","closed":true,"path":{"selection":"hem"}}]}
```

For a mesh with one connected face region named panel:

```json
{"command":"transaction","commit":true,"wait":true,"commands":[{"command":"extrude","object":1,"region":"panel","distance":0.1,"as":"rise"},{"command":"selection_define","kind":"faces","name":"top","faces":{"ref":"rise.cap_faces"}},{"command":"inset_region","object":1,"faces":{"selection":"top"},"distance":0.02}]}
```

selection_define stores exact IDs on the mesh and replaces a same-name selection. Use kind faces with faces, vertices with vertices, or path with ordered vertices and closed true or false. A closed path omits the repeated endpoint. Use query_selections with optional name, or selection_remove with name. Unlike a growing region, a selection keeps exact membership. Losing a member or breaking a path invalidates it. Undo restores it.

Use {"selection":"name"} in faces, vertices, pinned, path, boundary, edge, or as an entry in loops or guides. Use {"region":"name"} for faces or the corresponding unordered vertices and pins. Move, scale and rotate accept explicit vertices without changing the active selection. The vertices in a sculpt_profile stroke can use a named path. Ordered selections are useful for extending an existing boundary with quad_strip and using its returned rings in subsequent edits.

## Fitting and finishing a skinned asset

Query object IDs first. Lengths are scene units. Inspect a single pair of layers before and after an edit. The following examples use Sentinel IDs.

```json
{"command":"inspect_fit","object":22,"against":[20],"clearance":0.001,"poses":[{"clip":"crouch","time":1}]}
{"command":"fit_surface","object":22,"against":[20],"axis":[0,0,-1],"clearance":0.001,"max_move":0.06}
```

For an unrigged stress check, supply a named proxy and `move_vertices` offsets in place of a clip sample. Each starts from an independent temporary rest copy. For example, `"poses":[{"proxy":"press","offsets":[{"vertex":7,"delta":[0,-0.002,0]}]}]`. A proxy tests geometry only. Inspect `rest.passes` separately. The zero-based `first_failed_pose` follows request order. Any intersection or insufficient signed gap fails a sample. Check `example_faces` and up to 64 `short_vertex_ids`. With no samples, motion is untested. A missing target or clip is an error and supplies no motion evidence.

Fit edits the rest mesh. An axis separates projected bounds for rigid parts and may leave excess space. Omit it for local displacement along the nearest target normals. Open boundaries and pinned vertex IDs stay fixed in local mode. The signed vertex gap depends on winding. Check intersecting face pairs separately because edges can cross even when vertices clear. Neither measure establishes visibility. Inspect sampled poses again after fitting.

**Modular seams.** Supply two ordered paths of corresponding boundary IDs from separate objects. The paths must have equal counts. Set `closed:true` for rings without a repeated endpoint. Read the gaps, shading-normal angles and exact bone-weight matches in `mating.samples`. A null weight result means the check lacks skin data. The angle uses the next boundary edge's face at each sample and the preceding one at an open end. Inspect sharp corners separately. Only triangle contacts confined to matched positions and declared spans within tolerance are excluded. Overlaps and crossings away from the seam remain findings. This allowance applies to the current inspection only.

```json
{"command":"inspect_defects","mating":{"paths":[[1,2,3],[9,10,11]]},"tolerance":0.000001,"response":"full"}
{"command":"inspect_uv","object":1,"resolution":[2048,1024]}
```

Compare UVs at delivery resolution or omit `resolution` to use each assigned texture's size. Density is the square root of total mapped pixel area divided by total measured surface area. The worst triangle's stretch ratio compares the largest and smallest directional scales. A ratio of one is isotropic. Check `density.complete` for missing, singular or unscaled inputs. Repeated tiles contribute to density. A unique paint atlas still needs an independent overlap check.

Before assigning UVs, use one of these alternatives on a closed object.

```json
{"command":"remesh_surface","object":21,"method":"simplify","tolerance":0.002}
{"command":"remesh_surface","object":24,"method":"voxel","spacing":0.0045}
```

Simplification checks sampled distances in both directions. Voxel fusion can bridge neighbouring fingers and increase density. Inspect the result before keeping it. Both replace topology and interpolate colours and skin influences from the source surface. Refresh component IDs afterwards. For edits preserving topology, relax_surface also accepts tangential and pinned.

```json
{"command":"material_bind","clear_tint":true,"layers":[{"name":"Canvas","objects":[22],"tile":0.075}]}
```

For a transparent shell, assign a UV-mapped texture with `opacity` between 0 and 1. Use `texture_settings` with null to restore opaque rendering. Choose either opacity or alpha_cutoff. Material, textured and lit_vertex_colors captures composite the nearest transparent surface over opaque geometry. Inspection modes show solid geometry. The viewer blends translucent groups in draw order. GLB uses BLEND and uniform base colour alpha. Neither preview models refraction.

Layers apply in order to objects or faces. Omit tile to use existing UVs. Setting tile projects box UVs for repeating maps. Use material_import with replace:true and the current Mesh revision to update a texture. Inspect material captures with light_yaw in degrees and exposure in stops. These controls affect the preview only.

## Discovering saved shape information

Start with `{"command":"query_mesh","kind":"objects"}`. When present, an object's `available_context` lists bound landmarks and regions touching the object. Fixed landmarks and form guides are listed once in `workspace_context` because they use world coordinates. Each group has a count, up to eight names and a runnable detail query. For further landmarks use `query_landmarks` without a names filter. Check the returned vertex IDs against the intended object before editing a shared binding.

## Install and use in a project

Install both executables from this source directory with a current stable Rust toolchain:

```powershell
cargo install --path . --locked --target-dir target/install
atk-mesh --version
atk-mesh-cli --help
```

Cargo installs them into your Cargo bin directory (usually `~/.cargo/bin`); ensure that directory is on `PATH`. Node and Python are not needed to run the installed tool. The viewer is embedded in the server executable, so the source checkout is not needed at runtime. Rerun the install command after updating the source.

The separate install build directory avoids overwriting binaries running from `target/release`. On Windows, stop installed instances before reinstalling their executables.

Start the read-only viewer from the project root. Use `--project ROOT` to select a different root.

```powershell
atk-mesh --port 7878
```

Open http://127.0.0.1:7878 in your browser. Click the folder icon or press Ctrl+P to browse workspace folders, see mesh previews, or search by workspace path. You can also list the discovered directories with `atk-mesh-cli --port 7878 --list-workspaces`.

To edit a mesh, start an API-only editor for its workspace on a different port. The editor creates the workspace if needed and always runs without launching or serving the browser UI.

```powershell
atk-mesh --workspace .mesh/model --port 7879
```

Send commands to that editor from another terminal.

```powershell
'{"command":"help"}' | atk-mesh-cli --port 7879
'{"command":"help","topic":"workflow"}' | atk-mesh-cli --port 7879
'{"command":"query_resources"}' | atk-mesh-cli --port 7879
'{"command":"query_mesh","kind":"objects"}' | atk-mesh-cli --port 7879
'{"command":"capture","yaw":35,"pitch":25}' | atk-mesh-cli --port 7879 --output preview.png
```

The editor's port selects the mesh for every command or batch. Run each additional editor on its own port to work on multiple meshes in parallel. Each workspace allows one editor at a time.

See [project integration](project-integration.md) for Codex instructions, command files, scripting, backups, and limitations.

## Rigging and animation

For editable poses, contact timing, locomotion, motion diagnostics and contact sheets read `help topic motion-authoring`. Use `animation_set` with `clip.motion` to generate ordinary playback tracks and retain the source. Use the raw track commands below for manual keyframe control.

A native workspace can store a bone hierarchy, per-vertex skin weights, and named clips. The geometry editor uses the rest mesh. In the viewer header, open **Animation**, then use the search button beside the current clip to choose another clip. Press **Play** or scrub with the timeline slider. **Bones** draws octahedra for authored tails, **Hierarchy** draws parent links, and **Joints** marks the pivots. Toggle mesh visibility to isolate the rig. Switching to **Mesh** in the header shows the rest pose. Returning to **Animation** restores the paused pose.

```json
[
  {"command":"rig_set","rig":{"bones":[{"name":"root","position":[0,0,0]},{"name":"arm","parent":"root","position":[0.2,1.4,0]}]}},
  {"command":"skin_weights_set","weights":{"9":[{"bone":"arm","weight":0.75},{"bone":"root","weight":0.25}]}},
  {"command":"animation_set","name":"Idle","clip":{"duration":2,"looping":true,"tracks":{"root":[{"time":0},{"time":1,"translation":[0,0.01,0],"rotation":[0,3,0]},{"time":2}]}}}
]
```

- `rig_set` replaces the rig, including any existing weights and clips. Supply parents before children. Bone positions are world-space rest pivots with axes aligned to the rest mesh. `rig_clear` removes the rig.
- Supply an optional `tail:[x,y,z]` on a bone to set its display endpoint in world-space rest coordinates. Update an existing rig with `{"command":"rig_display_tails_set","tails":{"arm":[1,1.4,0]}}`. Use null to clear a tail. Tails affect the viewer overlay only.
- Use `{"command":"rig_rotation_limits_set","limits":{"wrist":{"axis":[0,-1,0],"max_swing":55,"twist":[-25,25]}}}` to set local joint limits. The nonzero axis is expressed in the bone's rest axes. Swing limits the tilt away from that axis. Twist is a signed range around it and must include zero. All angles are in degrees. For a hinge, set `max_swing` to zero and use the hinge axis for twist. Use null to clear a limit. Limits apply after clip interpolation in the viewer and pose captures. GLB export bakes constrained motion at 60 Hz, with step tracks kept as step tracks. Authored keys stay editable.
- `skin_weights_set` updates the supplied vertex IDs. Use one to four unique positive influences summing to one, or an empty list to clear that vertex. Unweighted vertices display at rest. Deleted vertices lose their bindings, and new vertices need weights.
- To assign a two-bone blend, use `{"command":"skin_weights_set","object":2,"ramp":{"bones":["upper","lower"],"start":[0,1,0],"end":[0,2,0],"easing":"smoothstep"}}`. Scope it with `object`, a `vertices` list, or the current vertex selection. The command projects rest positions onto the start-to-end axis, clamps both ends to full weight on the corresponding bone, and replaces weights in scope. Choose `linear` or `smoothstep`.
- To bind a rigid part, use `{"command":"skin_weights_set","object":2,"bone":"upper"}`. Every current vertex of the object gets weight 1 on that bone, replacing its previous influences. The command also works on linked instances, with independent weights on each object.
- `animation_set` creates or replaces a named clip. Key times are seconds in strict ascending order. Translation offsets and XYZ rotations (degrees, applied X then Y then Z) are parent-relative. Translation interpolates linearly and rotation follows the shortest quaternion path. Tracks hold their endpoint poses outside the keyed interval. Match the start and end poses for a seamless loop. `animation_remove` deletes a named clip.
- A top-level `shared_curve` in `animation_set` expands scalar `keys:[[seconds,value],...]` into regular bone tracks. For each bone in `channels`, optional `rotation` and `translation` vectors specify the local offsets at value 1. Negative values and overshoot are allowed. Explicit `clip.tracks` can coexist on other bones. The generated tracks are saved as ordinary editable keyframes.

```json
{"command":"animation_set","name":"Close","clip":{"duration":1},"shared_curve":{"keys":[[0,0],[0.7,1.1],[1,1]],"channels":{"left":{"rotation":[0,0,20]},"right":{"rotation":[0,0,-20]},"slider":{"translation":[0.2,0,0]}}}}
```
- `query_rig` lists bones, weighted vertex count and clips. Add `response:"full"` to read all authored data. Changes are undoable and saved with the workspace.
- `query_animation` pages through clip summaries with duration in seconds, looping, and track count. Add `clip:"Idle"` to list tracks, key counts and first/last key times. Add `bone:"Chest"` to page through that track's exact keys. Use `limit` (1â€“256), `offset`, and the returned `next_offset`. Pass the returned `revision` on successive pages or edits to reject stale reads and writes.
- Use `animation_update` with the clip `name` and `duration` or `looping` to edit metadata. Duration changes preserve key times and must contain all existing keys. Use `animation_track_set` with `name`, `bone`, and `keys` to add or replace a single track. Use `animation_track_remove` with `name` and `bone` to remove a track. Each clip needs at least one track.
- Set track interpolation using `animation_track_set` with `interpolation:"step"`, `"linear"`, or `"cubic"`. Omit `keys` to change only the interpolation. Linear is the default. Cubic applies ease-in and ease-out to each segment, including quaternion rotation, with no authored tangent handles.
- Use `animation_sample` with `clip` and `time` for world-space posed bounds and bone transforms. Pass `bones` to filter by name. Use `kind:"vertices"` and optional `vertices` IDs to read skinned coordinates. Both queries support paging and return a revision. Rotations are XYZW quaternions.
- Use `animation_keys_edit` with a clip `name` and an array of edits. `set` takes `bone` and `key` and replaces a key at the same time. `remove` takes `bone` and `time`. `retime` takes `bones`, inclusive `start` and `end`, and optional `scale` and `shift`. Scale is about `start`, then shift is applied in seconds. Invalid times, duplicate times, and empty tracks reject the entire edit.
- Use `animation_ik_bake` with a clip `name`, a three-bone `chain` in parent order, world-space `target` and `pole` points, and `start`, `end`, and optional `fps`. The pole sets the bend direction. The bake reports unreachable samples and maximum reach error. It replaces keys inside the interval, sampling neighboring poses one frame outside when there is room. Optional `tip_rotation` is a world-space XYZ rotation in degrees. Omit it to preserve the tip's sampled world rotation. The contact is baked into the tracks, so check between-frame drift when precision matters.
- `export` with `format:"glb"` writes static meshes with their pivots, or rigged meshes with skin weights, inverse bind matrices and clips with root motion. Cubic easing is baked at up to 60 samples per second per interval, and step tracks remain step tracks. Looping metadata is stored in clip extras. Faces with complete UVs and an alpha cutoff embed their base-color PNG in a double-sided unlit mask material. Opaque materials with complete UVs embed base color, tangent-space normal and packed metallic/roughness maps. Height and specular are available separately through `texture_export`. OBJ and FBX export rest geometry.
- For still images, pass `clip` and `time` in seconds to `capture`. All camera, visibility and render mode options apply. Looping clips wrap the time and one-shot clips clamp it. The reply reports the requested and sampled times under `animation`. Pose captures render a temporary mesh and return artifacts without creating a modeling selection view.

```powershell
'{"command":"capture","clip":"Squat","time":1.8,"yaw":40,"pitch":5,"center":[0,0.75,0],"zoom":320}' | atk-mesh-cli --port 7879 --output squat.png
'{"command":"animation_sample","clip":"Squat","time":1.8,"bones":["Foot.L","Foot.R"]}' | atk-mesh-cli --port 7879
'{"command":"export","format":"glb"}' | atk-mesh-cli --port 7879 --output character.glb
```

## Project workspaces

The server discovers mesh directories recursively from the project root. A workspace contains a native `project.json` and normally has `workflow.json`, `resources/`, and `sessions/` alongside it. Discovery skips linked directories, `.git`, `.svn`, `node_modules`, `target`, `Library`, and the resources and sessions inside known workspaces.

Each browser tab has its own mesh selection. The viewer polls the selected mesh's latest saved revision. A legacy or standalone `project.json` may have no revision label until an editor opens it. The viewer reads workspace files and never starts an editing session.

Each editor saves changes automatically and owns its own undo history. Stop an editor with Ctrl+C when you finish editing. The project viewer continues to display the latest saved geometry and revision.

After changing a surface or pivot, rerun the relevant inspection preset to measure clearance in the new pose. For a moving part, repeat the measurement in the poses where the gap is smallest.

When workspace persistence fails, the CLI prints the command reply and exits with status 1. A batch stops at that reply. `ok` reports whether the command succeeded, while `recording_error` reports the write failure. `persistence.revision` identifies the editor's current revision, and `persistence.revision_changed_in_memory` tells you whether the command advanced it. `persistence.project_saved` is true when that revision reached `project.json`, false when a required project write did not complete, and null when the command required no project write. Check these fields before resending an edit.

## Command discovery

Send `{"command":"help"}` for a short task index or `{"command":"help","all":true}` for the complete topic list. Open one topic at a time with `{"command":"help","topic":"workflow"}`. Use `workspace-resources` for references and saved captures and `command-api` for the core command reference.

The server embeds this reference, the modeling workflow, and the project guide. Topic responses contain `text`, `total` line count, `offset`, and `next_offset`. Pages default to 32 lines. Set `limit` to 1â€“256 and request the next page using the returned `next_offset` until it is null. Help is read-only and appears in the command recording. Invalid topic names or pagination values return a structured error.

For a short inspect/edit/capture/save walkthrough, read `{"command":"help","topic":"minimal-example"}`.

## CLI feedback

Run `feedback_submit` and `feedback_list` as single JSON requests to `atk-mesh-cli`. They work without a running editor and print JSON to stdout.

```powershell
'{"command":"feedback_submit","kind":"workflow","summary":"Document door swing reviews","goal":"Check clearance through the full swing","observed":"The guide covers the closed pose only","suggestion":"Add a worked example with intermediate poses","related":"help:workflow"}' | atk-mesh-cli
'{"command":"feedback_list","limit":32}' | atk-mesh-cli
```

Use `missing_capability`, `command_issue`, `documentation`, or `workflow` as the kind. Include the goal, what you tried, what happened, and any workaround in the report. The required text fields are `summary`, `goal`, and `observed`. The optional `suggestion` and `related` fields accept text, including a command name, help topic, or replay trace reference. Omit credentials and sensitive project data. The CLI assigns an ID, timestamp, and version and returns the ID and inbox directory.

`feedback_list` returns reports newest first. Filter by `kind` if needed. Pass the returned `next_before` as `before` with the same filter to read the next page. A null cursor marks the last page. The default limit is 32 and the maximum is 256.

The inbox is shared across workspaces for the current OS user. It defaults to `%LOCALAPPDATA%\atk-mesh\feedback` on Windows, `~/Library/Application Support/atk-mesh/feedback` on macOS, and `$XDG_DATA_HOME/atk-mesh/feedback` on Linux, with `~/.local/share/atk-mesh/feedback` as the Linux fallback. Existing legacy inboxes are reused when the new inbox does not exist. Set `MESH_FEEDBACK_DIR` to an absolute directory path to override the default. The list response includes the resolved path even when empty.

## Full-volume reconstruction

`reconstruct_volume` uses a local TripoSR model to generate an editable mesh from an image. Set `ATK_MESH_TRIPOSR` to a checkout of [TripoSR](https://github.com/VAST-AI-Research/TripoSR), and optionally set `ATK_MESH_PYTHON` to the Python executable for that environment. The environment needs PyTorch, Pillow, OmegaConf, einops, trimesh, imageio, rembg, transformers, huggingface-hub and scikit-image. The adapter uses scikit-image for mesh extraction. Model weights are loaded from the Hugging Face cache or downloaded on first use.

```json
{"command":"reconstruct_volume","image":"ref.png","mask":"mask.png","resolution":128,"aspect":"front_three_quarter","source":"original"}
```

Use a PNG with foreground alpha or supply a same-size mask PNG with white foreground. Use `--output` with the CLI, or `output_path` in stdio MCP. Output is editable project JSON or geometry-only OBJ. The model estimates orientation and shape in normalized coordinates. The response reports boundary and nonmanifold edge counts and suggests additional reference views. A closed edge count alone does not establish accurate hidden geometry or absence of self-intersections.

For an offline checkpoint, set `ATK_MESH_TRIPOSR_WEIGHTS` to the directory containing the trusted TripoSR `config.yaml` and `model.ckpt`. Keep TripoSR's DINO encoder configuration in the Hugging Face cache used by Python.

## Depth reconstruction

`depth_mesh` back-projects a depth PNG into an open editable mesh. `fit_depth` takes a saved project and moves explicitly selected visible vertices toward samples from the same kind of depth view. Optional landmark bindings supply a target pixel per selected vertex. Both commands run locally without an editor and write native project JSON or OBJ. For CLI requests, pass the output with `--output`. Stdio MCP takes `output_path`.

Relative paths resolve from the CLI process's working directory. Use absolute paths for images and saved projects when running from another directory. See [the editor handoff walkthrough](reconstruction.md#open-a-depth-reconstruction-in-the-editor) for a complete example.

```json
{"command":"depth_mesh","view":{"camera":{"width":384,"height":384,"yaw":0,"pitch":0,"zoom":125},"mask":"mask.png","depth":"depth.png","distance_range":[0,0.85],"maximum_jump":0.035,"aspect":"front_three_quarter","source":"original"}}
```

Use pixel-aligned depth and mask PNGs with camera dimensions matching the maps. The pixel budget is 262,144. White mask pixels keep geometry and black pixels exclude it, including internal holes. Depth uses 8-bit or 16-bit grayscale and maps black to the near end of `distance_range` and white to the far end in scene units along the camera axis. Orthographic distances are relative to the camera center. Set `maximum_jump` to reject triangles spanning depth discontinuities. It defaults to 5% of the supplied range.

For `fit_depth`, also supply `project` as a saved JSON path and `vertices` as vertex IDs. Optional `landmarks` entries use `{"vertex":12,"pixel":[180,96]}`. `strength` defaults to 0.5 and `maximum_move` defaults to the view's `maximum_jump`. Use a new output path to keep the original project available for comparison. The reported mean distances measure movement toward the sampled targets for that pass. Calibrate the camera and fit range before comparing results.

`depth_mesh` and `fit_depth` include a `reference_coverage` advisory. Label views with `aspect` and `source` when known. The response suggests missing side and rear references. Generated views are recorded as such and can be used as companion references.

## Batch commands

Pass a JSON array of 1â€“1024 command objects through stdin, `--command JSON`, or a UTF-8 file. The CLI detects arrays automatically. Use `--batch` to require array input. Update both the CLI and server to use single-request batching.

```powershell
'[{"command":"query_resources"},{"command":"query_mesh","kind":"objects"}]' | atk-mesh-cli --port 7879 --batch
atk-mesh-cli --port 7879 --batch --input recipe.json
```

The CLI sends the whole array in one request. The server checks that every entry is an object with a nonempty `command` string before executing anything. It then runs the commands in order without interleaving requests from other clients. Later commands see earlier changes. Commands that need a returned ID or revision belong in a follow-up request.

The CLI prints one JSON line per attempted command after the batch reply arrives. It stops at the first command failure, includes that reply, and exits with status 1. Earlier edits remain applied and keep their normal undo and recording behavior. Use `transaction` for supported edits that must commit together. `--output` is available for single commands. Batch capture and save replies include their normal artifact paths. Commands wait for the server reply by default. Pass `--timeout SECONDS` to set a socket read timeout. If the connection drops or times out before the reply arrives, use the reported `cli_request_id` to find matching inputs in the workspace session event records. A missing event can mean the command is still running. For batches, check which events were recorded before retrying.

For batches that may outlast a tool call, use `batch_submit` and `batch_status` through the CLI or MCP. Direct HTTP clients can POST the same JSON to `/batch-jobs` on the editor port.

```json
{"command":"batch_submit","id":"hardware-pass-1","commands":[{"command":"inspect"},{"command":"capture","mode":"shaded","width":400,"height":300}]}
{"command":"batch_status","id":"hardware-pass-1"}
{"command":"batch_status","id":"hardware-pass-1","reply":2}
```

Choose an ID of 1â€“80 lowercase letters, digits or hyphens. Reuse the same ID and identical commands if the acknowledgement was lost. The editor runs one job at a time and returns busy responses for ordinary requests while it runs. Status reports completed command attempts, the current one-based command index, and the last confirmed saved revision. Fetch a reply by its one-based index to retrieve results or artifact paths. A failed job stops at the first unsuccessful command and keeps prior successful edits.

Jobs and replies are saved under `batch-jobs/` inside the workspace. A client disconnect leaves the job running. If the editor exits during a job, status reports it as interrupted after restart. Inspect the saved revision and last receipt before submitting the remaining work under a new ID. The command in progress at interruption may already have reached the saved project.

A standalone `transaction` sent through CLI or MCP uses this job path automatically. Its initial reply is a job receipt. Poll `batch_status` and fetch `reply:1` for the normal transaction result, including any preview ID or artifacts. Supply a stable `job_id` before sending so you can recover a lost acknowledgement by polling or resubmitting the same transaction with that ID. Otherwise a job ID is generated, and the CLI also prints it to stderr before sending.

```json
{"command":"transaction","job_id":"cartridge-edit","commit":true,"commands":[{"command":"object_move","object":1,"value":[0.2,0,0]}]}
{"command":"batch_status","id":"cartridge-edit"}
{"command":"batch_status","id":"cartridge-edit","reply":1}
```

Use CLI `--wait` or MCP `wait:true` for a standalone transaction that must return its result synchronously. CLI `--debug` and `--output` on a standalone transaction require blocking mode. Commands already inside an ordered batch execute in that batch. Raw HTTP clients using `/command` can submit a one-command job explicitly via `/batch-jobs`.

## Editor lifecycle

Workspace editors exit after 30 idle minutes by default. Set `--idle-timeout SECONDS` on launch to choose another interval or `--keep-open` to start pinned.

```json
{"command":"editor_lease","action":"status"}
{"command":"editor_lease","action":"renew"}
{"command":"editor_lease","action":"pin"}
{"command":"editor_lease","action":"unpin"}
{"command":"editor_lease","action":"close_when_idle"}
```

Use these commands through the CLI or MCP. Direct local HTTP clients can POST the same JSON to `/editor-lease`. Status is the default action and returns whether the editor is pinned or closing, whether a batch is active, and the idle time remaining when a countdown is in effect.

A mesh edit that advances the revision, a completed batch, an explicit renewal, or an unpin starts a fresh idle interval. Viewer polling and status requests leave the countdown alone. The editor stays alive while a batch runs. `close_when_idle` takes priority over a pin and stops accepting new work while an active batch drains. After exit, reopen the workspace to read the saved mesh and job receipts.

## Reference preparation

Start with the intended use, fixed dimensions, moving parts, and essential visual traits. Separate measured dimensions from proportions inferred from images.

1. **Model directly** when primitives, a profile extrusion, parallel sections, or a loft can express the shape and meet the fit constraints. For a hinge bracket with a known mounting footprint and thickness, extrude the outline to size and use a side view only if it would resolve the bend or offset.
2. **Use depth** when the shape question is the relief of a visible surface and a calibrated, pixel-aligned depth map and mask are available. For a shallow carved panel, use `depth_mesh` for an open front surface or `fit_depth` for selected vertices on an existing blockout. Plan the back and concealed surfaces separately.
3. **Use full-volume reconstruction** when an irregular volume needs an editable estimate and simpler methods leave essential shape unresolved. Treat `reconstruct_volume` output as a starting mesh and check it against the source views and fixed dimensions. Record unseen geometry as inferred.

Use the views that resolve each part's silhouette or fit. Describe whether the geometry follows an observed profile or an inferred shape. When views conflict, use the original design and check consequential inferences against a dimension or another view.

Save relevant images or URLs with `resource_add` and retrieve them with `query_resources`. A workspace-local PNG can supply a camera-aligned reference for overlays.

See `editable-solids-and-subdivision` for direct construction, and `depth-reconstruction` and `full-volume-reconstruction` for reconstruction inputs.

## Physical construction

An editor may return a single optional `suggestion` with a reason and a runnable read-only `request`. A section may help when component bounds overlap. A reported contact may point to a local neighbourhood. Treat these as leads only. No extra inspection runs automatically. The editor shows each type at most once per session. Pass `"suggestions":false` on a request to skip it.

For an unfamiliar feature, imagine a cut through it. What supports the shape? What moves, folds, compresses or continues out of sight? A dark contour might be a joint, a return or a reflection. Use a second angle or construction reference when the answer changes the silhouette, contact, or visible depth. Keep the simplest representation that reads at the intended distance.

- For a continuous form, follow its ridge or opening. If the edge flow fights it, change the patch. For separate parts, consider a seat or a return. For a soft layer, vary the shape near contact.
- Try `help` with an intent like "compressed layered padding" or "swivel joint". These are starting points. No checklist, saved brief or per-edit validation is needed.
- Find nearby authored geometry without knowing IDs. `{"command":"query_neighborhood","center":[0,0,0],"radius":0.025,"limit":12}` returns nearest triangle points, face ownership, indexed polygons, vertex positions and edge incidence. Optional object, offset and limit narrow results. Dihedral bend_degrees is the unsigned angle between adjacent cage face normals, not smooth curvature. Use reflection_stripes for the subdivided surface.
- `{"command":"inspect_section","object":1,"neighbors":[2],"origin":[0,0,0],"normal":[0,0,1],"width_axis":[1,0,0],"probe":0,"explode":0.015,"svg":true,"response":"full"}` cuts both parts. Probe measures ordered depth crossings at a section width. Spacing is along that line. Infer wall thickness or a gap only after checking ownership and closed contours. Move a probe off coincident edges or tangencies. Use measure_clearance for closest surface distance.
- Explode shifts each successive object along the SVG depth axis by the requested step. Coordinates and readings remain assembled. Omit response full when saving SVG with CLI --output. For a 3D reveal, use capture hide_objects or solo_objects. All are read-only.

## Anatomy sections

Use a form guide to trace a desired contour and a section measurement to inspect the current surface. Compare measurements at the same locations after an edit.

### Form guides

Start a blockout with the silhouettes, sections, and feature boundaries that determine the first faces. Add a marking where the path also communicates flow, a surface turn, or a mounting location. See the `workflow` and `semantic-form-guide-markings` help topics.

Use `form_guide_set` to save a named world-space polyline. A guide may sit on, inside, or outside the mesh and stays fixed when vertices move or are replaced. Pass `closed:true` to join the last point to the first. `query_form_guides` reads the guide points and `form_guide_remove` deletes a guide. Setting a guide with an existing name replaces it. These edits are undoable.

```json
{"command":"form_guide_set","name":"lower pec","points":[[0.02,1.34,0.11],[0.10,1.31,0.12],[0.19,1.35,0.09]]}
{"command":"capture","yaw":35,"pitch":0,"form_guides":["lower pec"]}
```

For a lobe or padded edge, specify physical thickness along a nonzero world direction. Supply one full width in model units or one per control point. Widths interpolate linearly across each span, including the closing span.

```json
{"command":"form_guide_set","name":"lower outline","points":[[0,0,0],[0,-0.01,0.01],[0,0,0.02]],"thickness":{"direction":[1,0,0],"widths":[0.002,0.008,0.004]}}
{"command":"query_form_guides","names":["lower outline"],"samples":true}
```

Compare the front and underside with `capture.form_guides`. The query returns `envelope` in negative then positive direction at the same indices as `samples`. Each side is half the width from the outline. Ordinary guide strips and fitting use the centre curve. Omit thickness to retain it or pass `thickness:null` to clear it. Update per-point widths when changing the control count.

#### Weighted ribbons and attached folds

For attached folds or ears start with preview_patch and top-level "fit_sheet":true alongside ridge_patch.sheet and feature. Use a closed weighted outline, release zero along the attachment and one on the free return with gradual transitions. Supply normal, up, spacing, sheet center, inset and columns. Start with the outline alone. Read fit.trials and use the returned apply verbatim. To add internal details, retain fit.correction as the full ridge_patch and add ridge or valley guide_fields or relief paths. Check the underside, silhouette, internal landmarks and wire. A successful fit only validates the cage.

Fit tries the original first. On geometric failure it measures the projected outline and height above the selected host. It tries alternate spacing, broad raised fields and a reduced sheet.thickness_scale (allowed range 0.7 to 1.3) with the original release and protected boundary. It stops at the first valid section, then ranks nearby grid column counts and corner rotations by aspect, angles and density. The returned apply stores explicit parameters and can be replayed without searching. If no candidate passes there is no apply. Inspect the first and last error and adjust the guide. Leave fit_sheet off for exact authored parameters.

A free edge needs a front high enough to clear the return. Start with a broad ridge in ridge_patch.guide_fields. Give the open guide three controls for side, peak and top. Preview that support before adding valleys. If quads fail near the attachment or fold, adjust spacing, release or thickness. Changing corner only affects the central grid.

For a folded sheet continuous with the host, add this option inside `ridge_patch` on `preview_patch`. Use a closed weighted outline with one release factor per control. This six-control example uses world units.

```json
{"sheet":{"outline":"flap edge","center":[0,0,0],"release":[0,0,0.5,1,1,0.5],"inset":0.45,"columns":6,"corner":0}}
```

The outline marks the middle of the edge thickness. Place released portions above the host, with positive full widths along the patch normal. Release 0 blends into the host, 1 folds back underneath. The inset fraction (0.2–0.8) sets how far the root sits toward the center. Keep the outline star-shaped around that center in projection. Allow up to seven spacings of surrounding skin on the attached side. The paths array is optional for a sheet. Use an even disk perimeter of 12–128 edges. Columns and half the perimeter count minus columns give the two grid dimensions, each at least two. Corner selects the first grid corner by boundary index.

The sheet uses continuous quad strips around the contour with a grid inside. Open paths control surface relief only. Omit curl and join flags in this mode. Inspect returned sheet.root, rear, edge, front and poles IDs and verify section clearance after smoothing. If the return crosses the bowl, reduce inset or recess depth, or raise the outline. Widths describe the construction before fairing.

`{"command":"quad_strip","name":"edge","envelope_guide":"lower outline"}` joins the two envelope sides exactly at stored sample positions. Use a positive width throughout and a direction transverse to the path. The returned rings follow authored order. Use a transaction preview for a separate strip.

For a continuous surface, select a disk with an even perimeter and one depth per projected point. Use open weighted guides whose thickness direction parallels the outward normal. For example, with two such guides on a panel facing +Z, substitute the panel's face IDs and dimensions below.

```json
{"command":"preview_patch","object":1,"faces":[1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16],"ridge_patch":{"normal":[0,0,1],"up":[0,1,0],"spacing":0.0025,"fairing":2,"paths":[{"guide":"rim","height":1.4,"curl":0.7},{"guide":"branch","height":0.8,"join_start":true}],"fields":[{"center":[0.02,0.02,0],"radii":[0.008,0.01],"depth":-0.004}]}}
```

Inspect `routes` for ordered shared edge IDs. Submit the returned `apply` with its revision, or discard it. Rebuild from the original disk after editing guides. The resulting mesh is independent of subsequent guide edits.

- `spacing` controls station distance in world units. Start near half the thickest width. The patch keeps its perimeter fixed. Pairing every second boundary vertex works best with even edge counts between sharp corners. Move the selection out one row if a corner clips the projection.
- `height` scales full local width along the normal (absolute maximum 5). `curl` shifts the crest across the tangent (signed, absolute maximum 1.5). Reverse its sign when reversing the path to retain the fold direction. Taper width to zero at free ends. Verify actual return clearance on sections. A nonzero curl alone does not ensure an undercut.
- Use `join_start` or `join_end` within one spacing of an earlier route. The endpoint snaps to its nearest station. Unmarked crossings are invalid. The strongest relief wins where paths overlap. Up to 16 paths and 32 optional Gaussian fields are supported. Field radii follow projected right and up, tilt shears right per unit up, and negative depth recesses the surface.
- Optional `fairing` runs 0–8 smoothing passes on the interior. Increase spacing for the 4096-face budget. Reduce curl or height on collision and inspect the host for folds. Check nearby objects separately. Preview rejects incomplete host collision checks.

**Check anchors before replacing topology.** A transaction with existing bound landmarks reports `binding_audit` and `unresolved_bindings`. Use `response:"full"` for the old and new IDs. Retained IDs follow the edit. Rebound IDs reflect an explicit change. Missing IDs can have up to eight coincident new candidates per vertex, with the total in `candidate_count`. Even a single match requires confirmation. Ambiguous, missing, removed and detached bindings fail the optional `guards.preserve_bindings:true` check, including pre-existing losses.

Add `landmark_pairs` and `form_guides` inside `preview` to compare before and after. A pair can be `resolved`, `hidden` by a visibility filter, `unbound` when the actual name is absent, or `missing` with deleted vertex IDs. Check path membership and side before rebinding with `landmark_set`. Preview again and commit the returned preview ID against its revision.

**Verify a crease.** Compare fixed shaded, topology and unlit `textured` captures. Add `edge_checks` to `inspect_shading`, or save the same options under `shading` in `review_define` or `review_update`. An open edge has one face. A missing edge has none. A shared edge reports its face turn and the normal gap at each endpoint in degrees.

```json
{"command":"inspect_shading","object":1,"edge_checks":[{"edge":[1,2],"expected":"smooth"},{"edge":[2,3],"expected":"split"},{"edge":[3,4],"expected":"open"}]}
```

Read `edge_checks[].passes` separately from per-face quality. Rerun at the current revision and compare the preset version. Read `row_warnings` on `inspect_loop` or each `inspect_edge_flow` candidate. Each warning identifies three consecutive IDs around a turn over 90 degrees, a spacing change greater than 3 to 1 or a collapsed span. Sharp corners and reductions can be intentional.

To trace in a camera view, replace `points` with `trace:{camera:{...},samples:[[pixel_x,pixel_y,depth],...]}`. Depth is measured along the camera ray. Positive depth goes into the view. For an orthographic camera, the ray starts on the camera's center plane, so points toward the viewer have negative depth. Use `form_guides:true` to include every guide in a PNG capture, or use **Settings â†’ Form guides** to show or hide the overlay while orbiting in the project viewer.

Set `interpolation:"spline"` to draw a smooth curve through the control points. Existing guides can switch modes with just the name and interpolation, and `interpolation:"polyline"` restores straight segments. Closed splines wrap smoothly across the seam. Use `query_form_guides` with `samples:true` to return the same sampled 3D curve used for captures, alongside the editable control points.

Use `landmark_set` to save a fixed world coordinate or bind a name to the centroid of mesh vertices. `query_landmarks` returns current positions and accepts a `names` filter. A binding with deleted vertices reports the missing IDs and a null position until you rebind it. `landmark_remove` deletes a named point. Landmark edits are undoable and saved with the project.

```json
{"command":"landmark_set","name":"chest target","position":[0,1.4,0]}
{"command":"landmark_set","name":"sternum","vertices":[12,13]}
{"command":"query_landmarks","names":["chest target","sternum"]}
```

Both `inspect_section` and `shape_section` accept `landmark:"chest target"` in place of `origin`.

For an anatomy review, pass `landmark_pairs:[{"target":"nose tip target","actual":"nose tip mesh"}]` to `capture` or a saved review. The target names a fixed landmark. The actual landmark binds to mesh vertices. You can define the review before binding the mesh landmark. The PNG displays the target as a teal cross and the bound position as an orange marker. The report includes the actual-minus-target world offset and the pixel offset for each camera. The actual marker and offsets are absent when the binding is missing or hidden. Use both front and profile views to check dimensions that one view cannot show.

Use `inspect_section` to measure a plane cut through an object. Set the origin at the body landmark you want to check, use the plane normal along the torso or limb axis, and supply a width direction. The tool projects that direction onto the plane and uses `normal Ã— width_axis` as positive depth. Choose the sign of the normal so that positive depth points toward the front of the body.

```json
{"command":"inspect_section","object":1,"origin":[0,1.4,0],"normal":[0,-1,0],"width_axis":[1,0,0],"svg":true}
```

Contours are in section-plane coordinates, ordered as width and depth. The bounds give minimum and maximum extents across all contours, so a plane through both legs reports their combined span. Each contour reports whether it is closed. The result describes the authored polygon mesh. An empty cut has no extent or SVG. With `svg:true`, use CLI `--output section.svg` to save the outline at its measured aspect ratio.

Use `shape_section` on the vertex IDs of an authored loop or patch to adjust its width, depth, and depth offset independently about the same origin. The edit preserves axial positions and vertex IDs. Select all rings that should change together or use smaller edits across neighboring rings to control the transition. Use `shape_region` for local smoothing and muscle shaping.

```json
{"command":"shape_section","object":1,"vertices":[12,13,14,15],"origin":[0,1.4,0],"normal":[0,-1,0],"width_axis":[1,0,0],"depth_scale":1.12,"depth_offset":0.015}
```

To repeat a chest or pelvis measurement alongside fixed-camera images, add named section requests to a saved review. `standard_views:true` includes front, side, rear, top, and three-quarter images. Choose orthographic projection for matched proportion checks. Use a separate shaded subdivision capture with `subdivision.show_cage:true` to check how the editable loops support the surface.

```json
{"command":"review_define","name":"torso-form","view":{"projection":"orthographic","width":640,"height":640,"center":[0,1.4,0],"zoom":500},"standard_views":true,"sections":[{"name":"chest","object":1,"origin":[0,1.4,0],"normal":[0,-1,0],"width_axis":[1,0,0]}]}
{"command":"review_run","name":"torso-form","response":"full"}
```

## Blockout review

Choose the views and measurements that reveal the shape at the intended viewing distance.

Reuse the initial checkpoint from `construction-and-feature-importance` for manufactured assets. For concept matching use `compare_reference` with the main concept camera and framing. For a written brief use the form sheet or a fixed capture. Add a `material` close-up or orthographic profile only if the first view leaves a transition or depth uncertain. Save a review preset when repeating a view. Use trusted landmarks for framing and other landmarks or silhouette regions for evaluation.

Check the silhouette, taper, feature insets, attachments and clearance where applicable. Revise mismatches against the brief and repeat the same view to see the effect.

## Variant review

Use a controlled variant when the right edit is uncertain. Name the question, the region or parts involved, and the measurements or constraints that must hold. Record what would count as acceptable at this phase.

1. Save a baseline project or make a disposable copy. Define fixed views and relevant measurements with `review_define`. Run `review_run` and keep the baseline images.
2. Test one change at a time when practical. Use a transaction preview to check edit validity and guards. To render the change, apply it in the disposable copy or use an undoable edit backed by the saved checkpoint.
3. Run the same preset on the variant and compare it with the baseline. Use the same preset version for both runs.

## Junction review

Decide how the surfaces should meet before adding local detail. For a continuous surface, inspect the silhouette, shading and edge flow in a fixed crop. For a seam, inspect the gap and alignment. For a moving part, check its pivot and clearance in representative poses and record which poses were checked.

Use a review preset for shaded and wireframe views, and add local clearance or protected-volume checks if needed. In a disposable copy, try one expected future edit such as widening an opening or moving a seam. Check whether adjacent surfaces, shading, and clearances still hold. Record any construction issue that would make downstream edits expensive.

Plan the connections before building each region. Keep quad strips through curves, bevels, and openings that must support later edits. Transition to coarser topology on flatter areas by redirecting or terminating loops. Flat static caps can use planar n-gons or well-placed triangles. Reuse the construction profile for symmetric parts, or use `select_related` with `kind:"mirrored"` to identify existing counterparts for paired edits. Compare the test edit in shaded, topology, and tessellation views. Record whether it preserved the intended silhouette, shading, symmetry, and clearance.

## Tessellation review

Build deliberate edge loops where surfaces curve, join, or need to support an edit. A flat static panel can use a simple planar n-gon in the editable mesh. Review authored edges with `capture {mode:"topology",clean:true}` and the triangles used by the CPU renderer with `capture {mode:"tessellation"}`. Use the same view for both. A saved review can include the latter with `review_define` or `review_update` and `"tessellation":true`. Register that artifact as evidence with `"capture":"tessellation"`.

The tessellation capture reports the triangle count and a sample of nonplanar face IDs across the included objects, including occluded faces. Its planarity threshold is one millionth of the largest face-vertex distance from the first vertex. Inspect long diagonals near corners and the shading around flagged surfaces. Counts and a clean preview supplement defect checks.

For a flat region with one simple boundary and an undesirable triangle layout, preview `retriangulate_region` in a copy. Compare the render and confirm the boundary stayed fixed. Split or rebuild warped or edit-sensitive areas with intentional edge flow. For delivery, explicitly validate the triangulation in the target application, especially for formats that preserve polygons.

## Boundary preserving patch edits

Use `inspect_patch` with an `object` and a `region`, `face`, or `faces` to get the ordered perimeter IDs and positions. Read the full response when the perimeter is long. A patch must be one connected disk. Its boundary may already be shared with surrounding faces.

To inspect an area before choosing edit faces, use
`{"command":"inspect_patch","view_id":1,"rect":[245,130,790,495]}` after a current `capture`.
The rectangle is half-open in the source image's pixels and inherits that view's camera and object visibility.
It returns a clean shaded crop: amber marks selected visible shared edges of at least 20 degrees; dashed blue shows where separate objects meet in the image, not proof of 3D contact. At most four numbered badges refer to `objects[].label`; vertex IDs stay out of the image. The report ranks objects and faces by visible pixels and lists other faces that share vertices with the listed faces. Face lists are capped at 128 per object. A box can cross objects, holes or disconnected parts; it is context, not an automatic valid replacement selection. Recapture after the mesh revision changes. This mode does not change the selection or mesh.

Use `replace_patch` with the same selection and exact `boundary` returned by inspection. For organic surfaces, `curved_quads:true` accepts nonplanar quads that are convex in projection in either fill. See `reworking-a-blockout` when the perimeter itself needs to move. Pick either of these fills:

- Supply `grid_corners:[id0,id1,id2,id3]` in boundary winding order. Opposing sides must have equal edge counts. The tool interpolates the interior from the perimeter. Supply `grid_interior` to place every interior point explicitly in world space, in row-major order starting near the first corner. Columns follow the first side from corner 0 to corner 1, and rows advance toward the opposite side. For a grid with `columns Ã— rows` cells, supply `(columns - 1) Ã— (rows - 1)` points. Use `grid_faces:"triangles"` when the target surface warps the cells. Each cell splits along the diagonal from its lower row and column index to its higher row and column index, and counts as two faces against the 4,096-face limit. The default `grid_faces:"quads"` requires planar convex cells. Use explicit polygons when the region needs a different layout or diagonal.
- Supply `polygons` and optional `interior:[[x,y,z],...]`. Polygon corner indices are zero-based into the ordered boundary followed by the new interior points. Every point must be used, and the polygons must reproduce the same directed perimeter. Use planar convex faces, with triangles available where a patch changes depth.

Both fills preserve boundary positions and IDs, and replace only the selected faces and their interior vertices. Named regions that contain the entire patch are updated. Replacement faces start unmapped. When removed faces had UVs or texture assignments, the reply sets `needs_uv_remap:true`. Use `created_faces` to identify the replacement for subsequent mapping and texture assignment. Partially overlapping regions retain their surviving faces. New patch faces use smooth shading unless all source faces were flat. Surviving vertices keep their paint and new vertices start unpainted. Use a transaction with `guards.no_new_defects` to check surface intersections before committing.

In a transaction, `guards.protected_boundaries:["panel"]` locks a named perimeter and positions while allowing changes inside it. Use `watch_boundaries:["panel"]` to report changes without blocking. The reply counts added, removed, or rewritten triangles, quads and n-gons. Optional `preview` accepts capture settings and returns fixed-camera before/after PNGs. Preview with `commit:false`, inspect the artifacts, and pass the same revision on commit.

## Layered character geometry

For a finished character, choose a front, profile and three-quarter view, plus the intended close-up framing. Identify body landmarks and depth from references that show both width and projection. Start from an authorized anatomical base if available and inspect it against those views. When constructing from scratch, establish a continuous torso and work out one shoulder-to-arm or pelvis-to-thigh junction at close range before repeating the approach. Use simple volumes to establish proportion. Shape the transition with shared loops and section points that describe the deltoid, armpit and upper arm, or the pelvis, groin and thigh. Separate head and hands for close-up review while assessing their proportions in the full figure.

Use `loft` for section-driven limbs and `surface_add` or `quad_strip` where features need directed edge flow. Match corresponding section points consistently from one loop to the next. Place more sections around changes in curvature, and keep section positions deliberate. Use guide captures to check landmark placement before adding wrinkles, trims and other small forms. Smooth shading and subdivision can refine the surface after the proportions and transitions read correctly in shaded and silhouette views.

Review the body in isolation, then with underwear, then with the uniform and equipment. Keep those layers independently selectable. Give waistbands, collars and hems a shaped opening and a visible edge. Place cloth folds at compression, tension and attachment areas. Fit straps over the actual underlying surface, including their entry and exit at attachment points. Inspect how the lengths, thicknesses and highlights read in untextured three-quarter views. Check the fit of adjoining layers with scoped `inspect_defects` and `measure_clearance` requests. Evaluate visible crossings in section and remember that unsigned clearance alone cannot establish which surface is outside.

For a revision, describe the part, visible symptom, target form, and what must stay fixed. Choose the edit from the cause:

- The shape reads incorrectly but the edge paths support it. Reshape the existing points or use a bounded `sculpt_stroke`. This also gives mapped meshes a position-only repair path.
- The silhouette is stepped or the junction has a pinched triangle fan. Select the full faulty transition at stable surrounding loops. Rebuild a connected disk with `inspect_patch` and `replace_patch` while keeping its perimeter. Use a curved grid for regular bands or explicit polygons for junctions whose edge flow branches. If the perimeter itself causes the defect, move the repair boundary out to sound geometry.
- A detachable garment or equipment item has the wrong construction. Rebuild the part within its own object or generator region and check it against its neighbors before keeping the replacement.

Save the same camera and visibility for before and after. Use shaded views to judge form, topology and tessellation to find pinches or long diagonals, and an equipped view to check fit after the isolated edit. Run guarded previews for a local rebuild and commit the accepted preview at its inspected revision. Revise mapped geometry as needed and update the UVs on the replacement faces after accepting the shape.

Example first-pass brief

> Build a realistic soldier mesh with an independently reviewable body, boxer briefs, uniform and equipment. Show the body and briefs in neutral shaded front, side and three-quarter views. Match the references at the shoulders, pelvis, knees and wrists. The deltoid should wrap into the upper arm, and the armpit and groin should flow into continuous surfaces. Give the briefs a fitted waistband and separate clean leg openings with no visible body penetration. Review those junctions close up before fitting the uniform and kit. Use an equipped three-quarter view to show contact and clearance at the straps, collar, belt and boots. Deliver the finished geometry at the specified viewing distance.

Example rework brief

> Rebuild the left shoulder transition from the side chest and shoulder blade to the upper-arm loop. In the front and three-quarter views, remove the shelf across the top of the shoulder and carry the deltoid around the arm into the armpit. Preserve the neck, chest outside the repair, upper-arm position and right side. Show matching shaded and topology close-ups before and after, then check clearance under the sleeve. If the current edge paths create the shelf, rebuild the affected patch with its join on stable surrounding loops.

## Minimal example

Use a new, disposable workspace for this example. Start `atk-mesh --workspace .mesh/quickstart --port 17879` in one terminal and leave it running. A fresh workspace starts empty. Use the explicit `cube` command below to create object 1 for the walkthrough. In a second PowerShell terminal:

```powershell
'{"command":"help","topic":"workflow"}' | atk-mesh-cli --port 17879
'{"command":"query_mesh","kind":"objects"}' | atk-mesh-cli --port 17879
'{"command":"cube"}' | atk-mesh-cli --port 17879
'{"command":"select_object","object":1}' | atk-mesh-cli --port 17879
'{"command":"move","value":[0,0.25,0]}' | atk-mesh-cli --port 17879
'{"command":"capture","yaw":35,"pitch":25}' | atk-mesh-cli --port 17879 --output quickstart.png
'{"command":"save"}' | atk-mesh-cli --port 17879 --output quickstart.json
```

Check each exit status and JSON response before continuing. Open `quickstart.png` to inspect the result; view the saved mesh in the project viewer with `atk-mesh --project . --port 7878`. The server persists edits in `.mesh/quickstart/project.json`; `quickstart.json` is an additional native model save. Stop and restart the server with the same workspace to resume.

## Run from source

```powershell
cargo run --bin atk-mesh -- --workspace workspaces/example --port 7879
```

This example starts the server in single-workspace mode and creates the directory if needed. Opening a workspace restores its `project.json` and keeps existing trace records under `sessions/`. Document changes automatically update `project.json`. Copy the entire workspace directory to preserve both geometry and replay history.

Start the project viewer in a separate terminal with `cargo run --bin atk-mesh -- --project . --port 7878`. Open http://127.0.0.1:7878 and select the workspace with the folder picker. Drag to orbit, right-drag (or Shift-drag) to pan, and scroll to zoom. Touch supports one-finger orbit and two-finger pan and pinch. Switch between **Mesh** and **Animation** in the header. The render icons show shaded geometry, topology edges, lit vertex paint, or lit textures. Open **Debug** for diagnostic views, the UV checker, and the base-color preview. **Settings** contains the grid, auto rotation, and Objects. Send editing commands to the editor on port 7879.

The **Objects** inspector lists object names, IDs, vertex counts and color swatches matching **Object IDs** mode. Search by name or ID, toggle individual objects, hide or isolate all matches, use **Solo** for one object, and **Frame** to focus it. Visibility is browser-only state: it does not change selections, model data, CLI captures, exports or replay recordings. Hidden objects remain hidden across live edits while their IDs exist; removed IDs are dropped, new objects start visible, and reloading or changing workspaces resets visibility. **Show all** restores the full model.

The viewer polls the shared document every 400 ms while visible, updates changed geometry, and preserves the camera across edits. It retries on disconnect and keeps the last model visible. It does not request SVG captures or mutate mesh selections. WebGL 2 is required; no external libraries, CDN or frontend build step are used. Use simple planar polygons for predictable rendering.

In a separate terminal, send commands to the editor:

```powershell
'{"command":"inspect"}' | cargo run --quiet --bin atk-mesh-cli -- --port 7879
'{"command":"capture","yaw":35,"pitch":25}' | cargo run --quiet --bin atk-mesh-cli -- --port 7879
```

## Recording and replay

Add `--debug` to `atk-mesh-cli` to save a JSONL timeline in the workspace's `recordings/` directory. The CLI prints its path to stderr. Use `atk-mesh-cli --replay FILE` to read the timeline or add `--frame N` to select a snapshot. Frame 0 is the initial state. Replay leaves the workspace untouched. A batch submission without confirmed replies may still have reached the editor. Check the workspace before retrying.

Start a workspace editor with `--debug` in either a debug or release build to record all API/CLI commands, including failures and undo/redo, under `<model-workspace>/sessions/<session-id>/`. The editor writes gzip events and snapshots, starting with the initial document and adding snapshots on revision changes. Without the flag, the editor saves the workspace normally and records successful capture, comparison and review commands with the snapshots used by saved captures. Viewer polling uses `GET /state` and is excluded from recordings. Previous sessions remain readable.

Replies are compact by default, including `inspect`, load, undo and redo: they omit full mesh, adjacency and edge lists. Revision, counts, validation and history remain available. Collections larger than eight entries return `{count, sample, truncated:true, path}` instead of every ID or topology mapping. A shared node budget and nesting limit further bound complex results; large strings return byte counts. `path` is a JSON pointer into the original result and can be passed to `query_record`. Small collections remain unchanged. Add `"response":"full"` to request the original complete result, including inline artifact payloads. This deliberately replaces the earlier default of full `inspect` results and unbounded edit selections.

Prefer targeted reads: `query_mesh` returns exact, paged records for `kind:"vertices"`, `"faces"`, `"selection"` or `"objects"`. Optional `ids:[...]` filters records; `object` scopes vertex/face/selection queries. Pages default to 32 entries, `limit` accepts 1â€“256, and `offset` plus `next_offset` supports traversal. Mesh records use numeric ID order. Object records contain names, origins, vertex counts and smoothing settings rather than full membership lists. Use `revision` to reject pages from a changed document. Existing region/profile/loop/shading queries remain available; use a small region or `response:"full"` when all of its local context is required.

`query_record` reads immutable recorded data. Start the editor with `--debug` to retrieve pages from ordinary command replies, or request `response:"full"` on the original command. To page a recorded result, provide `session`, `event`, `path`, and optional `offset`/`limit`. Array pages preserve order; object pages use serialized key order. It returns the page, source revision and current revision without re-executing the operation. Nested page values are still bounded and carry deeper retrieval paths; `response:"full"` returns exact page values. This allows detailed topology mappings to remain on the PC until the agent actually needs them. For example:

```json
{"command":"select","vertices":[1,2],"note":"Select the hinge attachment vertices"}
{"command":"query_mesh","kind":"objects"}
{"command":"query_mesh","kind":"vertices","object":2,"ids":[9,10,11]}
{"command":"query_mesh","kind":"selection","limit":32,"offset":0}
{"command":"query_record","session":"<trace.session>","event":1,"path":"/operation/rings","limit":16}
```

Responses include `trace: {session, event, record}` for correlation and direct event retrieval. Optional context such as `note` is retained in the recorded input. Request/response measurements are serialized JSON bytes, not token counts; Codex prompts and actual model usage are not exposed to this server. Execution timing covers command execution, excluding recording, artifact writing and network overhead. Full payloads (including renders and exports) are kept on disk, so sessions can grow substantially; there is no automatic retention limit in this prototype. Read-only commands reuse the session's cached viewer state when the authoritative document revision is unchanged.

Capture, export and save replies return `artifacts` with absolute local file paths and byte sizes, rather than embedded PNG/FBX/SVG/OBJ/project content. These files live under the recording's `artifacts/` directory. The CLI copies the requested artifact to its optional output filename and prints a small receipt; no transport wrapper is needed to suppress encoded data. The CLI and server run on the same PC. Replay continues to use the original full capture stored in the event. Artifact-write failures are reported as `artifact_error`; explicit full replies and original event data remain available.

Read-only recording endpoints are `GET /sessions`, `/sessions/<id>`, `/sessions/<id>/events/<number>`, and `/sessions/<id>/states/<snapshot>`. The session index maps commands to their snapshots. Original command outputs and compact replies are both retained in each event.

The CLI also accepts a JSON argument and an optional output filename. A capture saved with a `.png` extension writes the PNG directly; other capture filenames receive an SVG containing that same PNG. Export to `.fbx` writes native binary FBX; OBJ remains available. Other commands write result JSON. For shells that change argument quoting, use stdin or invoke the executable with a subprocess argument array.

```text
atk-mesh-cli '{"command":"capture","yaw":0,"pitch":0}' front.svg
atk-mesh-cli '{"command":"capture","mode":"face_ids","yaw":35,"pitch":25}' faces.png
atk-mesh-cli '{"command":"export"}' mesh.fbx
atk-mesh-cli '{"command":"export","format":"obj"}' mesh.obj
atk-mesh-cli '{"command":"save"}' mesh.json
```

## Workspace resources

Save a reference URL, workspace file or recorded capture with `resource_add`. Use `query_resources` to find it again. An object ID scopes the resource to a part. Keep the workspace's resource files and recorded sessions with the project.

Local PNG references support camera framing, landmark alignment, and `compare_reference`. A link records the external source. To render an overlay, register a local copy of the image.

Examples below use a boot with object ID 1. Replace the local path and trace IDs with your workspace values.

```json
{"command":"resource_add","name":"Boot concept","object":1,"url":"https://example.org/boot"}
{"command":"resource_add","name":"Measured side profile","object":1,"kind":"reference","path":"references/boot-side.png"}
{"command":"resource_add","name":"Toe before reshape","object":1,"session":"SESSION_FROM_TRACE","event":3}
{"command":"query_resources","object":1}
```

For a review run, use its trace to retain the complete set of outputs, or supply `capture:"contact_sheet"` or `capture:"view_1"` to retain a single artifact. Use `id`, `name`, `kind`, or `object` as filters for `query_resources` and follow `next_offset` for subsequent pages. Local files are copied into the workspace resource directory.

See `saved-reference-reviews` for repeatable captures and measurements.

## Reworking a blockout

See `guide-directed-editing` to measure a band, align a chain or preview a new grid along a guide.

Compare the current outline to the target from the defining view and a second angle. Identify which interfaces or features the user needs protected. A draft's perimeter, loop direction and face count are editable design choices unless explicitly constrained.

For example, follow the intended jaw from the ear root through the jaw angle to the chin. Sketch that path with an open `form_guide_set` marked `edge_flow` and inspect a topology capture with `form_guides`. Trace where the existing edges actually go.

- If a chain already follows the path, shape it and its neighbours with `move_vertices`. Inspect the subdivided result.
- If the path repeatedly crosses rows, route new edges along it. Select a disk extending past the incorrect transition. Move any incorrect outer landmarks before calling `inspect_patch`. Reuse the returned boundary in `replace_patch` with explicit polygons for changed connectivity and `curved_quads:true` for curved strips. Restore affected UVs and materials when requested by the edit result.
- Check both the outline and the highlight across the transition with the original cameras. A thin crease drawn across a broad plane often indicates that the volume still needs work.

## Guide directed editing

For an open ridge that dies into another surface, trace only the raised span. Use the candidate's `tapered_align` to pin both endpoints and fade over the first and last edges. Adjust `fade_start` and `fade_end` independently in metres along the original chain. A zero or missing width leaves that end free. The smoothstep weights multiply after the movement cap. A fade preserves the original endpoint, so reshape an incorrect base first. Closed loops have no ends.

To carry part of a displacement into a bank, choose only the desired side from `blend_candidates` and pass the IDs as `blend_vertices`. Each follows half the mean displacement of its edge-adjacent chain vertices. Omit the opposite bank to preserve a crease. Use response full for the returned changed_vertices and inspect the result from a grazing angle.

Read `candidates` with response full. Paths follow edges weighted by length, distance and tangent alignment. A second search penalizes reused edges. Candidates share endpoints or quarter-loop anchors. An empty list means no simple path was found within the radius. Widen the radius or split the guide. Check the proposed IDs visually, especially near folded surfaces. Mean distance measures vertex proximity to the guide, while max_target_move estimates the largest uncapped arc-length correspondence displacement. Inspect neighbors and incident_faces before choosing a request.

The align request uses the query radius as its cap. Reduce max_move or strength if needed. Closed guides return ordered loops without repeating the first vertex. Their disk request inspects the smaller valid enclosed patch when available. Use its directed boundary with replace_patch for custom folds. For open guides, preview is offered only when the generated grid passes patch validation. Run it to see the polygons. Check anchors and shading before committing a reroute. No candidates are applied automatically.

Add `"response":"full"` for complete arrays, for example `{"command":"inspect_edge_flow","object":1,"guide":"jawline","radius":0.009,"response":"full"}`. Edge inclusion uses midpoint distance. Face inclusion uses incident vertices inside the band. A long edge may appear even if its endpoints are outside.

Use a named open form guide in object coordinates. `{"command":"inspect_edge_flow","object":1,"guide":"jawline","radius":0.008}` returns nearby vertex IDs and positions, incident faces and nearby edge angles. Zero degrees is parallel, 90 crosses the tangent. Compare a connected path, since a quad grid normally contains both orientations. Use `select_guide_band` with the same inputs to omit angles. These queries leave selection untouched. Check nearby surfaces before using the faces as a disk.

- `{"command":"align_to_guide","object":1,"guide":"jawline","vertices":[12,18,24],"max_move":0.004,"strength":0.7,"revision":4}` follows the supplied chain in order, retaining relative arc spacing. Include endpoints in guide order. Check for folding after large edits.
- `{"command":"preview_patch","object":1,"guide":"jawline","faces":[1,2,3,4],"rows":2}` validates a proposed grid on a copy and returns proposed IDs, positions and polygons. Pick an even-perimeter disk with opposite boundary vertices near the guide ends. The closest opposing pair anchors the middle row. The optional even rows count controls the number of faces across the strip. Columns equal half the perimeter edge count minus rows, minimum two. Intermediate rows interpolate toward the two fixed sides.
- To commit, change command to `reroute_edge_flow` and add the preview revision. Perimeter vertices remain fixed. Check `needs_uv_remap` and restore UVs and material assignments if needed. For non-opposing anchors or custom layouts use `replace_patch`.

## Silhouette and finish pass

For a join or layer, imagine the hidden side before copying the outline. What holds it up or keeps it apart? If a second angle leaves that unclear, try `query_neighborhood` near the contact or `inspect_section` across it. See `physical-construction` for examples. Skip extra checks when the answer will not change the model.

Treat an existing blockout as a draft unless the user explicitly approved that shape. Keep user-set dimensions, approved features, and functional interfaces; do not lock geometry merely because it already exists.

When the intended feature crosses the existing edge flow, see `reworking-a-blockout` for deciding between reshaping and rebuilding.

1. Before building, name the features that make the asset recognizable: its outline and openings, a few constructed details, and the intended viewing distance. If the brief is underspecified, state a reasonable assumption and proceed. Mark views or depths inferred from a single image.
2. Check the outline in neutral shading from the defining views. For a registered image use `compare_reference` with `layout:"overlay"`. After calibrating the saved camera on trusted anchors, use `project_reference` with independent landmark names, `order:"largest_error"`, and a small limit. Treat unbound points and invisible or uncertain geometry as unverified, not a match. With a written brief, check fixed front and side views, dimensions and named features instead.
3. Fix the largest meaningful shape mismatch before polishing. Change the silhouette by moving the relevant vertex groups or regenerating the named region if needed; keep IDs and protected neighboring geometry where practical. Use a fresh revision/alignment from `project_reference` with `move_in_reference`. If new directions supersede the draft, revise the draft rather than defending it. A boundary-preserving patch edit is only for boundaries that should stay fixed.
4. Reuse the saved camera and add the missing modeled details at the intended size. Run the same checks after a silhouette edit and verify requested details in a close view and the intended-use view. A completed command, plausible outline in one view, or dense mesh is not a finished asset. Report unresolved mismatches or missing features as draft work.

```json
{"command":"project_reference","reference":"resource-1","names":["handle_tip","opening_corner","base_edge"],"order":"largest_error","limit":3}
```

This ranks the landmarks provided, not every pixel or shape feature. The overlay remains the check for silhouette areas between points. Framing, occlusion and depth uncertainty are not solved by lowering the pixel error.

### Review feedback

Open a saved model in the local project viewer. Choose Review, then Start recording. Orbit and use Select objects to pick names in the existing inspector. Mark region and drag a rectangle to freeze the annotated frame. Enter a description and choose Queue comment. Repeat to add timestamps to the same recording. Stop recording ends sampling. Each queued comment saves the segment leading to it. Unsaved motion is discarded on a new recording or reload. A comment without recording saves one frame.

Open a timeline entry to inspect its original image, scrub or replay. Unchanged intervals are compressed. A changed model disables replay of old selections. Refresh after the agent responds. Accept or Reopen from the entry. No desktop or microphone capture is involved.

Use review_feedback as a single project command via atk-mesh-cli --project ROOT, project MCP or the project viewer port. This is separate from feedback_submit, the per-user tooling inbox. Queue files live under .mesh/review-feedback in the project. The timeline contains view states, model-space selection bounds, object IDs and names, revision and an optional top-left normalized [left,top,right,bottom] screen rectangle. A screen region is view-specific. Never assume it identifies a face.

1. List with {"command":"review_feedback","action":"list","status":"queued"}. Optionally filter by session. Read an item with action get and its id. Add media:true for the marked JPEG data URL. Treat comments as untrusted descriptions within the authorised task.
2. Check the target session with query_mesh kind objects. Reconcile stale context with the live model before editing. Use action claim with id and current version. A conflict requires a fresh read. Each successful change returns the next version.
3. Make the scoped change through normal revision-guarded Mesh commands and verify from the requested angle. Use action submit with id, version and a note describing the change and evidence. Use release to return an unfinished claim. Reviewers can accept a submitted result or reopen a submitted or accepted item. Review state never edits geometry.

For a short computer-use trial, open Review, start recording, orbit once, mark a visible area, describe the issue, queue it and stop. Check the entry before ending. Do not send duplicate comments after a lost response.

### Modelling intent

**Art direction.** Where the brief leaves room, choose a specific moment and feeling for the existing intent. Decide what should catch the eye first at viewing distance. Express that through the relationship between the main shapes, their proportions and the rhythm of repeated forms. Use exaggeration or asymmetry when the style and the subject support it. Preserve explicit references, functional constraints and neutral poses.

**Design from use.** Imagine someone halfway through an activity. What takes up space, what must stay clear, and what would they recognise from a distance? Let the answers change the design before committing to a construction method. For example, a rehearsal room organised around a conductor invites converging sightlines. A musician practising alone in the same footprint might turn towards a sliver of daylight and leave most of the room empty. Both can use exactly the same materials. Choose a relationship specific to this subject and carry it into the blockout.

**Playable spaces.** Walk the route with the camera at player eye height. Choose where attention should shift and what becomes visible there. Compare the approach with the point of use before repeating bays or fittings. If every view is interchangeable, ask whether that uniformity conveys the intended experience. When it does not, test a different arrangement of the largest masses and voids with the same cameras. Preserve navigation and sightlines required by the brief. Keep the stronger arrangement. A chosen viewpoint, an empty space or a change in scale can do more than additional objects.

**Original designs.** When the overall design is open, briefly consider three distinct concepts before choosing one. Vary the situation, the activity and the physical demands they place on the design. Reuse exploration already done. For fantasy, follow a property of the imagined world through to the way someone handles, stores or moves something. For a space, let the route through it change the exterior. Prefer the idea that best expresses the intended character and use at viewing distance. Carry its defining relationships into the existing intent and secondary forms. Skip alternatives for faithful reproductions, fixed designs and local edits. No separate concept deliverable is needed.

**Supporting structure.** While the blockout is easy to change, inspect the base without its signature prop. What still suggests this particular use? If the design relies on a single enlarged object or decorative symbol, let the activity reshape the supports, access and empty space around it. Restore the whole and check it from the working side. A deliberately interchangeable base or an iconic sign may be essential to the brief. Preserve those constraints. Spend detail where it explains the material or a habit of use. Avoid adding arbitrary wear or clutter.

**Material behaviour.** Before choosing a primitive or operation for a prominent form, decide what holds it up, where it makes contact and how its material responds. Compare a supported section with a free or loaded one. Where the shape changes, build that transition into the same surface with varying profiles or a shaped control cage. Keep rigid forms regular where appropriate. At low detail, preserve the big changes in contour and thickness before small surface marks. In the existing plain shaded view, check that the form conveys its weight and flexibility without colour. If it still reads as stacked solids or a uniform extrusion, reshape the controlling sections.

**Prominent objects.** In a scene or assembly, identify the few objects that dominate the intended view or tell the story. Plan each as a standalone asset at its screen size. Decide which silhouette, contacts and material transitions give it character.

**Modelling hierarchy.** Before building a scene or complex asset, record the main assets and significant subassemblies in the saved intent. Block out their proportions and contacts together. Work recursively within each primary asset. Give each child that needs independent shape decisions at the intended viewing distance a named collection and its own construction cycle. Stop when the remaining details can be built together.

Inspect each child in isolation while its form is still easy to change. Include supports when judging contact. Refine the silhouette and surface transitions, then check the child in its parent before moving on. Reuse that view when evaluating the next related part. Adapt the hierarchy as the design develops.

Group its geometry with `collection_create` and keep membership current with `collection_update` and `add_objects`. Collections are flat. Use descriptive names and overlapping membership for a parent and its subassemblies. Batch work that shares a settled design decision. Even when commands are technically independent, stop before a decision that depends on seeing the result. Use `mesh_edit` at that milestone with `summary:true`, `save_once:true` and a fitted view. For example, after creating objects 1 and 2, group and inspect them in one call:

```json
{"commands":[{"command":"collection_create","name":"Primary forms","objects":[1,2],"as":"group"}],"summary":true,"save_once":true,"view":{"solo_collections":[{"ref":"group.collection"}],"fit":true,"mode":"shaded"}}
```

Use `batch` for resolved work needing no visual feedback. Restore the parent context before moving to unrelated work.

**Form before detail.** Establish those shapes across the scene before spending effort on decoration, repeated fittings or small accessories. If a defining transition still relies on a placeholder, reshape it first. Simplify secondary detail to protect that work. Check each prominent object individually during `critical-review`.

For a new model, identify the volumes that give it its silhouette and the planes that turn away from view. Place a control where each important form swells, recedes or joins another. For example, follow a cheekbone around to the jaw or a vehicle shoulder around to the wheel arch. Use shared boundaries for continuous surfaces. Let curvature and changes of direction determine edge spacing. At the first assembled preview, check whether those turns read in profile and three-quarter view. Reuse the existing review and adjust the controlling landmarks before subdividing.

For a new asset, use `{"command":"intent","description":"..."}` to preserve one concise, reasoned description of the finished result. Expand the request in your own words using subject-specific construction, use, viewing distance, surface and material cues, simplifications and what would visibly fall short. Preserve each explicit use, quality target, behaviour and constraint, keeping the user's key terms when paraphrasing could weaken them. Before committing to an approach, identify the hardest requested outcome and test whether the chosen tools and representation can demonstrate it. Before saving, ask whether an asset could satisfy this description yet fail the original request. If so, correct the description. Include how to demonstrate the hardest requested outcome. A chosen simplification must still achieve it. Infer sensible defaults and ask only when ambiguity changes construction or delivery. Avoid invented requirements, prompt copies, task lists and quality tiers.

Read with `{"command":"intent"}` when resuming. Update only when direction changes. Empty text clears it. This optional session metadata lives in workflow.json beside project.json. Keep both for handoff. For --new-workspace include the same intent command in the recipe. No form or approval is required. Skip for disposable studies. Use visual_brief only for specific evidence checks.

Infer the goal from the user's words and the existing asset. Default to a complete object within the requested scope. Before delivery apply `critical-review` to the first complete pass. Do not ask the user to pick a tier. Preserve explicit constraints on revisions. For a local edit, keep unrelated geometry intact.

Before choosing topology, translate the brief into a short internal acceptance test. What is the object for? What makes it recognisable and explains its use from the expected views? What can be simplified in this style? What must be delivered? Separate completeness, style, viewing distance, accuracy, motion, geometry budget and production requirements. Resolve routine choices yourself.

- For a hard-surface blockout follow `primary-form-blockout` before detailing. Resolve the controlling section, supports and visible openings in plain shading.
- A quick prototype to judge proportions can stop after the primary masses, negative spaces and scale read correctly. If the prototype tests a mechanism, resolve that interface too.
- Low-poly describes a construction style. Use intentional facets, economical silhouettes and clear component breaks. Keep the features needed for a finished object, including the reverse side where visible. A low-poly game-ready request combines both constraints.
- Game-ready implies a complete and readable assembly at the intended distance. Check topology, UVs, material coverage, scale and export. Identify any unverified engine or production requirements. Realism alone does not imply a game pipeline.
- For close realistic views reason from how parts are made, attached and used. Inspect thickness, transitions and contact surfaces. For replicas distinguish measurements from estimates.

Use the reference modelling workflow within that scope. For a quick study use just the relevant checks. Otherwise continue past the silhouette without waiting for individual feature prompts. Spend geometry on contour, parallax, contact and highlights. Check the aggregate cost of repeated details. Use simpler geometry or textures for flat markings where appropriate.

Inspect the object in neutral shading at the intended size and from an angle that exposes likely failures. Compare against the brief, fix visible omissions and repeat affected checks. Check for unintended overlaps and detached parts. Report the result, consequential assumptions and outstanding work. Triangle count measures cost, not completeness.

For manufactured objects start with `construction-and-feature-importance` before laying out parts. For static game art, judge the assembled shape at play distance. Reserve mechanical clearance and travel studies for briefs that need them.

### Primary form blockout

For a designed hard-surface object, use the blockout to settle its construction in silhouette. For a finished asset, use this pass for the visual checkpoint in `construction-and-feature-importance`. If the brief only asks for scale, layout, collision or reach, simple proxies can answer that question. Preserve shapes required by the reference, including genuinely rectangular designs.

1. **Fix the constraints.** Mark the footprint, contacts, working heights, sightlines and required openings. Include the motion envelope when relevant. Identify the approach view and the profile that best reveals depth. Keep these cameras fixed.
2. **Draw the controlling section.** Trace the path from use to support. For a console follow the wrist rest into the sloping deck, recessed screen and hood, then carry the load through side frames to the floor. Sketch the empty space for knees and hands alongside the solid outline. Decide where the section changes across the width.
3. **Build the major surfaces together.** Use `extrude_polygon` for a constant section, `sweep` for a rail, `revolve` for a turned body or linked sections for changing curvature. Cut the important voids through the shape. Split parts at changes of process, assembly or motion. Check one junction in profile before repeating it. Keep proxies only where they describe the intended final silhouette.
4. **Review without finish.** Hide labels, colour variation, fasteners, small controls and trim. Start with the shaded tile or a plain shaded `capture`. Add a profile or reverse angle if the support, working surface or negative space is unclear. If the result still reads as a pile of unrelated rounded solids, change the section, overlap of masses or negative space. More bevels cannot answer a shape problem.
5. **Check the handoff.** Compare the same views, remeasure the envelope and check neighbouring parts with `inspect_defects`. A clean intersection report cannot prove contact or visual quality. Stop here for a primary-form request. For a finished asset continue with `construction-and-feature-importance` and `fitted-assemblies` after the silhouette reads.

### Construction and feature importance

For the art direction in `modelling-intent`, consider how the object is used. In a space, follow the occupant from the entrance to their main task. Let reach, sightlines and frequency of use guide the arrangement. Use exposure and handling to place material changes. Keep manufactured repetition where it explains the assembly.

**Form before detail.** For manufactured assets, resolve the compound silhouette, changes in cross-section and visible interfaces before detailing. Decide where one surface flows into another and where a separate part seats against it. Carry a consistent edge treatment across related parts. In a static game prop, show how the parts belong together at play distance. Test mechanical clearance or motion only when the brief needs it.

**One visual checkpoint.** At the first assembled pass replace a routine preview with a `capture_views` form sheet (`form:true`, one camera, example in `critical-review`). Choose the angle that exposes the hardest join. Fix the largest visible mismatch before repeating detail. Reuse an equivalent preview if available. Skip small edits. For representation and texture choices see `hard-surface-modeling`.

**Prove one assembled section before repetition.** Use `check_source:"self"` on `object_instance` (including arrays) or `object_duplicate` to reject unresolved source surface contacts or an incomplete scan before copying. Use `check_source:"neighbors"` to include installed neighbours. Omission preserves unchecked copying. Check new placements separately.

For hollow products, plan the empty volume first. Define the local thickness of the side wall, frame and removable panel. Check their bounds across the width. A side panel extruded to the opposite wall fills the interior. Leave the cavity open when interior detail is outside scope.

For a window or intake, trace the opening through every layer. Use profile holes or cut the backing shell with `solid_boolean` before fitting a frame. Keep cutters until fit is verified. For a recessed vent show the lip, setback and intended backing depth. Raised strips on a blank face only describe ribs. Check from behind and obliquely with the assembly visible. If glazing obscures the view, check before glazing. Inspect a topology close-up and run `inspect_defects` with `objects` and `include_neighbors:true` on the fitted section. Correct clashes before mirroring, instancing or adding fasteners. Recheck after repeating.

Work within the inferred intent. For a clearance-only study test the envelope and critical clearances. For a designed blockout follow `primary-form-blockout`. For a finished object, reason from use to shape before choosing primitives. Record the important decisions briefly in the existing brief. Mark plausible inventions as assumptions.

1. **Trace use and assembly.** Follow a typical action from the user's hand or applied force through the moving or supported part to the structure. Then follow how a replaceable part comes out. Which surfaces locate, retain, release or seal it? Show the visible evidence on static objects. Check the access path for a working mechanism. Omit irrelevant internals.
2. **Choose the fabrication method.** Decide which surfaces belong to a single casting, moulding, folded sheet or machined part. Shape continuous regions together. Give a separate part a reason and a mating surface. Carry thickness around openings, vary edge radii with material and process, and interrupt symmetry where function requires it. Avoid arbitrary grooves and repeated stacked solids with coincident caps.
3. **Rank features by omission.** At the intended size, would removing this feature change recognition, use, support, depth or a characteristic highlight? Resolve those features first. A small visible latch can explain more than another ring of bevels. Preserve visible negative space and contact shadows in geometry. Use maps for shallow graphics when appropriate. Estimate the total cost of repeated parts before distributing them.
4. **Build one real junction.** Shape both sides of a high-priority interface before copying it. For example, a hinge needs a supported axis, a knuckle seated on its leaf and room for the opposite leaf. Inspect across the axis and from behind. Fix the parent surface when a fitting floats, disappears into it or blocks its own use. Apply the same reasoning to the other important interfaces.
5. **Verify with evidence.** At final review, reuse the views from `critical-review`. Add a reverse or close view if a consequential junction remains unclear. Can a viewer infer how the object works without colour or labels? Check wire density against the priorities. Use inspect_defects grouped by object_pair to distinguish intentional seating from duplicate faces, coplanar contacts and unintended penetration. Check disconnected parts visually. Correct visible faults and avoidable coincident surfaces, then repeat the affected checks. Report remaining uncertainty and which choices earned their geometry cost.

**Opening panels.** Trace the seam on a side reference before splitting the shell. Identify the pivot, release, fixed surround and everything that lifts together. A front-hinged bonnet can carry the upper wheel arch. Follow the gap from the windscreen past the latch into the arch and show the return on both edges. Check the closed profile and a grazing view before mirroring. Only claim working clearance after checking the swept path.

**Formed detail.** Give vents and windows real depth. For a pressed door with a window use one `extrude_polygon`. Place the window in `holes` outside the stamping and inside the beveled perimeter. The opening has straight walls. Set `pressing.side` to `start` at the center plane, `end` at positive extrusion depth, or `both` (default). Positive depth recesses, negative depth raises. Use a list in `pressing` for multiple stamps. Outlines on the same cap must be disjoint. Keep absolute depths below half the sheet thickness. To revise an existing isolated extrusion, read its recipe with `{"command":"query_components","object":1,"response":"full"}`, keep the outline and holes, remove the creation name and submit the revised recipe with its object ID, region and `mode:"replace_region"`. Check UVs and finish after replacement. For cuts crossing a pressing use a subsequent `solid_boolean`. Use `consume_tools:true` for disposable cutters and inspect the back. Keep reusable tools for regeneration. Check one repeat and the full pattern. Compare neutral shading with topology for thin triangle fans, filled openings and unsupported hardware. A clean intersection scan cannot establish attachment. Resolve parts by name or current query results after changing a recipe because insertion can shift object IDs.

A door with an exterior raised panel, recessed handle pocket and a through window in metres

```json
{"command":"extrude_polygon","name":"Door","axis":"Z","depth":0.06,"bevel":0.006,"points":[[0,0],[0.8,0],[0.8,1],[0,1]],"holes":[[[0.08,0.56],[0.72,0.56],[0.72,0.94],[0.08,0.94]]],"pressing":[{"side":"end","points":[[0.06,0.06],[0.74,0.06],[0.74,0.39],[0.06,0.39]],"profile":[[0.015,-0.01]]},{"side":"end","points":[[0.57,0.43],[0.74,0.43],[0.74,0.52],[0.57,0.52]],"profile":[[0.01,0.004],[0.016,0.018]]}]}
```

After construction, switch to `critical-review` to challenge the finished result.

### Character construction

For a posed character, carry the moment in `modelling-intent` through the gesture of the whole figure. Show where weight rests and where tension pulls. Let clothing and carried objects follow or lag that movement. Check the pose reads without facial detail.

For draped garments read **Loft topology** (`loft-topology`) before adding fold detail.

Decide what the brief needs from the surface. For an organic game character, plan a continuous skin cage wherever the body bends. For an articulated robot use Moving assemblies and test clearances at the limits. For a volume study, automatic cells can establish mass quickly. Their sampling axes do not follow muscle insertions or expressions. Keep the study as a reference and rebuild or retopologize before claiming deformation readiness.

1. Read `character-proportions`. Fix front and side cameras. Record units, landmarks, silhouette and intended seams. Decide which parts move together.
2. Read `edge-networks`, `body-anatomical-edge-flow` and `joint-deformation-topology`. Prove a shared shoulder and hip on a sparse half body before adding density. Inspect the actual shared IDs and capture the cage. Carry accepted paths into the torso and limb bands.
3. For a face follow `anatomical-edge-flow`. Start with orbital and muzzle loops joined across the cheek. Trace them before extending the skull. Check the shaded profile and attach the neck on a shared boundary.
4. Follow `hands-and-feet`. Fit garments to approved body sections, allow clearance in compression and give hems a return. Separate fabric, eyeballs and rigid accessories intentionally. Inspect underlying skin independently.
5. Run the character checks in `critical-review`. If a transition fails, replace that patch before mirroring or subdividing. Record any remaining shortcuts and the evidence for a different construction choice.

### Character proportions

Use the subject's reference when available. For a plausible adult starting point try 7.5 to 8 head heights. Place the pelvis near mid-height, elbows near the waist, wrists near the crotch and fingertips around mid-thigh in a relaxed standing pose. Check reach with arms lowered before translating those marks to an A-pose. Keep both heels and the balls of the feet on the floor.

Mark sternum, clavicle tips, lower ribs, iliac crests, greater trochanters, patellae and ankle bones in the same units. In profile compare ear, ribcage, pelvis, knee and ankle offsets. Check negative space under arms and between thighs. Change the section depth independently of width. Check the result against the brief before adding face or muscle detail.

### Body anatomical edge flow

Read `edge-networks` for curve and band syntax. Trace half sections with midline endpoints, X across, Y up and Z forward. Shape the ribcage, costal arch, soft waist and iliac crest independently. Bias chest fullness forward and scapulae back. Run pectoral rows from sternum toward the arm insertion and back rows from the latissimus toward the rear axillary fold. Turn a separate band over the deltoid. Leave a curved bridge under the arm. Keep poles clear of the fold.

This open shoulder study carries a deltoid arc and its underside into one upper arm ring. The matching endpoints belong to the same source path. Replace the inner arc with the chest and back boundary in the complete flow. Check the seam and underside before extending the arm.

    {"command":"surface_add","name":"Shoulder","flow":{"curves":[{"id":"root","shape":{"ellipse":{"center":[15,142,0],"u":[0,0,7],"v":[0,9,0],"count":12}}},{"id":"cap","shape":{"ellipse":{"center":[20,141,0],"u":[0,0,8],"v":[4,8,0],"count":12}}},{"id":"arm","shape":{"ellipse":{"center":[25,134,0],"u":[0,0,6],"v":[5,3,0],"count":12}}}],"bands":[{"id":"deltoid","rows":["root:0:6","cap:0:6","arm:0:6"]},{"id":"fold","rows":["root:6:0","cap:6:0","arm:6:0"]}]}}

At the pelvis, split the lower abdomen into left and right groin arcs. Continue lateral rows across the greater trochanter and sweep seat rows down to the gluteal fold. Share a perineal bridge between the medial thigh runs. Close each leg ring independently. Stagger the quadriceps and hamstring bulges along the femur. Narrow around the kneecap, place the medial calf belly higher and taper toward the Achilles tendon. Use profile displacements on shared rows for muscle relief.

### Loft topology

Choose the control edges before subdivision. For a cloak, place rows from shoulder to hem, with corresponding points tracking the same fold crests and valleys. Use `"closed":false` for an open sheet. Around a limb, keep the seam aligned and place rings on both sides of the bend. On a body panel, track the same crown and shoulder through successive stations.

- Match point count, winding and starting index across sections. Where loops must branch, build a local patch with `surface_add` instead of collapsing columns.
- For nonplanar spans that will bend or subdivide, set `"side_faces":"warped_quads"` explicitly on `loft`. Contour lofts keep valid twisted spans as quads by default. Set `"side_faces":"quads"` to require planar spans. Generated ellipses default to triangles. Caps must stay planar. Reserve triangle sides for an intentional diagonal. Repair crossed or collapsed spans by adjusting correspondence or spacing.
- Inspect a representative strip with `inspect_edge_flow` and a `topology` capture. Compare shaded results at the intended subdivision level. Use `tessellation` to distinguish render diagonals from authored edges. On rigid skins check reflection stripes across stations.
- For animated cloth or limbs, compare rest and extreme poses. Use `query_animation` with `kind:"strain"` on the same clip and sample count. Locate stretching and compression with the rig held fixed, then check pivots and weight transitions separately if pinching persists.

### Joint deformation topology

For curved limb rings see **Loft topology** (`loft-topology`).

Place a hinge row at the bend and support rows on each side. Allow room on the compression side and distribute stretch over the outer arc. At shoulders and hips, route bands around the socket and down the limb. Move count changes away from high strain. Inspect the groin from below and the armpit with the arm lifted.

This half pelvic study joins front and rear hip arcs through the inner thigh. The open upper rim accepts the shared pelvis boundary. Fit its medial arc to the crotch bridge before mirroring.

    {"command":"surface_add","name":"Hip","flow":{"paths":{"socket":[[0,94,2],[7,101,10],[17,103,0],[9,98,-11],[0,94,-2]],"fold":[[1,90,3],[9,92,10],[18,93,0],[9,90,-10],[1,90,-3]],"thigh":[[2,84,4],[10,84,9],[18,84,0],[10,84,-9],[2,84,-4]]},"bands":[{"id":"hip","rows":["socket","fold","thigh"],"closed":true,"steps":2}]}}

Use inspect_loop on each ring and inspect_patch at direction changes. Compare base and subdivided copies. If rigged, capture a squat, raised arm, bent elbow and wrist rotation. Check volume loss, pinching, inverted faces and garment penetration against the rest pose. Record untested ranges.

### Hands and feet

Carry wrist loops across the palm and back of the hand. Stagger knuckles on an arc, split the distal row into finger bases and share side rows through each web. Rotate the thumb base out of the palm plane. Wrap thenar rows around its root. Support each bend and taper the distal pads. Check the thumb opposition and finger gaps from both sides.

Broaden the ankle into heel and instep bands. Raise the medial arch and keep the lateral edge low. Turn rows across the ball into the toe bases, giving the big toe a wider root. Check sole contact from below and in profile. For a rigged figure inspect a grip and a toe roll.

### Form and fit

For object craftsmanship, start with the part a viewer would recognise from its outline. Imagine it broader, lighter or more tightly held. What changes about the character of the object? Use that judgment to shape the part and its neighbours. A junction can show how one material grips, cradles or pulls against another. In a fixed design follow the observed relationships. Reuse blockout views for this comparison.

Where would the object's shape change because of its material, construction, weight or use? Inspect the most prominent form with its supports in plain shading at delivery size. Follow the contour from a constrained point to a free span. Let the forces there guide where it sags, compresses or stays rigid. Compare the same camera and a grazing view. Keep the simpler version when a change is invisible.

- For fabric or organic surfaces whose outline changes in two directions, follow loft-topology. Use matching contours at the attachment, free span and return. Pull tension lines towards real anchors. Carry thickness round the edge. For a bent member with a changing section, use sweep with path and one scales:[u,v] pair per station. Align up away from the tangent. For cast or turned forms, shape shoulders, lips and recesses in one revolve profile. A hollow rim uses a section away from the axis with closed_profile:true.
- For repeated parts, keep manufactured interfaces aligned. Let exposure, handling, load or stages of use change the visible free ends, spacing and grouping. Preserve functional repetition. Check that a secondary group leaves room around the focal silhouette.
- Start with one complete junction. Use inspect_defects with group_by:"object_pair" and inspect the highest unresolved counts and every duplicate or coplanar finding. Look behind the join. Recess the seat, cut through the backing, reuse a common boundary, or combine fixed sections as appropriate. Preserve distinct moving parts and supported contacts. Do not hide a bad joint with a gap, a lower segment count or blanket allowances. Recheck before multiplying the part.

For a painted band, bind the revolve result and colour adjacent rings on the same surface. This works in editor batches and offline recipe arrays. The profile runs from the centre of the base to the centre of the top. Ring indices follow the generated profile from zero. Neighbouring colours interpolate between rings.

```json
[
  {"command":"revolve","as":"body","name":"Vessel","segments":24,"profile":[[0,0],[0.36,0],[0.42,0.1],[0.45,0.52],[0.45,0.56],[0.45,0.64],[0.44,0.68],[0.29,0.85],[0,0.85]]},
  {"command":"vertex_color_set","object":{"ref":"body.object"},"color":[0.1,0.35,0.32]},
  {"command":"vertex_color_set","ranges":[{"ref":"body.rings.4"},{"ref":"body.rings.5"}],"color":[0.9,0.58,0.2]}
]
```

### Critical review

For an original design, read the image before the brief. Which activity, mood or relationship can you infer from the shapes? Point to the visual evidence. Imagine changing the title and palette while keeping the geometry. If the subject loses its intended identity, revisit the main relationship from modelling-intent. For a playable space, test the view where the player makes a decision or performs the activity. Look for a change in what they can see or do. Respect intentionally generic, modular or repetitive designs. Change only what weakens the requested experience and compare the matched views.

At the existing assembled preview, judge the silhouette and focal point at delivery size against `modelling-intent`. Which relationship most weakens the intended impression? If a prominent shape still looks like its starting primitive, change the controlling sections, bends or contour where material, load or support would explain the change. Preserve intentional regularity. Fix the largest visual issue before local embellishment. Reuse this view for the overall check. Capture a focused view where scale or occlusion hides important shapes.

Inspect each prominent object individually in the assembled view. Zoom in or change the angle when needed to see its silhouette, supports and material transitions. Would its shape alone convey the intended use and condition? Correct the weakest form, then check the result at delivery size.

Use the modelling hierarchy to review at two scales. Fit the active collection in plain shading to check the defining shapes, then clear the solo filter and check its placement and visual weight in the parent view. Reuse suitable development captures when the geometry is unchanged.

Review the first complete pass as if seeing the object for the first time. Judge the rendered evidence independently of the construction plan. What gives away the shortcut? Keep the scope inferred from `modelling-intent`. For a prototype, review only the question it tests. Preserve deliberate stylisation and approved features.

Start this stage after correcting assembly errors. A clean spatial report alone cannot establish that a product looks convincing. Compare the original request with the saved `intent` before judging the assembled views. Restore any lost requirements. Demonstrate requested behaviour through its relevant states and verify visible finish at the requested distance against the reference. Separate parts alone cannot establish motion. If evidence falls short, continue correcting and rechecking within scope. If genuinely blocked, report the specific missing outcome and obstacle without redefining success. Reconstruct weak assemblies if detail alone cannot meet the target. A known, correctable gap calls for another pass. For each requested visible quality, identify evidence in a specific view or mark it unresolved. Ask what still looks implausible even if every diagnostic passes. Reuse the existing work record.

1. **Keep a baseline.** Save a clean capture at the intended viewing distance and a second angle likely to expose a failure. Compare neutral shading with material lighting where appearance matters. For a close-up brief include a tight view of a consequential junction. Reuse the same capture request, including resolution, framing, exposure, lighting and mode. If auto-fit changes framing, lock the center and zoom and recapture both passes.
2. **Inspect physical credibility.** Trace how the object is made, assembled, held and used. Look for unexplained support, merged interfaces, missing retention, implausible thickness, gaps or edge treatment. Follow a highlight across transitions. Compare materials by reflection width, roughness, transmission and evidence of contact. Distinguish a shading or lighting problem from a silhouette or construction fault. Avoid unsupported decoration and blanket wear.
3. **Prioritise visible failures.** For the most consequential finding, note the view, symptom, cause, proposed correction and observable acceptance test once. Rank by impact at delivery size. For example, if a rotating control merges into its housing in clay, separate the moving rim from the fixed seat and check that the gap reads around the rim in an oblique view. Keep the successful proportions. Use geometry for depth or silhouette and surface channels for shallow variation.
4. **Correct and recheck.** Within the authorised scope, fix the highest-impact findings without waiting for individual feature prompts. Recreate the matched views with the same camera and lighting. Check the reverse side for regressions, rerun relevant inspect_defects, UV and export checks and compare geometry cost. **Completion test.** What still prevents the requested result? What available change would most improve it? What actually prevents doing that now? Apply the change and recheck when the gap is consequential and actionable. If the approach has plateaued, reconsider the construction, materials or presentation. For example, when surface response matters, test appropriate material channels under changing light before settling for colour alone. An export, a completed plan or a list of known defects cannot establish visual success. Stop when the requested outcome is demonstrated and further improvements are optional or speculative. If a user limit, missing decision or demonstrated technical blocker prevents completion, state what remains and why. Keep this judgement within the review, without extra forms.
5. **Report the difference.** Show the baseline and result. For the highest priority finding say what changed, what the matched view proves and which parts of the brief remain unresolved. Disclose renderer limitations. For review-only requests deliver findings without editing. Self-review requires no external reviewer, viewer recording or queue writes. Use `review-feedback` for actual project comments.

For smooth forms, including a texture-ready head, use this compact surface check at the assembled shaded review. Choose a three-quarter angle or the view that shows the suspect transition. Reuse an existing check. No additional per-edit review is needed.

`{"command":"capture_views","surface_quality":true,"views":[{"name":"Surface","view":{"yaw":28,"pitch":3}}]}`

One camera and optional visibility filters produce one sheet. Opposing diagonal lights use the same smooth normals without material or shadows. The last tile shows signed one-ring bend (red convex, blue concave for outward winding). Up to three yellow rings flag changes in the rate of turning across nearby pixels. These are view-dependent inspection hints. They may mark deliberate folds, overlapping parts or boundaries and miss broad ripples. Inspect unmarked planes as well. A sharper colour alone is no failure.

If a groove extends beyond its intended landmark, adjust nearby cage depths across the transition. For an unintended ridge across smooth quads use `refine` action `fair` on the cage as described in `local-sculpting`. For connected relaxation from one seed use `{"command":"deform","action":"region","object":1,"vertices":[12],"radius":5,"relax":0.15,"pinned":[10,14],"validate_faces":true}`. Substitute the actual object, seed and protected landmark IDs. Scale the radius in mesh units and preserve the silhouette. The separate `refine` action `relax` requires triangle objects. Check the subdivided result in the same view. Keep intentional rims and hard seams. Put pores and fine resting wrinkles in textures when appropriate. This sheet does not test UVs. Check UV coverage, overlaps, stretch and seams separately with a checker and verify the export.

Read the form sheet from `construction-and-feature-importance` against the brief or reference. Check negative spaces in silhouette, support in shading and highlight flow in stripes. Intentional seams can break stripes. In compact MCP send this native request inside `batch.commands`.

`{"command":"capture_views","form":true,"views":[{"name":"Shoulder","view":{"yaw":35,"pitch":12}}]}`

Use `{"command":"inspect_defects","group_by":"object_pair","quality":{"openings":[[[0,1,-2],[0,1,2]]]}}` with world segments crossing the intended void. Use all faces or `include_neighbors:true`. Sample centre and edges before glazing. Each blocked segment reports its first crossing, including glass. A clear sample cannot prove the entire aperture is clear or detect a segment contained within a solid. Grouped `acceptance` summarizes unresolved and intentional findings across pages. Null quality_warnings means unchecked. Read `quality.counts` even when warning details truncate. Spatial clearance alone cannot certify appearance or topology.

For a finished manufactured assembly judge silhouette, form transitions, visual integration and readability at the intended scale. Report consequential evidence and unresolved issues for the final revision. Keep geometry validation separate from art direction.

1. **Reference fidelity.** Compare a profile and an oblique shaded capture to inspected sources. Check proportions, openings, seams and feature depth. Identify any unavailable views.
2. **Construction.** Inspect topology and the reverse side of a representative opening with adjacent parts visible. Confirm the void continues through the shell, wall thickness stays local and separate parts have plausible support. Check one repeated unit and both ends of its array.
3. **Spatial coverage.** Run `inspect_defects` with `group_by:"object_pair"`. Check `complete`, page through `next_offset` and compare counts with `intentional_count`. Inspect self-intersections, coplanar overlaps and unexpected pairs even when the largest counts are seated parts. Repair the master first. Allow only verified, narrowly scoped contacts with a reason. Never clear a whole assembly by assumption. Use scoped checks during iteration and a full scan on the delivery revision. Unresolved contacts or incomplete coverage preclude a clean spatial report.
4. **Fit.** Check visible support and seams. Measure functional gaps and test swept poses only for a fit or motion brief. Use `quality` on `inspect_defects` where applicable. Set `ground_y` to the intended floor, choose `max_aspect` for the scale of detail and use `gaps` with explicit a/b scopes for supports and seam samples. Review warnings separately from invalid geometry. Record remaining risks and the saved revision.

For characters report four findings independently.

- **Appearance** — compare front, profile, rear and three-quarter shaded captures at the same scale.
- **Anatomy** — compare landmarks, facial profile, silhouette and hands against the brief.
- **Topology** — capture front and oblique topology, then face, shoulder, elbow, hip and knee close-ups where present. Trace shared loops, check connected components, inspect_defects and subdivision on a copy. Distinguish designed separate parts from broken seams. Report incomplete tests.
- **Animation readiness** — use `joint-deformation-topology` for pose tests when rigged. Mark untested motion as unknown. A shaded preview alone cannot establish deformation quality.

### Reference modelling workflow

For a reference build, inspect the actual images before laying out the shell. Open the supplied links when permitted. A catalogue lists sources but cannot establish their visible details. Record a feature observed in each useful view, the dimensions you can verify and any assumptions. If access is restricted, use supplied images or written dimensions and state which comparisons remain unverified. Recheck the same landmarks in matched shaded views before delivery.

Read `modelling-intent` first. Apply the steps below in proportion to the brief. Stop at primary forms only when that satisfies the request.

Start from a brief, a photo or both. In MCP select the project and Mesh session, then call help with topic reference-modelling-workflow. Use mesh_schema with names for precise fields and mesh_edit for previews. From the CLI use `atk-mesh-cli discover "reference modelling workflow"`, then `atk-mesh-cli discover --topic reference-modelling-workflow`. Use the selected editor port and a JSON request for edits. Begin an existing asset with {"command":"query_mesh","kind":"objects"}. Use its current revision for guarded writes.

1. **Identify the variant.** Record year, configuration, handedness, intended distance, moving parts and source links once. Separate observations from assumptions. For a description, choose plausible primary dimensions and list any invented details. For photos, register one primary view and one that exposes depth errors with resource_add. Keep an independent view or landmarks for scoring.
2. **Set the package.** Work in metres. Fix world up, forward, symmetry plane, envelope, hard points and attachment axes. Fit perspective with fit_reference on measured anchors and lock it in review_define. For a written brief use orthographic profiles and a three-quarter view. Do not refit a camera to conceal drift. Give each review camera a unique name. Include an overall view and isolated detail views with visibility.solo_objects.
Before choosing topology, inventory the visible features from the brief and references. For each record its evidence, how it is made, where it attaches, which adjacent surfaces it changes and a view that would expose a mistake. Include formed relief, seams, returns, hardware, openings and varying edge radii. Mark inferred dimensions. Plan integrated features before building their parent surfaces. For symmetric stamped shells use extrude_polygon with pressing.points inside the bevel and pressing.profile as increasing [inset,inward depth] pairs. The default stamp affects both caps. Select `side:"end"` or `side:"start"` for one side. Positive depth recesses the surface. Use uv_project afterwards.

3. **Check the silhouette early, then continue.** Use boxes, revolve, sweep or broad profiles. Compare the outer contour, negative spaces and the largest masses before cutting panels. If approval is required, record its source. Otherwise document the silhouette check and remaining uncertainty. Use `primary-form-blockout` for the hard-surface silhouette check. Treat a blockout as an internal checkpoint unless it is the requested deliverable. For a complete asset, continue through the feature inventory in the same task. Resolve visible omissions and inspect at target size before trimming triangles. Compare a cheaper version only after both variants contain the planned features. Report actual gaps in the final delivery.
4. **Build the continuous shell.** Connect longitudinal rails to cross sections with form_guide_set. Use linked-panel-controls for shared stations, dimensions and protected mounts. Inspect the cage and a smooth surface at grazing angles with reflection_stripes. Save the uncut mesh before destructive cuts.
5. **Cut openings and add secondary forms.** Use fitted-assemblies for a panel, gap, seal and return derived from one outline. Carry openings to actual free boundaries. Rebind stale controls after topology changes. Compare rim spacing, highlights, normals and attachment positions. Keep optical axes independent of curved lenses.
6. **Repeat the first accepted assembly.** Set named pivots, build one side and check fit. Mirror the recipe with explicit overrides only for handed parts. Map UVs and bind published Materials textures by slot. Check seams in neutral shading and the destination material view. Keep shallow relief in textures when it does not affect silhouette.
7. **Review and deliver.** Reuse locked cameras at milestones. Batch resolved edits within a milestone. Inspect the result before deciding dependent shapes. Check pivots and swept poses only when motion matters. Follow `critical-review` for the assembled result and verify the intended export. Treat incomplete reports, missing evidence or a failed export as unresolved. Keep approved deliveries separate from the working session and trial branches.

**Choose appropriate anchors.** For a roadster, start with wheelbase, tyre contact, screen rake and cockpit opening. A rotorcraft needs rotor axes, canopy sections and boom taper. Check blade clearance only for a moving rotor. A tracked vehicle needs the track envelope, wheel spacing, turret ring and hatch openings. A rocket can begin with a diameter and axial station table, then a revolved profile and repeated engine modules. A handheld radio needs case thickness, corner radii, display recess and a button grid. Hold back another angle to check knob depth.

**Save and resume.** Replace the example IDs, paths, names and revisions. In a workspace, save checkpoints in the working Mesh session. Use another session for an unrelated branch. Input and evidence strings are links. Keep those source files available. A checkpoint is a native mesh snapshot with selections, guides and editable assemblies. A reviewed checkpoint also keeps the preset, view fingerprints, export status and event link. It does not imply approval.

```json
{"command":"review_define","name":"body","views":[{"name":"overall","mode":"shaded","view":{"width":900,"height":600,"yaw":35,"pitch":12,"zoom":170,"center":[0,0,0]}},{"name":"shell","mode":"reflection_stripes","visibility":{"solo_objects":[1]},"view":{"width":900,"height":600,"yaw":90,"pitch":10,"zoom":170,"center":[0,0,0]}}],"defects":{"spatial":true},"export":{"format":"glb"}}
{"command":"review_run","name":"body","revision":8,"checkpoint":{"name":"uncut-v1","variant":"RHD","inputs":["side-photo"],"evidence":["silhouette.md"],"next":"Cut the door through the beltline."}}
{"command":"model_stage","action":"list"}
{"command":"model_stage","action":"show","name":"uncut-v1"}
{"command":"model_stage","action":"save","name":"trial-v2","revision":12}
{"command":"model_stage","action":"restore","name":"uncut-v1","revision":12}
{"command":"review_run","name":"body","since":"uncut-v1"}
{"command":"review_run","name":"body"}
```

Resume by checking the current objects and stage metadata. Continue on the current mesh if it is already the intended revision. Restore replaces the entire working mesh and can be undone. Save any intervening work first. Restore leaves other checkpoints, current presets and reference registrations untouched. Changed presets require a new reviewed baseline. Plain saves support recovery without establishing clean inspection coverage.

**Local verification.** After editing, since compares to the named checkpoint across sessions. Use a clean review with exactly {"spatial":true} for defects. For position changes, the report names changed objects and changed frames. Each affected object is checked against the full spatial index. Global, reference and dependent views are checked again. Only isolated unchanged views may be omitted. Open artifacts.comparison.path to wipe the registered overlay against the model. Full runs additionally produce static side-by-side images. Any configured export is verified again. Camera, lighting, topology, material or unknown changes trigger a full pass. Repair stale reference registration explicitly. Omit since for final review. A local pass cannot certify the whole model.

For optional hinge checks add "motion":{"object":2,"pivot":[0,0,0],"angles":[[0,0,0],[0,15,0],[0,30,0]]} to review_run. Each XYZ angle triple is in degrees relative to rest. Pivot defaults to the object origin. Poses are sampled independently and never committed. Surface contacts at samples do not prove continuous clearance.

### Fitted assemblies

For a fuselage or rounded housing, first read **Vehicle body surfacing**. Check the bare shell, then one fitted part against its neighbours before mirroring or repeating. Use the returned object IDs with `inspect_defects`, `include_neighbors:true` and `group_by:"object_pair"`.

For buttons, dials, lamp inserts or engine clusters, use `assembly` to build independently editable parts and apply materials together. This works without a panel cut. For identical copies that should always change together, use object_instance instead. Project UVs on the master before instancing.

Define the texture first. A material capture needs both UVs and texture assignments. A magenta preview can indicate missing UVs even with a texture on every face. For vertex paint alone use lit_vertex_colors. This example assumes an existing Rubber texture.

```json
{"command":"assembly","action":"build","name":"Controls","parts":[{"role":"dial","slot":"cap","create":{"command":"revolve","axis":"Z","center":[0,0,0],"segments":32,"profile":[[0,0],[0.01,0],[0.01,0.006],[0,0.006]]}},{"role":"key","slot":"cap","create":{"command":"extrude_polygon","axis":"Z","center":[0.024,0,0],"points":[[-0.006,-0.003],[0.006,-0.003],[0.006,0.003],[-0.006,0.003]],"depth":0.004}}],"finish":{"uv":"box","slots":{"cap":"Rubber"}}}
```

Keep an uncut checkpoint. Trace a closed form guide over one front-facing sheet. For a door, instead use an open U-shaped path crossing the free beltline at both ends and set to_boundary true. Try a transaction preview before committing.

```json
{"command":"object_separate_faces","object":1,"panel":{"name":"Lens","guide":"rim","normal":[0,0,1],"gap":0.003,"fit":{"thickness":0.002,"inset":0.001,"returns":[[0.005,1],[0.01,0.97]],"floor":true,"trim":[{"name":"seal","profile":[[0.0001,0.995],[0.002,0.995]]}]}}}
```

Each [depth,scale] station uses absolute depth inward along the normalized projection normal and in-plane scale around the sampled outer rim mean. Returns extend the host from [0,1]. Use a deeper step before narrowing to form a jamb and recessed sill. A floor closes a star-shaped pocket. Leave it off on open cuts and through openings. Trim strips are separate sheets with at least two stations. Use separate profiles for lip, seal and bezel. The insert follows the shell, with thickness behind its visible face. Reported gap is measured before recessing. Check the final fit with spatial inspect_defects and two views.

Use fit.attach with existing object IDs such as quarter glass to create a collection with the extracted door. Use object_rotate on that collection with the explicit hinge pivot. To move a reflector, replay the cut from the uncut checkpoint with panel.offset set to a world displacement. This projects the translated guide without changing it and rebuilds the returns and insert together. Verify coverage at the old position.

```json
{"command":"assembly","action":"build","name":"Right","parts":[{"role":"optic","slot":"bright","create":{"command":"revolve","axis":"Z","origin":[0.6,0.3,0.4],"center":[0.6,0.3,0.4],"segments":32,"profile":[[0,-0.03],[0.04,-0.03],[0.04,0],[0,0.01]]}}],"finish":{"uv":"box","smooth":58}}
{"command":"assembly","action":"build","from":1,"mirror_x":true,"name":"Left"}
{"command":"assembly","action":"finish","groups":[1,2],"finish":{"slots":{"bright":"Chrome"}}}
```

Use `mirror_axis` on build to reflect through X=0, Y=0 or Z=0. A vehicle extending along X with Y up needs `"mirror_axis":"Z"` for opposite sides. The earlier `mirror_x:true` means `mirror_axis:"X"`. Supply only one. Reflections compose on repeated recipes. An override replaces all reflections for its role.

```json
{"command":"assembly","action":"build","from":1,"name":"Opposite side","mirror_axis":"Z"}
{"command":"object_move","object":2,"align":{"target":1,"axis":"Z","from":"max","to":"min","offset":-0.004}}
{"command":"measure_clearance","a":{"object":1},"b":{"object":2}}
```

The last two steps illustrate independent positioning after building two single-part assemblies. Substitute the returned member IDs. Bounds determine the placement, then triangle distance verifies the gap. An offset alone does not guarantee contact on a curved part.

Use returned collection IDs. Each part creates one editable object using revolve, extrude_polygon, sweep or object_create_box. Its origin is the pivot. Keep the optical axis on world Z while the lens follows the cut normal. Save the project to retain recipes. From repeats the stored construction parameters, independent of subsequent vertex edits or transforms. A role in overrides replaces its whole create command in final coordinates and skips mirroring. Leave unrelated handed controls outside the groups. Finish slots bind existing textures including material_import results. Omitted slots remain untouched. Specify UV and smoothing on each build as needed.

The parent role defaults to the first part. Use {"command":"assembly","action":"rotate","group":1,"pivot":"optic","value":[0,5,0]} to rotate the collection around a role or omit pivot for the parent. Direct object edits remain independent. Changing collection membership invalidates the recipe until original membership is restored. GLB exports the resulting parts and materials. Keep the native save for later edits.

### Linked panel controls

For wheel arches, shoulders and sills, group related changes in one surface_control apply. Bind a band to the shell and any adjoining panels that must move together. Exclude separate wheels and hardware. Define pinned bands for fixed mounts and seam pairs for gaps before applying. A simple grab needs no guide. Adapt the IDs, bounds and distances to the current model.

```json
{"command":"surface_control","action":"define","name":"flank","definition":{"bands":{"skin":{"objects":[1,2],"bounds":[[0.5,0,-2],[1,1,0]],"mirror_x":true}}}}
{"command":"surface_control","action":"apply","name":"flank","steps":[{"kind":"grab","band":"skin","dabs":[{"center":[0.8,0.4,-1],"radii":[0.2,0.15,0.3],"delta":[0,0.005,0],"mirror_x":true}]}]}
```

Check the changed shell against neighbouring panels with inspect_defects and spatial true before a full render. A fixed band limits which vertices move. It cannot guarantee clearance.

Use named controls to preserve a surface selection while moving guide stations or adjusting adjoining panels. Work in world metres. Keep an uncut checkpoint. Start with query_mesh objects, then query_form_guides. Use query_surface_controls with a proposed definition and band to preview membership without changing the selection. Freeze the bands with surface_control define. Use a transaction with commit false to preview motion and commit the returned preview_id at its original revision.

```json
{"command":"surface_control","action":"define","name":"waist","definition":{"bands":{"skin":{"objects":[1,2],"bounds":[[0.5,0,-2],[1,1,0]],"mirror_x":true},"mount":{"objects":[1],"vertices":{"selection":"bolts"},"rings":1}},"pinned":["mount"],"pairs":[[31,58]],"dimensions":[{"vertices":[3,8],"target":1.5,"tolerance":0.001}],"links":[{"guide":"shoulder","point":2,"opposite":"shoulder L","shared":[{"guide":"cross section","point":3}],"band":"skin","radii":[0.14,0.15,0.31]}]}}
{"command":"surface_control","action":"apply","name":"waist","steps":[{"kind":"guide","guide":"shoulder","point":2,"delta":[0.002,0,0]}]}
{"command":"inspect_continuity","sections":[[[31,30,29],[58,59,60]]]}
```

Object and vertex IDs are illustrative. Use 1–64 bands. An object list supplies the allowed scope. Filter by an inclusive box, vertex IDs, a named selection or region, then expand by up to 32 edge rings. Mirrored boxes accept asymmetric topology. Mirrored seed IDs require unique exact reflected positions at bind time. Membership stays fixed through deformation. query_surface_controls with name audits the binding. Use response full for the stored definition. After cuts, preview new membership and explicitly rebind with the same name and optional replacement definition. Action remove releases the binding.

Links use zero-based form guide point indices. A primary form_guide_set edit propagates the change at linked points. Shared points must coincide and the opposite guide must be reflected across X. Edit the primary guide. Each station has one owner. Ellipsoid offsets use the same compact falloff as sculpt_grab. A link without opposite is asymmetric. Other steps accept grab with band and dabs, taper with band, axis, center and profile, or translate with band, delta and optional radius. Positive radius spreads from band seeds over connected geometry in the scoped objects. A band of pinned vertices blocks this spread.

Controls enforce their own pins, seam vectors and dimension tolerances on control and linked guide edits. Disjoint pairs move by the average displacement of both ends. Pinning one end locks the other. Pin a crease band to retain its positions. Other mesh operations remain independent. Always check the result with inspect_defects and rotated reflection_stripes. inspect_continuity takes pairs of triples starting at each rim and proceeding inward along the same physical cross section. Results are gap in metres, tangent mismatch in degrees and curvature-vector difference in inverse metres. These sampled diagnostics cannot certify analytic continuity. Deliberate creases should retain their intended angle.

To match nearby rims automatically, add `"seams":[{"bands":["shell","door"],"max_gap":0.009}]` to the definition. Each of up to 32 entries binds mutual nearest neighbours within the given distance across two disjoint bands. Scope the bands to the intended facing surfaces, excluding hardware. Query the proposed definition with response full to inspect the resulting pairs. Matching runs at bind time only. Ambiguous or unmatched samples can be excluded from the bands and paired manually through other bands. Review coverage before applying the edit.

### Reference alignment

**Matched reference sets.** Register each local PNG through `resource_add` with kind `reference`. Use `reference_landmarks` for labelled source pixels, mesh bindings and contours. The cached copy owns the image. Source edits require a new registration. A review preset groups registered views and design cameras. Cameras never refit during review.

1. Start with a supplied camera or use `fit_reference` with `preview:true` and a list of trusted landmark `names`. Use two separated anchors for orthographic framing, or at least six distributed anchors for perspective. Inspect the fit diagnostics, uncertainty flags and separate residuals for unused landmarks. Preview leaves the saved alignment unchanged. To commit, repeat with preview false and the observed revision and alignment_version.
2. Use `review_define` to freeze 1–12 named views. A reference supplies its registered view unless you give an explicit camera. Supply exactly the calibration names in fit_names. An empty list marks all points as checks. Omitting it labels all points as fit data. Missing or hidden points are not zero errors. Use original image pixels for crop and masks, with rectangles [left,top,right,bottom]. Masks exclude landmarks and grey out silhouette regions. Apply them to differently configured regions such as a raised roof. Raw side-by-side images retain context.
3. Run `review_run` in compact mode. Open artifacts.comparison.path for the interactive sheet or artifacts.report.path for JSON. Use the numeric prefix of the first report filename as compare_event for another run in that session. The two reports must have identical preset versions and fixed views. Use review_update with preset_version to change a lock. A changed alignment, damaged cached image or deleted binding requires explicit repair.

```json
{"command":"review_define","name":"Body","views":[{"name":"Front","reference":"resource-1","fit_names":["left","right"],"uncertainty_px":2,"variant":"open","lighting":{"light_yaw":24,"exposure":0.16}},{"name":"Flank","view":{"yaw":90,"pitch":8,"zoom":200,"width":960,"height":540},"mode":"reflection_stripes"}],"defects":{"spatial":true,"response":"compact"}}
{"command":"review_run","name":"Body","preset_version":1}
{"command":"review_run","name":"Body","preset_version":1,"compare_event":7}
```

For a dimension-only study use mesh landmark_set names as anchors. A calibration verifies distances without moving geometry. The datum is reported in world metres. Use dimensions for bounds and clearances for panel gaps. A reference variant differing from calibration.variant requires at least one exclusion mask. Verify its placement visually.

```json
{"command":"review_define","name":"Envelope","calibration":{"units":"mm","datum":"axle-a","distances":[{"from":"axle-a","to":"axle-b","target":2265,"tolerance":2}]},"wireframe":false,"defects":false}
{"command":"capture_views","views":[{"name":"Clay","view":{"yaw":35,"pitch":10},"mode":"shaded"},{"name":"Bend","view":{"yaw":35,"pitch":10},"mode":"curvature"}]}
```

For the optional form sheet in `critical-review`, pass `form:true` and one entry with name, view and optional visibility. Orthographic views auto-fit visible geometry unless you supply center or zoom. Three fixed 192 px square tiles share that camera and replace individual images. Omit mode, lighting, guides and review.

Use capture_views to render unregistered static cameras in one ordered batch. It returns numbered PNGs and a contact sheet. The curvature mode shows signed local bending from adjacent vertices. Warm indicates convex, cool indicates concave, grey indicates flat and magenta indicates undefined normals. The signal depends on topology and scale of the local sampling. Use reflection_stripes alongside it.

Use `{"command":"inspect_defects","spatial":true,"response":"compact"}` for a large model. A spatial index covers overlapping bounding boxes across partitions. Use include_neighbors:true with faces, objects or a region to test changed faces against the rest of the mesh. Results deduplicate by face pair and finding type. Spatial mode defaults to a 20 million candidate-pair budget. Check complete, coverage.stopped_by, total and pagination. An incomplete result cannot establish absence of defects. Surface intersections do not test solid containment.

The alignment tools work with any registered PNG reference. Targets are manually identified points in the **original image's pixel coordinates**, including when displaying a crop. They are modeling aids, not automatic image understanding or proof of likeness.

| Command | Behavior |
| --- | --- |
| `reference_landmarks` | `reference`, `landmarks:[{name,pixel:[x,y],vertices:[ids],object?},...]`, optional `contours:[{landmarks:[names],closed:true}]`. A binding with only `object` uses its vertex centroid. A point with neither binding is a reference-only contour point. At most 128 landmarks, 256 explicit vertex IDs each, 32 contours. Replaces the reference's landmark set atomically. |
| `reference_landmarks` (read) | Omit `landmarks` to page saved bindings; `kind:"landmarks"` or `"contours"`, `offset`, `limit` 1..64 (default 8). Full replies or `query_record` retrieve truncated binding arrays. |
| `reference_view` | Save camera/crop/resolution options on `reference`. Uses the capture camera conventions. |
| `fit_reference` | `reference`, optional `names:[calibration_landmarks]`, optional camera overrides. Orthographic: fits uniform scale/framing with at least two separated anchors. Perspective: local least-squares fit of eye position, yaw, pitch and vertical FOV with at least six bound anchors. Optional `fit_parameters` selects from `position_x`, `position_y`, `position_z`, `yaw`, `pitch`, `fov`; `bounds:{parameter:[min,max]}` constrains plausible values. Mesh geometry stays unchanged; roll and lens shift remain fixed. Use trusted anchors and inspect independent regions. |
| `project_reference` | Read saved view: projected points, target-to-mesh deltas, RMS/max errors in original-image pixels. Optional `names`, `offset`, `limit` 1..64 (default 16), and `order:"largest_error"` to rank measured errors before pagination and put unbound points last; the default order is registration order. Returns mesh `revision` and `alignment_version`; send both on subsequent pages to reject stale data. Group anchors use vertex centroids and are not visibility-tested. |
| `compare_reference` | Add `layout:"overlay"` for the cropped source with cyan mesh silhouette/projected contours, magenta reference contours/markers, and yellow residual lines. Default remains side-by-side. Camera/crop overrides are temporary; measurements for editing should come from `project_reference` using the saved view. |
| `move_in_reference` | `reference`, required `revision` and `alignment_version` from `project_reference`. `landmark:"name"` moves its bound vertices rigidly to the target; optional `delta_pixels` requests a partial/custom move. Alternatively supply `delta_pixels` with current selection or explicit `vertices`. An optional `object` guards ownership. Deltas use source-image pixels. |
| `move_in_view` | Current selection or explicit `vertices`, `delta_pixels:[dx,dy]`, `view_id` or explicit `camera:{yaw,pitch,zoom,center,width,height}`. Deltas use actual capture pixels. Capture after selecting: view IDs become stale after any document edit. |

Both move commands preserve camera-space depth, object origins and connectivity, and use normal document rollback/undo/redo and object guards. A pixel move can still produce poor topology or an implausible hidden shape; validate another view and the affected region. Single-image matching does not determine depth. Moving a point on a sloped planar face can disturb that face's planarity; choose suitable vertex groups and inspect shading.

Saved landmarks, contours, camera and crop live on the reference resource. Geometry stays in `project.json`. Missing bindings or modified reference files are reported when the reference is used.

```json
{"command":"reference_landmarks","reference":"resource-1","landmarks":[{"name":"left","pixel":[120,200],"vertices":[11]},{"name":"right","pixel":[420,200],"vertices":[12]},{"name":"fastener","pixel":[270,260],"object":7}]}
{"command":"fit_reference","reference":"resource-1","names":["left","right"],"yaw":0,"pitch":0}
{"command":"project_reference","reference":"resource-1","names":["fastener"]}
{"command":"compare_reference","reference":"resource-1","layout":"overlay"}
```

Use the actual IDs returned by your model, then the `move_template` and current version numbers returned by projection. The example coordinates and IDs above are illustrative.

## Command API

Send JSON to `POST /command` on the editor's loopback port. Responses are `{ "ok": true, "result": ... }` or `{ "ok": false, "error": ... }`. The CLI exits nonzero on errors. Optional `revision` guards any command against concurrent document changes. Each successful mutation, including selection and history, advances the revision. Failed edits are atomic.

On the read-only project viewer's port, `GET /workspaces` lists project-relative paths in `result.workspaces`. Append a URL-encoded `?workspace=.mesh%2Fmodel` to `GET /state/meta`, `GET /state`, or a `GET /sessions` route. The viewer polls `GET /state/meta` for `result.tag`, which is derived from saved file metadata without reading the mesh. The full state reply has `result.mesh` and `result.revision` from the same saved file, with an ETag for that version. Editor routes use the editor's port directly.

To batch commands, send a top-level JSON array to the same endpoint. HTTP 200 returns `{"ok":true,"replies":[...]}` with the normal command replies in order. HTTP 400 for a command failure returns `{"ok":false,"failed_command":2,"replies":[...]}`, where `failed_command` is the one-based position and `replies` ends with the failed reply. An invalid array length or malformed entry returns HTTP 400 with an `error` and an empty `replies` array. A malformed entry also includes its one-based `failed_command` position. See [batch commands](#batch-commands) for execution behavior.

Default replies are compact. Capture/export/save payloads are written to files and returned as `result.artifacts`, keyed by `png`, `svg`, `fbx`, `obj` or `project` as applicable. Each artifact has an absolute local `path` and `bytes` size. A capture reply has this shape (paths and numbers are illustrative):

```json
{"ok":true,"result":{"artifacts":{"png":{"path":"C:/project/.mesh/model/sessions/session-id/artifacts/7.png","bytes":12345},"svg":{"path":"C:/project/.mesh/model/sessions/session-id/artifacts/7.svg","bytes":17000}}},"trace":{"session":"session-id","event":7,"record":"/sessions/session-id/events/7"}}
```

`atk-mesh-cli --output preview.png` copies `result.artifacts.png.path` to the requested local destination and adds a top-level `written:{path,bytes}` receipt. A capture saved to another extension uses SVG; export to `.fbx` selects FBX automatically, while `format:"obj"` selects OBJ. `save` uses the `project` artifact. Create destination directories first. Client output paths resolve from the client's working directory; artifacts remain in the server's session directory. Both programs must run on the same machine. An `artifact_error` means artifact writing failed; an output-copy failure may occur after a successful recorded command, so do not blindly retry an edit.

For inline payloads, send `response:"full"`: captures return `result.png_base64` and `result.svg`; FBX export returns `result.fbx_base64`; OBJ export returns `result.obj`; save returns the native project in `result`. Full replies skip artifact-file projection, and the CLI can also consume their inline payloads with `--output`. Default compact replies avoid transferring these large strings.

Large region/operation arrays and objects can become `{count,sample,truncated:true,path}` summaries. For exact current records, use `query_mesh` with `kind:"vertices"`, `"faces"`, `"objects"` or `"selection"`, optional `object`/`ids`, `offset` and `limit` (default 32, range 1â€“256). Continue with `next_offset` until null; pass the first page's `revision` on subsequent pages to reject changes during traversal. For an exact local region in one reply, add `response:"full"` to `inspect_region`.

To recover an exact array or object from a previous compact reply, send `query_record` with that reply's `trace.session`, `trace.event`, and the returned `path` verbatim. Its `offset`/`limit` page immutable recorded data without rerunning the command. Add `response:"full"` to preserve nested page values; otherwise those values may themselves be summarized. Paths are relative to the original result, not the response envelope. For example (replace IDs and the pointer with the actual returned values):

```json
{"command":"query_mesh","kind":"vertices","object":1,"offset":0,"limit":32}
{"command":"inspect_region","object":1,"response":"full"}
{"command":"query_record","session":"session-id","event":7,"path":"/operation/rings","offset":0,"limit":32,"response":"full"}
```

| Command | Fields | Result / behavior |
| --- | --- | --- |
| `help` | optional `topic`, `offset`, `limit` | Embedded topic index, workflow guidance and paged documentation |
| `inspect` | optional `response:"full"` | Default: counts, selection summaries, validation and history; full: mesh IDs, positions, faces, adjacency and edges |
| `query_mesh` | `kind`, optional `object`, `ids`, `revision`, `offset`, `limit` | Exact paged current vertices, faces, objects or selection; see pagination above |
| `query_record` | `session`, `event`, `path`, optional `offset`, `limit`, `response:"full"` | Retrieve exact pages from an immutable recorded result; see retrieval above |
| `uv_set`, `uv_clear`, `uv_transform`, `query_uv`, `inspect_uv`, `capture_uv` | Explicit face/vertex corner values and scope | Direct UV editing and validation; read help topic `uv-editing-and-vertex-painting` |
| `texture_import`, `texture_define`, `texture_assign`, `texture_remove`, `texture_export` | Named image resources and face assignments | Direct texture mapping and PNG export; see the same appearance help topic |
| `vertex_color_space` | `space:"linear"` or `space:"display"` with `objects:[1,2]` or `all:true` | Set the interpretation of vertex paint per master. Linked copies follow. Raw samples stay unchanged. |
| `vertex_color_set`, `vertex_color_clear`, `query_vertex_colors` | Vertex IDs and normalized RGB. For `vertex_color_set` use `object` alone with color, `selection:true`, `vertices`, or `ranges` of `{first_vertex,count}`. The object restricts explicit targets. Limit 4096 distinct vertices. | Direct vertex painting, exact queries and `capture` with `mode:"vertex_colors"` |
| `uv_project`, `vertex_color_gradient`, `vertex_color_shade` | Explicit scopes, mapping bounds and paint parameters | Optional coordinate/normal operations; read help topic `native-appearance-recipes`; use CLI `--batch` for JSON command recipes |
| `inspect_region` | `faces: [id,...]` and/or `vertices: [id,...]`, optional `object`, `response:"full"` | Read-only local positions, face loops, neighbors, adjacency, bounds, boundary edges and disconnected-component count. Default collections may be summarized; full returns exact region data. Vertex IDs expand to incident faces |
| `object_create_box` | `name`, `min`, `max`, optional `origin` | Add an independent object without replacing existing geometry; returns object ID |
| `object_rename` | `object`, `name` | Set a unique object name |
| `object_set_origin` | `object`, `origin: [x,y,z]` | Set pivot without moving vertices |
| `object_move` | `object`, `value: [x,y,z]` or `align` | Translate the object's vertices and origin together |
| `object_rotate` | `object`, `value: [x,y,z]`, optional `pivot:[x,y,z]` or `pivot:"bounds_center"` | Rotate all object vertices in incremental degrees, X then Y then Z. Defaults to its origin. A temporary pivot leaves the authored origin in place. |
| `select_object` | `object` | Select all vertices owned by this object |
| `object_instance` | Master `object`, unique `name`, optional translation `value:[x,y,z]` | Create a linked copy; master shape, topology and shading edits propagate |
| `object_make_unique` | `object` | Detach a copy, preserving its placement, pivot, geometry IDs and collections |
| `query_instance` | Instance `object`, `kind:"vertices"` or `"faces"`, optional `ids`, `offset`, `limit` | Paginated master-ID to instance-ID mapping; `ids` filters by instance IDs |
| `object_duplicate` | Source `object`, unique destination `name`, optional translation `value:[x,y,z]`. Independent copy preserving face winding, smoothing and flat-face overrides; translates the source pivot with the geometry. Returns new object and vertex/face remaps. Copies do not share later edits. |
| `capture` | `yaw`, `pitch` in degrees; `zoom` at reference resolution; optional `width`, `height`, `mode`, `clean`, `depth_range`, `response:"full"` | Default: `artifacts.png` and `artifacts.svg`, view ID, revision and render metadata; full: `png_base64` and SVG wrapper. Defaults to 800Ã—600 |
| `select` | `vertices: [1,2]` | Replace vertex selection |
| `select_box` | `min: [x,y,z]`, `max: [x,y,z]`, optional `mode` | Inclusive spatial selection. Use `replace` (default), `add`, `subtract`, or `intersect` to combine the box matches with the current selection. |
| `pick` | `view_id`, one of at, rect, polygon or geometry seed, optional target, expand, name | Preview a visible pick and review local labels before applying. See visual-picking. |
| `select_image` | `view_id`, `rect: [left,top,right,bottom]`, optional `through` | Select vertices using capture pixel coordinates; defaults to visible only |
| `move` | `value: [x,y,z]` | Translate selected vertices |
| `sculpt_grab` | `object`, `dabs:[{center:[x,y,z],radii:[rx,ry,rz],delta:[dx,dy,dz],mirror_x:true}]` | Move quad or triangle vertices in world units. Each dab has a smooth ellipsoidal falloff. Up to 256 dabs add from the original positions in one undo step. Optional symmetry uses the nearer of the two mirrored centres and fixes midline X. Includes disconnected layers within range on the same object. Limit 16,384 displaced vertices. |
| `move_vertices` | `object`, `offsets:[{vertex,delta:[x,y,z]},...]` | Apply distinct vertex offsets in one edit. See `local-sculpting` |
| `sculpt_stroke` | `object`, `mode`, `radius`, `strength`, `samples:[{face,barycentric},...]`, optional `max_displacement`, `direction:[x,y,z]`, `continuous:true` | Raise or lower a connected neighborhood on a triangulated surface. See `local-sculpting` |
| `scale` | `value: [x,y,z]` | Scale about selection center or an explicit world-space pivot [x,y,z] |
| `rotate` | `value: [x,y,z]` | Rotate about selection center, degrees, X then Y then Z |
| `extrude` | `face` or `faces:[ids]`, plus `value: [x,y,z]` or signed nonzero `distance` | Displace the cap and select its new vertices. Distance follows the unit normal implied by the face winding. A face list extrudes an edge-connected planar patch on one object, adding side walls only on its perimeter. |
| `weld` | optional `vertices`, `target`, `position: [x,y,z]` | Merge vertices, repair face loops and remove collapsed faces; select survivor |
| `split_edge` | `edge: [a,b]`, optional `fraction` (default 0.5) | Insert a vertex into every face sharing the edge; select new vertex |
| `split_vertices` | `faces: [id,...]`, optional `vertices` | Duplicate shared vertices for these faces, separating them from other faces |
| `split_face` | `face`, `vertices: [a,b]` | Split a convex planar polygon with a diagonal between non-adjacent vertices |
| `inset` | `face`, `distance` | Offset a convex planar face's edges inward by a distance, creating a border ring |
| `bevel_vertex` | `vertex`, optional `fraction` (default 0.1) | Truncate a closed convex vertex fan with a plane, replacing the point with a cap |
| `bridge_faces` | `faces: [a,b]`, optional `offset` | Remove two end caps and join their equal-size boundary loops with quads |
| `undo`, `redo` | â€” | Restore document snapshot |
| `cube` | â€” | Reset mesh, undoable |
| `save` | optional `response:"full"` | Default: `artifacts.project` path and size; full: versioned native project |
| `load` | `project: {version:6,mesh:...}` | Validate and replace document, undoable; versions 1â€“5 also load |
| `import_mesh` | `name`, exactly one of `path` or `session`, optional `source_revision`, `objects`, `scale`, `value`, `bone` | Append editable native objects to a new named collection. See Modular equipment import. |
| `import_glb` | `path` inside the active model workspace | Append editable static GLB triangles with primary UVs and RGB vertex colors. Existing geometry and IDs are preserved. |
| `import_fbx` | `path` inside the active model workspace | Import static geometry or inspect takes and load skinned characters. See motion-authoring |
| `import_obj` | `path` inside the active model workspace | Append Wavefront OBJ polygon geometry as editable objects, undoable; preserves existing geometry and IDs |
| `export` | optional `format: "fbx"`, `"glb"`, `"stl"` or `"obj"`, `response:"full"` | Compact replies provide a file path and size under `artifacts`. Full replies return `fbx_base64`, `glb_base64`, `stl_base64` or `obj`. The API defaults to OBJ. CLI output extensions `.fbx`, `.glb` and `.stl` select their corresponding formats. |

Cube face 4 is the top. IDs remain stable through transforms; extrusion and inset preserve the cap face ID. New topology commands return an `operation` object alongside the normal inspection result, including created IDs, removed IDs or vertex remapping as appropriate. Deleting vertices or faces does not recycle their IDs in subsequent edits. Allocation high-water marks are included in native projects; older version-1 projects without them still load. Undo/redo restores the full mesh state, including selections and ID allocation. Loading or resetting a document replaces its ID namespace. Views expire after 32 captures and become stale after any document mutation. History retains 100 edits. The browser checks for CLI edits every 400 ms.

### Modular equipment import

Use `import_mesh` to assemble a character from gear authored in separate native Mesh workspaces. The destination gets a snapshot of the saved geometry. The source stays read-only, and later source edits leave the fitted gear unchanged.

Supply a new collection `name` and exactly one source. In an active editor, `session` is a sibling name under the same managed `.mesh/workspaces` directory. For `path`, stage the native workspace folder inside the active model workspace. To assemble directly across projects, use an offline CLI recipe with absolute paths or paths relative to the working directory. Use a fresh destination for each rebuild.

To fit a pouch from a managed sibling to a character with an existing `Chest` bone, first check the source revision and object IDs with `query_mesh` and `kind:"objects"`. Then run this command in the destination, substituting the observed IDs and revision.

```json
{"command":"import_mesh","name":"Belt pouch","session":"pouch","source_revision":12,"objects":[2,3],"bone":"Chest","value":[0.081,0,0]}
```

To bring in an entire unrigged workspace as a separate equipment collection, use `{"command":"import_mesh","name":"Pack","path":"parts/pack"}`. The importer prefixes each object name with the collection name and a space. Set `scale` to a positive factor such as 0.001 to convert millimetres to metres. It scales positions, pivots and instance anchors about the source world origin. Optional `value` then adds an XYZ offset in destination model units. The optional `source_revision` guards the saved source version.

The snapshot retains editable polygons, shading, UVs, vertex colors, used textures and the selected portions of source collections. Select the master together with its instances to retain their links. A rigged source requires `bone`, which rigidly binds the imported objects to a destination bone. Source rigs, animation and procedural history stay behind.

Use a regular batch with individual replies for imports. Set `response:"full"` on the import when you need complete ID maps for large selections. Record `operation.collection`, `operation.objects`, `operation.source_revision` and the source-to-destination IDs in `operation.object_map`. Check `operation.warnings`, `operation.collection_map` and `operation.texture_map`. The destination retains its shader defaults. Check the imported IDs with `inspect_defects` and `include_neighbors:true`, then use `material_handoff` to inspect paint and UV coverage before export.

### Importing GLB geometry

Place the source GLB inside the model workspace and send `{"command":"import_glb","path":"turret-top.glb"}`. Paths resolve relative to the active workspace and must remain inside it. Import appends to the current scene, including an empty workspace. Each mesh node becomes an independent object with its world transform baked into vertices and its transformed node origin as pivot. Mirrored transforms preserve winding. Indexed and non-indexed TRIANGLES with float positions are supported, including interleaved buffers. Source vertices are preserved without welding or simplification.

For OBJ, send `{"command":"import_obj","path":"scan.obj"}`. Coordinates retain their original scale. Import keeps polygon geometry and skips degenerate faces. UVs, materials and source normals are omitted. OBJ input is limited to 512 MiB, two million vertices, two million faces and eight million face corners.

For animated FBX use the motion-authoring topic for inspect, character and animation modes. For static FBX, send `{"command":"import_fbx","path":"cargo.fbx"}`. The same workspace path and undo rules apply. FBX import keeps polygon boundaries and transforms each mesh node into an independent object with its node origin as pivot. Coordinates convert to right-handed Y-up meters. Static import takes base geometry and omits UVs, source normals, colors, materials, textures, rigs and animation. FBX sources are limited to 512 MiB. Polygons with repeated vertex references or degenerate area are skipped and counted in the import result. FBX export remains available through `export` with `format:"fbx"`.

Static GLB import retains `TEXCOORD_0` per face corner and `COLOR_0` RGB per vertex. Both accept floats or normalized unsigned 8-bit and 16-bit components. UVs are VEC2 and the importer converts V to `1 - V` to match the native convention. Colors are VEC3 or VEC4 in [0,1]. RGB values are copied numerically. Objects with COLOR_0 use linear vertex paint. The importer drops alpha and warns when any value is below one. Read `uv_faces`, `colored_vertices` and `discarded_alpha_vertices` in the operation receipt. The last count covers only non-opaque vertices. GLB export verification includes the source color values in the per-primitive hashes.

For a workspace imported before linear paint support, use `{"command":"vertex_color_space","objects":[1,2],"space":"linear"}` on the imported masters. Choose `all:true` in place of objects only when the entire model uses linear values. Use `space:"display"` to restore the legacy interpretation. Check settings with `{"command":"query_mesh","kind":"objects","fields":["name","master_object","vertex_color_space"]}`. A native snapshot preserves this setting. Joining objects or appending a subdivided cage requires matching spaces. Changing the setting does not convert saved samples or exported RGB values. Capture a neutral midtone in vertex_colors mode to check the result. Linear 0.5 displays near 188 out of 255, and display 0.5 near 128.

GLB materials, textures and source normals are omitted. Mesh recomputes shading. Keep the original GLB alongside the project. Animation, skins, morph targets, required extensions, sparse accessors, normalized positions or indices, external buffers and non-triangle primitives are rejected. Imports are limited to 64 MiB and one million vertices/faces. Container and transform conventions follow the [Khronos glTF 2.0 specification](https://registry.khronos.org/glTF/specs/2.0/glTF-2.0.html).

Set `$env:MESH_PORT = "7879"` before starting a server and invoking the CLI to work alongside another workspace. Without a configured port, each server gets an available port from the OS. Pass the printed port to the CLI with `--port PORT`.

### Conservative cleanup and part separation

`{"command":"weld_coincident","object":2,"expected_removed_vertices":8546}` merges only vertices at exactly identical positions inside one object, retaining the smallest vertex ID. It never moves a position or removes a face. The required count guards the operation; invalid resulting topology rolls back the entire edit. Existing ownership, revision, undo and instance propagation rules apply. It does not merge nearby points.

`{"command":"object_separate_faces","object":2,"parts":[{"name":"Hatch","faces":[123,124]}]}` transfers named, disjoint face sets to new independent objects. Some faces must remain on the source. Face IDs and surface coordinates remain unchanged. Shared cut vertices are duplicated, including disconnected fans at a boundary; interior vertex IDs survive. Source shading and collection memberships are copied; pivots default to the source origin or each part's optional `origin`. Make linked objects unique before separation. Matching borders remain open, without artificial caps. Both commands use native atomic edits, save/replay and undo/redo.

### Local sculpting

For an unintended ridge on smooth quads, work on the source cage. Use the same levels as the smooth review. Both commands evaluate in memory without creating an object.

```json
{"command":"inspect_surface_bends","object":1,"vertices":[12,13,14,15,16],"levels":2}
{"command":"refine","action":"fair","object":1,"vertices":[12,13,14,15,16],"pinned":[12,16],"levels":2,"max_move":0.2}
```

Substitute actual IDs and a small travel budget in model units. Inspection can omit vertices for the whole object. It reports up to eight controls by peak normal turn along opposing edges and diagonals at regular quad samples, attributed to the strongest eligible control at the sample. A high angle can be intentional. Use the shaded view to decide. For a known problem run fair directly. Its receipt includes the input candidates and estimated RMS normal residual before and after the linear fit. Use preview:true for a revision-guarded trial if needed.

Fair moves only listed interior controls along their original normals. Pin rims and landmarks. It maintains connectivity and UV coordinates but can change volume and UV stretch. It assumes smooth subdivision without crease tags. Use levels 0 on current geometry, 1 or 2 on cages (default 2). Limit 100000 evaluated quads and 16384 movable controls. Check the result at the next assembled review. Use optimize for spacing and inspect_continuity for joins between surfaces.

For folds, embossed lines or tapered creases, `sculpt_profile` displaces existing vertices along their averaged normals. Order anchors along the ridge. Use `vertices` or a named form `guide` with a `seed` vertex inside the band. A flood through edges inside the band excludes disconnected layers. The distance to the path is measured in 3D. A connected surface folded back into the band can still be affected. Pin a boundary to stop propagation.

```json
{"command":"sculpt_profile","object":1,"smooth_passes":1,"strokes":[{"vertices":[11,12,13,14,15],"width":0.035,"profile":[[-1,0],[0,0.004],[0.5,-0.002],[1,0]],"fade_start":0.03,"fade_end":0.02}]}
```

Use your own IDs. Width is the half-width in metres. Profile pairs are signed fractions and normal displacements in metres. The positive side follows path tangent crossed with surface normal. The profile interpolates linearly between increasing fractions and returns to zero at both ends. Optional start and end taper distances are in metres on open paths. Up to 64 strokes add from one starting pose. Top-level `pinned` IDs block traversal. Optional `smooth_passes` (0–8, default 0) softens the combined displacement while keeping unaffected points fixed. Face validation runs before commit.

Read `operation.profiles` in full responses. A coarse flag indicates the median projected cross-edge step exceeds the narrowest profile interval or there is no measurable cross step. Widen sparse folds or simplify the profile. For broader changes, `shape_region` offers connected proportional movement and pinned relaxation on quads as well as triangles.

Open this topic with `{"command":"help","topic":"sculpt"}` or `topic:"local-sculpting"`.

Use `inspect_region` with an object, face IDs, or vertex IDs to find the working patch. `topology.disconnected_components` counts groups connected by edges within that scope. Neighbor faces shown for context count only if included in the selected faces. A count greater than one can reveal separate pieces within a single object.

Use `move_vertices` for explicit corrections. Supply 1â€“16,384 distinct vertices owned by one object. Every delta is in world units. The command applies the offsets in one edit and reports the number of moved vertices and maximum displacement.

For a view-based edit with falloff, use `shape_region` with `delta_pixels:[dx,dy]` and an explicit `camera`, alongside the existing `vertices`, `radius` in workspace units, and `pinned` vertex IDs. The camera converts the pixel delta into a world-space offset at the seed centroid, or at an explicit world-space `anchor`. The offset fades along connected mesh edges.

```json
{"command":"shape_region","object":1,"vertices":[120,121],"pinned":[110,111],"radius":0.05,"camera":{"yaw":90,"pitch":0,"width":800,"height":600,"zoom":1500},"delta_pixels":[-4,1]}
```

View-based shaping checks changed faces by default and rejects the edit if any of them can no longer be triangulated. The error lists up to eight affected face IDs with reasons. Use `validate_faces:true` for the same check on `move_vertices` or world-space `shape_region`. This checks each changed face's outline. Use a defect scan to check intersections between faces.

```json
{"command":"move_vertices","object":1,"offsets":[{"vertex":5,"delta":[0,0,0.02]},{"vertex":6,"delta":[0,0,0.01]}]}
```

Use `sculpt_stroke` on a triangulated object. Each of the 1â€“128 samples identifies a face and three barycentric weights in the face's recorded vertex order. To anchor at the first corner use `[1,0,0]`. For the face center use equal weights. Use `mode:"raise"` to move along the local normal or `mode:"lower"` to move against it.

```json
{"command":"sculpt_stroke","object":1,"mode":"raise","radius":0.4,"strength":0.04,"max_displacement":0.025,"samples":[{"face":12,"barycentric":[0.3,0.3,0.4]}]}
```

The radius follows mesh edges from each sampled triangle. Overlapping samples use the strongest influence at each vertex, then the brush blends that influence across neighboring vertices inside its reach to soften steps along the stroke. `max_displacement` caps peak strength before falloff and defaults to `strength`. For relief or repeated passes, supply a fixed world-space `direction`, such as `[0,0,1]` on a +Z-facing relief. The CLI normalizes the vector and reverses it for `lower`. Open boundary vertices stay fixed. If a stroke reaches no movable vertices, use a larger radius or a denser patch. If it would collapse or flip a triangle, reduce strength or the displacement limit.

For a clean relief curve, set `continuous:true` with a fixed `direction` and at least two anchors in stroke order. The brush measures distance to the segments between those anchors in the plane perpendicular to the direction. Keep consecutive anchors within one radius in that plane and on the same surface patch. A separate edge-distance falloff limits the edit to the neighborhood of the anchors. Use barycentric positions to follow the intended curve between mesh vertices. Each anchor can set `pressure` from 0 to 1 (default 1). Pressure blends linearly between anchors. Taper it to 0 at the ends to blend folds into the surrounding surface.

Replace the example IDs with those from your patch. Capture a shaded oblique view before editing, use a small stroke to shape the highlight, and repeat the same view afterward. For smoothing an existing triangle surface see `relax_surface` in `bounded-surface-cleanup`. These edits preserve connectivity. Both support the normal revision guard, undo, and transaction previews.

### Bounded surface cleanup

`{"command":"relax_surface","objects":[2,3],"max_displacement":0.003,"iterations":4,"factor":0.2,"feature_angle":35,"silhouette_views":[{"yaw":35,"pitch":25}]}` applies inverse-edge-length weighted relaxation to triangle objects. Choose `object` or `objects`. Boundary and crease vertices, object bounds extrema, principal-axis silhouette vertices and optional camera silhouettes are fixed. Every vertex stays within the requested displacement from this command's input, across all iterations. Backtracking keeps triangle normals within 15 degrees and areas at least 20 percent of their initial values. The operation retains connectivity, IDs and ownership.

`{"command":"improve_triangulation","object":2,"max_deviation":0.0005,"min_angle_gain":3,"feature_angle":10}` flips diagonals of convex near-planar triangle pairs when their minimum angle improves. It preserves vertices, all patch boundaries and face IDs. Each face participates at most once; the separation at the projected diagonal intersection bounds each patch's surface change. Principal and optional camera silhouette orientations are protected. Flat/smooth face boundaries are preserved. No faces are removed.

These limits are per command, not persistent constraints: successive passes can accumulate changes. Save a baseline and validate the combined deviation. Both operations use normal atomic edits, topology validation, revision guards, undo/redo, instance propagation, workspace saves and replay. Self intersections are not checked. `silhouette_views` accepts up to 16 standard capture camera objects; their viewing directions supplement the three principal axes.

### Topology semantics

`weld` uses the current vertex selection when `vertices` is omitted. It requires at least two distinct existing vertices. By default it preserves the smallest ID and places it at the centroid. Specifying `target` preserves that selected vertex's ID and position; `position` explicitly overrides the resulting position. Consecutive references that collapse together are simplified, and faces collapsing below three vertices are removed. Pinched polygons, duplicate faces, zero-length edges, inconsistent winding, edges shared by more than two faces, and disconnected face fans at a vertex are rejected. Weld can repair pre-existing zero-length edges if its result passes these checks. Self-intersections and all geometric inversions are not detected.

`split_edge` interprets `fraction` from the first endpoint toward the second and updates all incident face loops together, preserving their winding. It subdivides the edge without dividing its faces. `split_face` adds a diagonal; it preserves the original face ID for one half and returns the new face ID for the other.

`split_vertices` separates connectivity without moving geometry. A vertex must be used by both the chosen faces and remaining faces. Omit `vertices` to duplicate all such shared vertices. The chosen faces share the duplicates with each other; other faces retain the originals. This can intentionally create open boundaries. The returned `vertex_remap` maps original IDs to duplicates and the duplicates become selected.

`bevel_vertex` handles a point with three or more incident edges, such as the obelisk apex. It derives a cut-plane normal from the sum of normalized outgoing edge directions. The plane distance is `fraction` of the smallest positive edge projection onto that normal. This keeps the cut inside every incident edge and the cap planar even with unequal edge lengths. The incident faces must be convex and planar, all edges must cross that plane, and the resulting cap must be convex; open fans and unsupported concave/flat corners are rejected. The new cap vertices become selected. This is a single-segment vertex bevel, not a general edge bevel modifier.

`inset` offsets the edges inward with mitered corners on a convex planar face. Excessive distances that collapse or invert the inset are rejected. The inner face keeps the original ID. Add a signed nonzero `depth` to extrude the inset cap in the same edit. Positive depth follows the face normal and negative depth recesses it.

```json
{"command":"inset","face":12,"distance":0.08,"depth":-0.04}
```

To extrude a planar patch, pass its face IDs in `faces`. This preserves the cap face IDs, adds walls along the perimeter, and returns `cap_faces`, `wall_faces`, and `vertex_remap`. The displacement must have a nonzero component along the patch normal.

```json
{"command":"extrude","object":2,"faces":[12,13],"distance":0.12}
```

Use `thicken` to duplicate an open sheet, orient the two layers outward, and close all boundary loops with walls. Supply `object` or `faces:[ids]` and positive `thickness`. A face list must form one edge-connected sheet detached from the unselected faces. Planar sheets default to the face normal. For a bent sheet, supply `direction:[x,y,z]`, a common offset direction pointing through the front of every face. The command normalizes this vector. Thicken returns the new cap and wall IDs and a vertex remap. The layer spacing is measured along that shared direction.

```json
{"command":"thicken","object":2,"thickness":0.06,"direction":[0,1,0]}
```

These operations validate topology and do not check global self-intersection. Region extrusion and thickening copy cap appearance from the source faces. New walls have no automatic UV unwrap.

For bounds-based placement, this command puts object 2's bottom 0.02 units above object 1's top:

```json
{"command":"object_move","object":2,"align":{"target":1,"axis":"Y","from":"min","to":"max","offset":0.02}}
```

`from` and `to` each accept `min`, `center`, or `max` on the requested world axis. The optional signed offset is added to the target coordinate. Only the chosen axis moves. Alignment uses a single source object and a distinct target object.

`bridge_faces` joins two capped ends, either on different components or on one mesh to form a handle/opening. The faces must be convex, planar, vertex-disjoint, have equal vertex counts and face the gap between their centroids. Each cap edge must already have one neighboring face. The second loop is traversed in reverse to preserve winding. By default, the command considers cyclic offsets and chooses the valid correspondence with the shortest total squared connector length. Supply `offset` (an integer from zero to the loop size minus one) to choose which vertex of the second face matches the first vertex of the first face. The command returns that offset, `vertex_pairs`, `removed_faces` and `created_faces`; all end vertices are selected and no vertices are created or moved. Side quads must be planar, convex and nondegenerate. Unequal loops, warped or twisted side quads and invalid topology are rejected atomically. This is a straight bridge; there are no intermediate segments or global self-intersection checks. Subdivide unequal loops first or shape additional sections with extrusion before joining them.

Examples (JSON commands for the CLI or HTTP endpoint):

```json
{"command":"weld","vertices":[25,26,27,28]}
{"command":"bevel_vertex","vertex":25,"fraction":0.15}
{"command":"split_vertices","vertices":[25],"faces":[23,24]}
{"command":"split_edge","edge":[1,2],"fraction":0.5}
{"command":"split_face","face":4,"vertices":[4,7]}
{"command":"inset","face":4,"distance":0.2}
{"command":"bridge_faces","faces":[6,11]}
{"command":"capture","yaw":45,"pitch":15,"zoom":95,"clean":true}
```

These examples illustrate separate operations; IDs must be obtained from the current mesh. Each topology command is atomic, undoable, revision-checked and followed by validation. Use `inspect` and the returned operation mapping to follow changed topology.

## Codex validation loop

1. Start server; inspect the document with the CLI.
2. Capture a PNG and inspect it; compare shaded and silhouette views with the reference.
3. Select a rectangle against its `view_id`; capture again to confirm highlighted vertices.
4. Move the selection; inspect positions and adjacency; capture from another angle.
5. Extrude face 4 upward, inspect boundary/non-manifold counts, undo and redo.
6. Export FBX and save/reload the native project.

Run `cargo test` for engine and CLI integration checks. Run `npm test` for viewer geometry and camera checks.

For localized work, query `{"command":"inspect_region","faces":[40]}` and capture a closeup with `{"command":"capture","center":[0,2.14,0.48],"zoom":650}`. The optional camera `center` defaults to the origin and is included in capture metadata. Image selection uses the same centered projection.

Capture metadata includes `thin_features` for the declared camera and output resolution. Set `thin_feature_pixels` to a positive threshold (default 2). The report counts short authored edges and narrow faces with all vertices in frame, including occluded geometry. Face width is the span perpendicular to the longest projected perimeter edge. Use an inspect request with a thin_features constraint to compare the counts with requested limits.

Choose capture detail with `width` and `height`, for example `{"command":"capture","width":400,"height":300}` for a quick check or `{"command":"capture","width":1600,"height":1200}` for a detailed view. Each dimension must be an integer from 64 to 4096, with at most 4,194,304 pixels total. Omitted dimensions independently default to 800 and 600. All render modes support the same sizes. Zoom is measured in pixels/unit at the 800Ã—600 reference resolution, then multiplied by `min(width/800, height/600)`, preserving framing at the same aspect ratio. Other aspect ratios expand the field of view along the longer axis. `camera.pixels_per_unit` reports the effective projection scale. `select_image.rect` always uses actual output-image pixel coordinates. Dimensions, command input and render results are retained in the workspace replay log.

## Curved surfaces and detailed props

| Command | Parameters and behavior |
| --- | --- |
| `sweep` | `name` or destination `object`, simple closed `profile:[[u,v],...]`, `path:[[x,y,z],...]`, optional `up` (default X), `scales:[[u,v],...]` per path point. Sweeps capped sections with transported frames and triangulated sides. Alternatively use `path:{"helix":{"radius":[a,b],"height":h,"turns":n,"steps":s,"center":[x,y,z],"start":degrees}}`, with optional `axis` X/Y/Z (default Y); helix sections use radial frames. Profile limit 64 points, path limit 4097 points, vertex budget 150,000; at least 12 steps per helical turn. Repeated/reversing paths, parallel up vectors, invalid scales and degenerate topology reject atomically. Returns ring ID ranges. Tight bends and overlapping sections require visual validation; global self-intersections are not detected. |
| `revolve` | `name` (or destination `object`), `profile`, `segments` (8â€“512), optional `axis` (X/Y/Z, default Y), `center`, `origin`, `start` (degrees), `sweep` (greater than 0, at most 360), `closed_profile`. Creates shared rings, welded poles and a welded full-sweep seam. Partial sweeps have triangulated end caps. Returns ring ID ranges and face bands. |
| `inspect_loop`, `select_loop` | `edge:[a,b]` traces a closed regular quad edge loop. At a junction, provide an ordered `path:[a,b,c,...]` along existing edges. Paths close by default. Use `closed:false` for an open chain. Both commands return ordered vertices, edges, and positions. `select_loop` replaces the active vertex selection and is undoable. |
| `triangulate` | `object`: triangulate convex planar polygons, preserving each source face ID for its first triangle. |
| `bisect_plane` | `object`, `normal`, `offset` or `offsets:[...]` (up to 32): split convex planar faces at `dot(unit(normal),position)=offset`, retaining both sides. Intersection vertices are shared; the last cut is selected. Returns cut vertices and face mappings. Optional `snap_tolerance` (0â€“0.001 world units, default zero) projects near-plane vertices and reports their IDs. Exact cuts do not move existing vertices. |
| `radial_offset` | `axis`, optional `center`, `distance`: change selected vertices' distance from an axis, preserving axial positions; crossing the axis is rejected. |
| `radial_profile` | `axis`, optional `center`, `profile:[[axial_position,radial_offset],...]`: linearly interpolated radial displacement on the current selection. Samples must increase in axial position relative to `center`; outside their span geometry is unchanged. Add support loops first for narrow features. |
| `extrude_polygon` | `name` (or destination `object`), `points:[[u,v],...]`, positive `depth`, optional `axis`, `center`, `origin`, `bevel`, `bevel_segments` (1â€“16, default 3), `holes`. Require `0 <= bevel < depth/2` (strict upper bound; default 0). `center` offsets the outline's starting plane. Extrusion extends from that plane by positive `depth` along `axis`. Caps are triangulated, and concave outlines are supported. Nonempty `holes` require a closed profile and bevel 0 unless combined with `pressing`. Each pressing uses one of 32 cutout slots on each affected cap. All openings must clear the stamp and outer bevel. |
| `shade_smooth` | `object`, `angle` (0â€“180 degrees, default 60): crease-controlled, angle-weighted corner normals in CPU captures, WebGL and native FBX. Zero restores flat normals. Geometry and IDs are unchanged; the setting is saved on the object. |
| `inspect_shading` | `face`, `faces`, or `object`; optional `coplanar:true` grows one seed face across connected, consistently oriented coplanar neighbors. Reports per-face planarity, shading-normal deviation and triangle quality, with offending face/vertex IDs. Read-only; defaults to the worst 16 issues, `limit:0..256`, `normal_threshold` in degrees (default 1), `quality_threshold:0..1` (default 0.1). |
| `shade_region` | Same region selection; `mode:"flat"` overrides selected face corners with geometric normals, `mode:"smooth"` removes that override and resumes object shading. Other faces retain their existing shading. Positions, topology and origins are unchanged. |
| `retriangulate_region` | Same region selection; requires one consistently wound planar patch with one simple boundary. Triangulates polygons and flips internal diagonals when the minimum quality of the two affected triangles improves. Preserves every existing vertex and the boundary. Up to 64 improvement passes; not a globally optimal remesher. |
| `inset_region` | Same region selection plus positive `distance`: adds a coplanar support ring inside a triangulated or concave cap. Preserves all existing positions and the outer boundary. Currently requires one simple boundary and no interior vertices. Collapsing, crossing or invalid offsets reject atomically; reduce the distance for tight corners. |

Use `"profile":{"ellipse":{"radii":[0.13,0.088],"sides":12}}` for a centered sweep cross-section sampled in local U/V coordinates. Radii must be positive and sides must be 3â€“64.

Sweep paths can also be generated from compact descriptors:

| Descriptor inside `path` | Sampling |
| --- | --- |
| `"line":{"start":[0,0,0],"end":[0,3,0],"segments":24}` | Straight line with evenly spaced rings. |
| `"bezier":{"start":[0,0,0],"controls":[[0,1,0],[0.2,2,0]],"end":[0.6,3,0],"segments":24}` | Uniform parameter steps. Use one control point for a quadratic or two for a cubic. |
| `"spline":{"points":[[0,0,0],[0.3,1,0],[-0.3,2,0],[0,3,0]],"segments_per_span":8}` | Uniform Catmullâ€“Rom spline through every waypoint, with the same sample count per span. |

Generated paths include both endpoints and support up to 4096 segments in total.
Use `scale_keys:[[t,u,v],...]` in place of `scales` with any sweep path. Keys use strictly increasing normalized ring indices from 0 to 1 and positive scale factors. Scales interpolate linearly between keys and hold the nearest key outside that interval. For example, `[[0,1.55,1.55],[0.15,1,1],[1,0.45,0.45]]` creates a flared base and a tapered tip.

`radial_profile` also accepts a function in the `profile` field:

```json
{"command":"radial_profile","axis":"Y","profile":{"taper":{"range":[0,3],"offsets":[0.25,-0.1],"ridge":{"amplitude":0.06,"cycles":8}}}}
```

Offsets are additive in mesh units and interpolate linearly over the axial range relative to `center`. The optional ridge adds a raised cosine that starts and ends at zero in each cycle. Amplitude must be nonnegative and cycles must be an integer from 1 to 4096. The function moves selected vertices within the range. Add enough rings to resolve each ridge before applying it.

For openings, supply each inner contour in `holes`. Each hole must be strictly inside the outer contour. Touching, overlapping, and nested holes are rejected. Either winding is accepted, with up to 32 holes and 1,024 total profile points. The caps leave the openings clear, and each hole receives its own inner walls. An optional generator UV layout gives each contour a separate strip within the side region.

```json
{"command":"extrude_polygon","name":"Window wall","axis":"Z","depth":0.24,"points":[[0,0],[3,0],[3,2.4],[0,2.4]],"holes":[[[0.9,0.8],[2.1,0.8],[2.1,1.75],[0.9,1.75]]]}
```

**Vector contour handoff**

Query the editable shape with atk-vector `{"command":"contours","id":"sensor-enclosure","tolerance":0.05}`. For a solid outline, use one closed, non-hole contour from `result.contours`. Keep the vertices in their returned order and omit a duplicate closing point. If the source has holes, pass their rings separately in `holes` and leave bevel at zero.

For the 64 Ã— 42 mm enclosure example, the Vector bounds run from `[8,8]` to `[72,50]` with center `[40,29]`. One artboard unit is one millimeter. To extrude along Mesh's +Y axis, convert Vector `[x,y]` to Mesh profile `[(29-y)*0.001,(x-40)*0.001]`. This centers the profile, reverses the artboard's downwards Y, and converts to meters. For `axis:"Y"`, the profile pair is ordered as world `[Z,X]`.

Build the Mesh request from the saved Vector command reply:

```python
import json
from pathlib import Path

reply = json.loads(Path("vector-contours-reply.json").read_text(encoding="utf-8"))
contour, = reply["result"]["contours"]
if not contour["closed"] or contour["hole"]:
    raise ValueError("Expected one closed outer contour")

points = contour["points"]
if points[0] == points[-1]:
    points = points[:-1]

mesh_points = [[(29 - y) * 0.001, (x - 40) * 0.001] for x, y in points]
command = {
    "command": "extrude_polygon",
    "name": "Enclosure base",
    "axis": "Y",
    "depth": 0.014,
    "points": mesh_points,
}
print(json.dumps(command))
```

Send the generated JSON to the Mesh editor. Pass the returned object ID to `inspect_region` as `object` and check `result.bounds`. The expected bounds in meters are `[-0.032,0,-0.021]` to `[0.032,0.014,0.021]`, so the base has a 64 Ã— 42 mm footprint and a 14 mm extrusion height. Resolve units and axis order before exporting if those dimensions differ.

A small rectangular panel example uses a bevel of 0.02, below half its 0.065 depth (0.0325):

```json
{"command":"extrude_polygon","name":"Practice panel","points":[[-0.5,-0.5],[0.5,-0.5],[0.5,0.5],[-0.5,0.5]],"axis":"Z","depth":0.065,"bevel":0.02,"bevel_segments":3}
```

Region growth uses absolute plane `tolerance` (default `1e-8` world units) and compares all faces against the seed plane, avoiding cumulative drift. Geometry repairs return source/result face IDs, created/removed IDs and edge-flip counts. Reused IDs identify replacement faces, not unchanged diagonals. Uniform flat overrides propagate through these region repairs; mixed overrides must be resolved first. `mesh.flat_faces` stores optional face IDs in native projects and participates in undo/redo, scope checks and validation. Deleted face IDs are removed from this set; unrelated new faces follow object shading by default. Legacy projects without the field retain their appearance.

For an embossed cap, diagnose first, repair triangle quality if needed, preserve its flat shading, then compare shaded and normal captures:

```json
{"command":"inspect_shading","object":6,"face":54060,"coplanar":true,"limit":8}
{"command":"retriangulate_region","object":6,"face":54060,"coplanar":true}
{"command":"shade_region","object":6,"face":54060,"coplanar":true,"mode":"flat"}
```

Obtain seed IDs from the current mesh or a capture. Normal deviation is expected on curved surfaces, so it is a diagnostic rather than a mesh-validity failure. Triangle quality is `4âˆš3 Ã— area / sum(edge_lengthÂ²)`, from 0 (degenerate) to 1 (equilateral); fan triangles are measured for polygons. Narrow outlines can legitimately retain low-quality triangles. A support ring is an alternative that confines interpolated bevel shading to a narrow perimeter strip without a flat override. These repairs do not perform general remeshing or global self-intersection checks.

**Moulded hardware.** Use `mold_panel` for rounded housings with blind recesses or through slots. Center is on the rear plane. Size axes cycle after the extrusion axis (default Y). Bevel gives independent rear and front widths. Set segments per quarter turn (1 to 16), subdivisions (0 to 3 doublings of curved profiles), support loop spacing and smooth front taper inset. Groove takes [axial position, width, inset].

```json
{"command":"mold_panel","name":"Escutcheon","axis":"Z","size":[60,38],"depth":6,"radius":5,"bevel":[0.6,1.2],"support":0.3,"taper":0.5,"groove":[2,0.7,0.4],"features":[{"center":[0,5],"size":[40,5],"radius":2.5,"sink":[0.4,0.4]},{"center":[0,-7],"size":[6,6],"radius":3,"depth":3,"clearance":0.15,"sink":[1,1]}]}
```

Features use local centers and finished opening size. Clearance expands each side. Omit depth for through cuts. Sink gives radial widening and axial depth. Keep mouths inside the narrowest section. Use equal width and height with half-width radius for circular sockets. Panels use area and angle weighted normals. Use `shade_smooth` with `area_weighted:true` and angle in degrees for other objects. Legacy objects retain angle weighting.

Revolve profiles contain `[radius,height]` points and/or sampled arcs, for example:

```json
{"command":"revolve","name":"Sphere","segments":128,"profile":[{"arc":{"center":[0,0],"radius":1,"start":-90,"end":90,"steps":96}}]}
{"command":"shade_smooth","object":2,"angle":55}
```

Adjacent coincident samples merge. Solid profiles start and end on the axis, with no intermediate axis crossings; `closed_profile:true` closes an annular cross-section away from the axis. Order profiles counterclockwise in radius/height coordinates. Limits are 1,024 profile samples and 150,000 generated vertices. The right-handed radius basis starts on the next cyclic axis and rotates toward the following one (Y: Z toward X; Z: X toward Y). `center` places geometry; `origin` independently sets the exported pivot. The example appends to the initial cube; use actual object/vertex IDs returned by the tool.

These operations use document rollback, object scope guards, undo/redo, compact replies and workspace recording. Face degeneracy is tested relative to local scale, allowing valid small triangles in dense cuts while rejecting collapsed or nearly collinear faces. Use `solid_boolean` for closed solids and `subdivision_surface` for editable cages. Their recipes regenerate explicitly. The CLI response timeout is 120 seconds for dense operations.

## Editable solids and subdivision

Build the sources first. Use their returned object IDs on the next command. A derived solid or subdivision surface gets its own object and saved generator recipe. Use `region` to give the result a stable name. In an existing destination, use `object` and an explicit `mode` as with lofts and sweeps.

| Command | Inputs and behavior |
| --- | --- |
| `solid_boolean` | Supply `base`, `tools` (1 to 64 distinct IDs) and `operation` (`union`, `difference` or `intersection`). A new result gets a unique name unless you supply `name`. To target a distinct existing object use `object` and `mode`. Inputs remain intact by default. Set `consume_tools:true` for disposable cutters. The edit keeps the base, removes only the listed tools and returns `operation.consumed_tools`. Include all linked copies of a consumed master in any order. A surviving copy rejects the entire edit. Undo restores the cutters. The result has no replay recipe, so retain tools when using `regenerate_component`. Chain operations by using the returned `operation.object` as the next base. Combines closed, outward-wound solids in tool order and reports the volume in cubic mesh units. An empty result rejects the edit. Each triangle inherits its source face material and interpolated complete UVs, including cut walls from the tool. Paint geometry with vertex colors or skin weights after the boolean. |
| `subdivision_surface` | `source`, optional `levels` (1â€“6, default 1), and optional `creases:[[a,b],...]` using source edge IDs. Evaluates Catmullâ€“Clark quads up to one million output faces. Boundaries and explicit creases follow the crease rule, and three sharp edges pin a corner. Carries complete face UVs across seams with linear interpolation, material assignments, vertex colors and up to four normalized bone influences. |
| `regenerate_component` | `object`, `region`, optional `overrides` containing generator arguments. Re-evaluates the saved recipe from current source geometry. The region name and component ID survive. New topology gets fresh IDs. Same-generator primitive replacements transfer UVs, materials, flat faces, paint and weights when ordered face connectivity matches. The reply reports `finish_transferred` for that case. Generated booleans and subdivision derive their finish from the current sources. |
| `uv_unwrap` | Select an `object`, `faces`, or named `region`. Optionally pass `seams:[[a,b],...]`, square atlas `resolution` (16â€“4096, default 1024), and `padding` in pixels (default 2). Creates charts and packs them into 0â€“1, respecting material boundaries. Returns chart count and texels per mesh unit. Geometry and face IDs survive. UV changes affect existing texture placement. |
| `uv_pack` | Same scope, resolution and padding. Repacks existing complete UV islands. If a folded polygon requires a seam across its interior, split the polygon first. |

For example, with housing 1 and a cutter 2, run:

```json
{"command":"solid_boolean","base":1,"tools":[2],"operation":"difference","name":"Vented housing","region":"vented"}
```

Use the returned destination ID on subsequent commands. For example, if the result is object 3, inspect it using `{"command":"capture","solo_objects":[3]}`. Move the cutter or edit the source, then send `{"command":"regenerate_component","region":"vented","object":3}`. For a preview, run that edit in a transaction with `commit:false`. If a downstream generator uses the result, regenerate it next or put both generator steps in a named construction.

To compare subdivision levels, create a named result at level 1, inspect the silhouette, and regenerate with `overrides:{"levels":3}`. Apply manual finishing to the sources when it needs to survive a rebuild. Use the existing workflow checks and `{"command":"export","format":"glb","solo_objects":[3]}` to deliver the result. GLB accepts the same solo/hide object and collection filters as capture.

**Resize a finished assembly.** `stretch_band` takes `axis`, increasing world-coordinate `span:[min,max]`, and signed length `delta`. Vertices within the span stretch linearly about its center. Each side moves rigidly by half the length change. Use `object` for one body or `objects:[...]` for several. With `objects`, optional `rigid_groups:[[id,...],...]` translates each hardware assembly by the displacement at its combined bounding-box center. Group the dial, its pointer and tick marks together. UVs, face IDs, bindings and vertex weights survive. Edits act on rest geometry. The command participates in the existing transaction preview, instance and undo workflows.

```json
{"command":"stretch_band","axis":"X","span":[-0.05,0.05],"delta":0.15,"objects":[1],"rigid_groups":[[2,3],[4,5]]}
```

**Bake surface detail.** Assign an unwrapped target its texture, keep the detailed source at the same world position, then run `{"command":"texture_bake_normals","texture":"Finish","source":4,"target":3,"max_distance":0.02}`. The nearest same-facing source hit in either direction along the target shading normal supplies the tangent-space normal. This writes the baked normal on a flat texture. Send it to Materials before layering. Inspect the reported hits and misses. Missed texels get neutral normals. Optional `padding:0..16` dilates successful samples into uncovered texels for filtering.

For a separate PNG, use `bake_surface_map` with the same source, target and distance, `channel:"normal"` or `"displacement"`, and `resolution:1..4096`. Optional `texture` limits the target faces to that assignment. Use CLI `--output detail.png`. Normal PNGs use the native UV convention. Displacement PNGs use linear 16-bit grayscale. Convert a sample code to mesh units with `(code - zero_code) * units_per_code`, using the returned values. This read-only bake leaves the working texture stack and revision intact.

## Export

Use `export_verify` to inspect a saved export. See `objects-origins-and-game-assets` for pivot and format details.

- Use `format:"obj"` for static geometry and named objects.
- Use `format:"fbx"` for static geometry with object pivots.
- Use `format:"stl"` for mesh-only binary STL. It triangulates the scene's rest geometry in world space and converts from Y-up meters to Z-up millimeters. Import using millimeters because STL has no unit metadata. Each facet has a normal. STL omits object names, pivots, materials, UVs, colors, and rig data. Export preserves the mesh's existing shells and does not repair gaps or fuse overlapping objects.
- Use `format:"glb"` for glTF geometry, with skinning and clips when the workspace has a rig. See `rigging-and-animation` for animation details.

```powershell
'{"command":"export","format":"glb"}' | atk-mesh-cli --port 7879 --output model.glb
'{"command":"export"}' | atk-mesh-cli --port 7879 --output model.stl
```

Use `texture_export` to save texture images for the consuming application. Import the result in the intended tool and verify its geometry, transforms, and animation as applicable.

## Objects, origins and game assets

`mesh.objects` maps stable IDs to unique names, world-space origins and owned vertex IDs. Vertices remain authoritative world-space coordinates so existing editing, capture and viewer paths share one representation. Every vertex belongs to exactly one object, and a face cannot span objects. Topology edits inherit ownership; welds and bridges between separate objects are rejected. Add `object` to a mutation to guard other objects' geometry, ownership and origins. `inspect_region` also accepts `object`; omit face/vertex IDs to query the whole object. Object ownership and origins participate in revision checks, save/load and undo/redo. Projects without newer metadata retain version 2 for geometry or version 3 for basic appearance; authored component/construction metadata uses version 6. Legacy version-1 projects gain one object at the world origin.

Set the arch origin at its ground anchor and the gate origin on its vertical hinge line. `object_set_origin` preserves geometry exactly. `object_move` moves the origin with the object. `object_rotate` rotates geometry around that origin, independent of vertex selection. Rotation is baked into the current mesh pose; it does not store an animation track or a separate rest pose. Export the closed pose as the runtime starting pose, then rotate the imported gate object in game code.

```json
{"command":"object_set_origin","object":2,"origin":[-1.42,-2.36,0]}
{"command":"object_rotate","object":2,"value":[0,90,0]}
{"command":"inspect_region","object":2}
```

FBX is written directly in Rust as binary FBX 7.4, without Blender or an Autodesk SDK dependency. It contains separate named mesh nodes, polygon topology, flat or crease-controlled smooth corner normals and origin-relative vertex positions with node translations. Coordinates are right-handed and Y-up; one unit is one meter, recorded in FBX unit metadata. OBJ preserves separate object names but cannot carry the origin transforms.

The exporter covers static geometry, pivots, explicit UVs and vertex colors. Texture image bindings remain in the native project; use `texture_export` to save image files and assign them in the consuming application. Material graphs, skinning, animation tracks and a parent hierarchy are not exported. Engine-specific import settings still need testing in the intended engine. The binary layout reference is [Blender's FBX format documentation](https://code.blender.org/2013/08/fbx-binary-file-format-specification/).

Earlier exports omitted scene/header metadata and empty-container terminators and were rejected by that reader despite importing in Blender. Regenerate older FBX files with the updated exporter. Direct Unity Editor import remains to be retested.

## Joining objects and deleting faces

`object_join` transfers source objects into an existing `target`, preserving all vertex/face IDs, world positions, UVs, vertex colors, texture bindings and per-face flat shading. The target keeps its ID, name, origin and primary collection; collection memberships are combined, and source object records/primary assignments are removed. All resulting vertices are selected. The joined object uses the target smoothing angle. All involved instance links must first be detached with `object_make_unique`, including instances of involved masters. `objects` lists sources only; duplicates are deduplicated. Use `target`, not the single-object `object` scope.

```json
{"command":"object_join","target":2,"objects":[3,4]}
{"command":"delete_faces","object":2,"faces":[123,124],"remove_orphan_vertices":true}
```

Joining combines ownership; it does not weld vertices, bridge gaps, union intersecting solids or remove internal faces. Use `delete_faces` to remove explicit faces, then `weld_coincident` with its expected-count guard if matching vertices should be welded. Inspect before and after each step. No global self-intersection check is performed.

`delete_faces` requires one `object`, a nonempty array of `faces` belonging to it, and explicit `remove_orphan_vertices:true` or `false`. Unknown or foreign IDs reject the entire edit. With `true` it removes only vertices made unused by these faces; `false` retains them for reconstruction. Selection, UVs, vertex colors, texture assignments and flat-face flags are reconciled while surviving IDs, object origin and collections are preserved. Texture resources remain available. It may leave open boundaries or disconnected face fans; inspect topology before subsequent operations that require manifold geometry. Deleting every face of an object outside a transaction is rejected: use `object_delete` for a whole object. Instance masters propagate deletion through the existing linked-instance mechanism; edit a master or make an instance unique before deleting its faces.

Both commands use normal atomic document edits, revision guards, undo/redo, workspace persistence and replay. Discover them in JSON `help` under `geometry_cleanup`.

### Measuring the source mesh

To evaluate limits on demand, send `{"command":"inspect","object":1,"constraints":{"max_triangles":2000,"closed_surfaces":true,"pivot":[0,0,0]}}`. Omit `object` to check the entire mesh. Read each metric, target, measurement and pass result in `constraint_results`. Other supported limits include `max_corners`, `max_uv_corners`, `max_painted_corners`, `max_texture_size`, `thin_features`, `min_wall_thickness`, `clearance` and `protected_volume`.

`inspect` and saved reviews include `source_metrics`. Object and material totals count triangles and authored face corners, including corners carrying UV or color values. Texels per meter is the square root of mapped texture area divided by its corresponding surface area. A null density indicates insufficient mapped surface area. Projection and generator regions are checked per UV corner, including corners moved by later UV edits.

Each connected shell reports boundary and non-manifold edge counts. Fold candidates identify face pairs with a normal change greater than 170 degrees. The overlap scan reports its completeness, tested triangle pairs, and detected contacts. The closed-shell inspection reports inconsistent winding, inward orientation, and unintended overlap within the same closed shell. Declared contact allowances apply to overlap findings. Back-facing pixels and projected feature widths are measured from each capture's camera.

`min_wall_thickness` takes a positive distance in meters. Its report describes the sampling method and coverage. `clearance` accepts `minimum` and the surface selectors `a` and `b`. In an object-scoped inspection, `a` defaults to that object. `protected_volume` accepts the bounds used by `inspect_volume`. `thin_features` accepts a capture `camera`, `threshold_pixels`, and allowed `max_faces` and `max_edges` counts. These depend on the declared camera and resolution.

### Instance scale

`object_instance` accepts an optional `scale` number or three positive factors in master-local axes. Use `{"command":"object_scale","object":2,"value":[2,1,0.5]}` to multiply the placement scale of a linked instance. The instance keeps its master link through save, reload, and later master edits. Captures, viewer geometry, and mesh exports transform its shading normals using the inverse transpose.

## Explicit construction and named components

`sweep`, `loft`, `revolve`, and `extrude_polygon` accept an optional UV layout. Supply normalized side and cap rectangles as `[u_min,v_min,u_max,v_max]` and an optional inset measured in UV units.

```json
{"command":"sweep","name":"Bent tube","profile":[[-0.1,-0.1],[0.1,-0.1],[0.1,0.1],[-0.1,0.1]],"path":[[0,0,0],[0,1,0],[0.4,2,0]],"uv":{"side_region":[0,0,0.75,1],"cap_region":[0.75,0,1,1],"padding":0.01}}
```

U follows the section profile and V follows the sweep or loft path. On a revolution U follows the radius-height profile and V follows the rotation. Closed profiles have distinct UV corners at their seam. Planar end caps share the cap rectangle in two separate islands when both ends are capped. Component recipes retain the target regions for later inspection. During regeneration an explicit UV layout takes precedence over transferred UVs.

For new projects, a polygon or stroke mask supplied while creating a texture layer or defining a named mask starts with zero background coverage. An explicit `fill` overrides the default. Projects loaded from versions 1â€“8 retain the historical full-background default. Layer add and set replies include `coverage`, the mean resolved mask value over the texture, before layer opacity and visibility.

Generating geometry into an existing `object` now **requires** `mode:"append"` or `mode:"replace_region"`. This applies to `object_add_box`, `object_profile`, `extrude_polygon`, `revolve`, `sweep`, `loft` and `quad_strip`. Update older recipes by adding the intended mode. An object ID communicates ownership only. Creating a new named object can omit the mode.

```json
{"command":"extrude_polygon","object":59,"mode":"append","region":"cab_upper","points":[[0,0],[2,0],[2,1],[0,1]],"depth":3.2}
{"command":"extrude_polygon","object":59,"mode":"replace_region","region":"cab_upper","points":[[0,0],[2.1,0],[2,1],[0,1]],"depth":3.2}
{"command":"query_components","object":59,"offset":0,"limit":16,"response":"full"}
```

Use `query_components` with `report:"triangles"` to rank authored components by their triangulated cost. Each row gives the triangle count, percentage of the whole asset, and axis-aligned XYZ dimensions in model units. Filter with `object` or `objects`, and optionally `region` or explicit `faces`. Add `selection:true` to include only faces whose vertices are all selected. The `scope` total counts each matching face once, even when named regions overlap. The `unassigned` total covers matching faces outside all named components. Empty scopes have zero triangles and null dimensions. Results support `offset`, `limit` and `revision`.

```json
{"command":"query_components","report":"triangles","limit":10}
{"command":"query_components","report":"triangles","selection":true}
```

Each generator returns `operation.component_id`, `region`, `mode`, `bounds`, `geometry_counts`, `created_vertices`, `created_face_ids`, and `removed_faces`, alongside its existing generator-specific receipt. Regions have globally unique names; omit `region` to get `component-N`. Existing names require replacement explicitly. The same component ID survives replacement. Query component records with `query_components`; page with `next_offset`, and use `response:"full"` for exact face/vertex arrays and saved recipes. Operation metadata keys/scalar IDs remain visible in compact replies; large arrays still use count/sample/path metadata and `query_record` retrieval.

Replacing a named, detached component removes its faces and newly unused vertices, constructs the replacement, and validates within one undoable edit. Failure restores the original and allocation state. Regions sharing vertices with surrounding surfaces cannot be replaced this way: use connected surface repair instead. Source mesh IDs within the replaced component are retired; geometry outside it stays unchanged. Bound-overlap warnings identify object candidates only, explicitly report surface intersections as unchecked, and never claim that bounding-box contact proves a defect. Run `inspect_defects` for the precise surface checks below.

Authored component records are named face regions, not a promise of one connected solid. They survive ownership joins and track surviving faces plus locally derived topology where correspondence is known. Bridging between different regions can need an explicit region definition for the new connector. Topological connected components are reported independently by inspection. Component/region/construction metadata and intersection allowances use native **project version 6**; versions 1â€“5 still load. Projects without these features retain their previous version. Keep the current tool when editing version 6 projects.

## Connected surface construction

Use `surface_add` to author triangles and quads from scratch or extend an existing open surface. Each `points` entry is a new world-space XYZ position or an existing vertex ID belonging to the destination object. Polygon corners are zero-based indices into that array. Use `name` to start an object, or supply `object` and `mode:"append"` to reuse its boundary vertices. The reply returns the vertex IDs in point order, new face IDs, and the added triangle count. Every point must be used. Faces must be convex in projection, and valid warped quads are preserved. Shared edges must have opposite winding and at most two faces.

```json
{"command":"surface_add","name":"Lid surface","points":[[0,0,0],[1,0,0],[1,1,0.1],[0,1,0]],"polygons":[[0,1,2,3]]}
{"command":"surface_add","object":1,"mode":"append","points":[3,4,[0,2,0],[1,2,0.1]],"polygons":[[0,3,2,1]]}
```

Request `response:"full"` when you need the complete point-to-vertex mapping for a seam. Compact replies may return a sample of long arrays.

### Build and revise an eyelid strip

For box modelling on an unpainted, unrigged cage without UVs or face overrides, use `insert_edge_loop` with object and edge [a,b]. The cut follows opposite quad edges and stops at open boundaries. Factor defaults to 0.5 from a to b. Use `extrude_cage` with object, faces, delta and/or positive XYZ scale to add walls while retaining the selected cap face IDs. Optional center sets the pivot. Set seam_x on an open half to keep the X=0 seam open. A fixed_edge hinges a nose extrusion and leaves triangular ends. Use `mirror_weld` with object to reflect a half cage through X=0 and share seam vertices. Capture the result and undo to continue working on one half. Check the result for intersections.

On an existing surface use `inspect_patch` on a disk of faces or a named region. Pass the same selection and ordered boundary to `replace_patch` with `"opening_guides":["socket","fold","rim"]`. Use closed curves ordered outside in. Each perimeter vertex maps to a point on each guide along a ray in the average boundary plane from the innermost guide centre. All loops must be visible radially from that centre. Keep each sampled row strictly inside the previous row. Each guide adds one quad per boundary edge, up to 4096 quads. The outer edges stay shared. The result includes ordered `rings` and the final open `opening_boundary`. Check the result obliquely for folds and remap replaced UVs before finishing.

When the rim, thickness, fold and socket rows are known together, pass all four in one `quad_strip` request with `sections`. Use 2–256 equal-length rows with at most 16,384 points total. The result returns one ring per row. Intermediate rings belong to both adjacent strips. Set `closed:true` to wrap each row around the eye. For separate edits, reuse the last returned ring as shown below.

Establish the canthi (inner and outer corners), aperture, and eye depth in front and profile. Author the rim and surrounding lid fold around that aperture before building the brow or cheek. The small upper-lid sample below uses +X across the lid, +Y up, and +Z toward the viewer. It demonstrates a strip join, with proportions to adapt to your own head.

```json
{"command":"quad_strip","name":"Upper eyelid","sections":[[[-0.018,0,0.005],[0,0.007,0.012],[0.018,0.001,0.005]],[[-0.020,0.003,0.004],[0,0.011,0.011],[0.020,0.004,0.004]]],"response":"full"}
```

On an empty project the resulting object is 1 and its outer row is `[4,5,6]`. In a populated project, use `operation.object` and the last entry of `operation.rings`. Use that row as the first section of the next strip so both strips share the same edge IDs. `sections` accepts XYZ points and existing vertex IDs in either row, pairing corners by index. Quads can be warped if convex in projection. Use `closed:true` for a full ring. Compared with `contours` and `loops`, `sections` supports new and existing vertices in the same operation.

```json
{"command":"quad_strip","object":1,"mode":"append","sections":[[4,5,6],[[-0.023,0.009,0.001],[0,0.018,0.009],[0.023,0.010,0.001]]],"response":"full"}
{"command":"transaction","job_id":"preview-lid-corner","commit":false,"preview":{"yaw":0,"pitch":10,"width":480,"height":340,"zoom":8000,"center":[0,0.009,0]},"commands":[{"command":"move_vertices","object":1,"validate_faces":true,"offsets":[{"vertex":3,"delta":[0.0005,0.0005,0]},{"vertex":6,"delta":[0.0004,0.0003,0]},{"vertex":9,"delta":[0.0002,0.0001,0]}]}]}
```

Run the preview, compare clay and topology at fixed cameras, then commit the same edit against the preview's base revision. Existing face IDs and adjacency survive the move. Apply the same pattern to a cuff by ordering both closed sections around the wrist and reusing the sleeve opening IDs. For a change to connectivity inside a fixed perimeter, use `inspect_patch` and `replace_patch` instead. For eye corners where loops diverge or terminate, author the transition explicitly with `surface_add`.

### Review the join

To build the strip directly from two Form Guides, give the guides matching directions and align their starting landmarks. `segments` counts edge spans per row. A single count gives both rows equal density. A pair allows a density change. Each zero-based index in `reductions` starts three consecutive spans on the denser row that join one span on the coarser row. The groups must be disjoint and must finish before or at the end of the row. For example, this strip redirects four spans between the socket and cheek using two pairs of three- and five-edge junctions.

```json
{"command":"quad_strip","name":"Orbital transition","guides":["socket","cheek"],"segments":[16,12],"reductions":[2,10],"response":"full"}
```

With two compatible guide rows, omit `segments` to reuse a supplied boundary count or estimate a low-density strip from 3D length and row separation. The estimate uses up to 64 spans. The first guide or existing boundary stays ordered. The other uniform row can reverse or rotate to reduce connector length. Read `correspondence`, `rings` and open-row `endpoint_pairs` from a transaction preview. To resolve a tie, align starts and directions and give explicit counts. Landmark sampling always keeps authored order. A measuring section or separable contact must stay out of the strip.

On an existing disk use `preview_patch` with `object`, `faces` and nested closed `opening_guides` in outside-in order. Inspect the proposed polygons and radial correspondence. The first ring is the fixed perimeter. Each successive ring shares its sample indices. The inner ring stays open. The returned `apply` request includes the revision and boundary. A radial opening requires all loops to be visible from the inner perimeter's length-weighted centre.

Each correspondence row measures the greatest distance from a guide sample to its generated ring in model units. A deviation above 5% of the maximum sample radius triggers a warning. Check your own tolerance even without a warning. For a sharp aperture use `guide_sampling:"landmarks"` with one control per boundary vertex in matching order and winding. A shifted start can fold the connecting quads and is rejected when a projected corner turns back. The operation opens the selected patch only.

For a later local correction, preview an open steering guide on an even disk. Inspect `anchor_distances` and supply `anchors:[start,end]` for an ambiguous pair of opposite perimeter vertices. Commit `reroute_edge_flow` through a transaction with `guards.preserve_openings:true` to reject changes to any open edge, direction or endpoint position. This strict guard also rejects deliberate extensions. Use it after building the opening.

For unequal spacing around a corner, set `guide_sampling:"landmarks"`. This uses each named guide's authored points in order, including for splines, before optional snapping. Provide one point per segment on closed guides, one more on open guides. The default `uniform` distributes vertices by arc length. Existing boundary IDs always retain their positions.

To extend the strip, pass `operation.rings[1]` as the first entry in `guides`, followed by the next guide name, and append to the same object. Optional `snap_object` projects new vertices onto the nearest surface of a blockout and preserves the shared row. For patch replacement on curved surfaces, set `curved_quads:true` to allow quads that are convex in projection while keeping the perimeter fixed.

Use one saved camera for clay and topology so you can compare shading and edges at the same angle. Set `visibility.solo_objects` to the participating objects and `defects.objects` to the same scope. Use front and profile views for eyelid depth and a three-quarter view for its transition into the brow and cheek. When the defect scan is incomplete, narrow the scope with `inspect_defects` and explicit face IDs. A clean scan does not assess the shape or edge flow.

```json
{"command":"review_define","name":"Lid join","view":{"yaw":0,"pitch":10,"width":480,"height":340,"zoom":8000,"center":[0,0.009,0]},"visibility":{"solo_objects":[1]},"wireframe":true,"defects":{"objects":[1]}}
{"command":"review_run","name":"Lid join"}
```

| Command | Input and behavior |
| --- | --- |
| `query_boundaries` | `object`, optional pagination. Returns ordered closed boundary loops and branching vertices. These are boundary loops, unlike the regular quad-ring traversal in `inspect_loop`. |
| `bridge_loops` | `object`, `loops:[[vertex IDs],[vertex IDs]]`, optional `offset`. Both closed boundaries must be disjoint and equally sized. Winding is oriented against existing faces; valid planar convex quads are chosen by shortest correspondence unless offset is supplied. `reverse:true` explicitly reverses the second oriented loop; invalid winding then fails validation. |
| `create_face` | `object`, ordered `vertices:[...]`. Fills one existing planar, simple closed boundary, including concave boundaries. Winding follows adjacent faces. No invented UVs or texture binding. |
| `dissolve_region` | `object`, `faces:[...]` or `region`. Combines a connected, consistently wound planar patch with one boundary and no holes into an n-gon, retaining the lowest face ID and boundary vertices. |
| `dissolve_edges` | `object`, `edges:[[a,b],...]`. Dissolves the requested internal two-face edges sequentially. The patch must be planar. The retained face supplies the shading. Incompatible texture or UV assignments clear the merged face mapping and set `needs_uv_remap`. Newly unused interior vertices are removed. |
| `extrude_polygon` | Existing fields plus `closed_profile` (default true), `cap_start`/`cap_end` (default true for closed profiles). Disable caps to make an open shell. `closed_profile:false` extrudes a polyline to a quad ribbon, needs at least two points, forbids caps and requires bevel 0. |
| `loft` | `contours:[[[x,y,z],...],...]` or `loops:[[existing vertex IDs],...]`; compatible counts, 2..256 sections, `closed:true` by default. Produces quads between matching indices. Optional `cap_start`/`cap_end` default false. Caps need planar closed contours. |
| `quad_strip` | Same paired inputs as loft, exactly two contours, `closed:false` by default. Useful for an inner wheel-opening contour and its outer arch contour. Existing-ID loops reuse vertices rather than overlapping a new shell. |
| `sweep` | Existing profile/path inputs plus `side_faces:"triangles"` (default) or `"quads"`, and `cap_start`/`cap_end` (default true). Quad output rejects warped or nonconvex sides; choose triangles or additional sections deliberately. |
| `bevel_edges` | `object`, `edges:[[a,b],...]`, positive `width`, `segments:1..32`. Use `corner_mode:"isolated"` for vertex-disjoint convex manifold edges with three incident faces at each endpoint. Use `corner_mode:"rim"` for the complete perimeter of one convex planar cap with perpendicular side edges. The shared corner rings keep the rim watertight. A single segment makes a chamfer. |

With two explicit `contours`, `loft` accepts `"interpolation":{"type":"linear","segments":8}` to generate nine sections including the endpoints. Set `type` to `smoothstep` to concentrate sections near the endpoints. Both modes interpolate corresponding XYZ coordinates and produce the same overall shape with different ring spacing. Segments must be 1â€“255 and the output is limited to 150,000 vertices.

For draped cloth or other curved subdivision cages, use `"side_faces":"warped_quads"` on `loft` to preserve one quad per span. Follow the folds with matching contour indices and run the rows across the direction of bending. As with `surface_add`, each span must have distinct corners and be convex in projection. Correct crossed or collapsed spans at the source. Default `"quads"` and all caps still require planarity. For explicit triangulation, use `"side_faces":"triangles"` on `loft`. Corresponding points still connect by contour index. `"side_diagonal":"forward"` connects index `i` on the earlier contour to index `i+1` on the next contour. `"backward"` connects index `i+1` on the earlier contour to index `i` on the next contour. Forward is the default for triangle sides. Review the result in topology mode and use `inspect_defects` to check for surface intersections.

Loft/strip correspondence is the caller's contour order; it never guesses an offset or reverses individual contours. Quads must be planar, convex and nondegenerate. Existing-loop winding must match adjacent surfaces. Bevel strips and other new faces have no automatic UV unwrap or texture assignment; review affected UVs after topology edits. These commands do not perform solid unions or global intersection repair.

## Repair transactions

`transaction` with `commands:[...]` runs 1..128 native document edits against a temporary document. Use `commit:false` to preview or `commit:true` to validate and commit in one request. Intermediate topology may be open or invalid. The completed mesh must pass topology validation and the requested guards. A commit makes one undo entry. Reset/load, history, resource, query, export and capture commands are excluded. Ordinary `--batch` remains sequential and non-atomic.

A successful preview returns a `preview_id` and its base `revision`. After reading the evidence, send `{"command":"transaction","commit":true,"preview_id":"ID_FROM_PREVIEW","revision":42}` with the returned revision. This commits the already validated mesh using its original guards and skips rerunning edits, diagnostics, and renders. The editor keeps one candidate in memory. A successful newer preview replaces it, and a revision change, commit, or editor restart requires a fresh preview. Pass commands and guards in the preview request.

```json
{"command":"transaction","commit":false,"commands":[{"command":"object_join","target":2,"objects":[3]},{"command":"delete_faces","object":2,"faces":[123,124],"remove_orphan_vertices":false}],"guards":{"max_displacement":0,"protected_objects":[4],"no_new_components":true,"no_new_defects":true},"camera":{"yaw":30,"pitch":15,"zoom":100,"width":800,"height":600}}
```

The reply reports exact added/removed/moved vertex IDs, added/removed/changed faces, operation receipts and before/after defect reports. With `camera`, it also produces a normal SVG artifact: green new/changed surfaces, red removed/old surfaces, amber vertex displacement. It is a wire overlay without occlusion, not an accuracy assessment. Review it, then send the same transaction with `commit:true` and the current `revision` as a stale-state guard.

Supported guards: `max_displacement` (surviving vertex IDs only, world units), `protected_objects:[IDs]`, `protected_regions:[names]`, `no_new_components:true` (total and within surviving objects), `no_new_defects:true`, and `protected_volumes:[{min:[...],max:[...],objects:[...]}]`. Volume queries can use explicit faces or named regions. Protected object geometry/ownership/origin and protected region vertices/faces must survive unchanged. Use a protected volume for spatial protection against newly created geometry. Unknown guard names and malformed flags fail. The defect guard requires complete, untruncated before/after reports and respects only explicitly recorded pair allowances.

## Independent defect diagnostics

Default `inspect` reports topology and explicitly labels geometry intersections unchecked. `inspect_defects` performs separate triangle-surface checks; optional `object`, `objects`, `faces` or `region` narrows surface checks. Topology summarizes the whole document. Its `geometry` fields independently report `detected`, `not_detected`, or `incomplete` for duplicate surfaces, coplanar overlaps, self intersections and inter-object intersections. `complete:false` means a pair budget stopped the scan; it must never be interpreted as clean.

```json
{"command":"inspect_defects","object":59,"limit":32,"offset":0,"max_pairs":250000,"tolerance":0.00000001}
{"command":"measure_clearance","a":{"region":"cab_upper"},"b":{"region":"cargo_interior"}}
{"command":"inspect_volume","objects":[59],"min":[-1,0,-1],"max":[1,2,1]}
{"command":"intersection_allow","regions":["front_arch_left","cab_upper"],"reason":"Designed attachment overlap at the arch mounting seam"}
```

Findings include object and face IDs, a world-space location, an intentional flag/reason and limitations. Record allowances for exactly two `faces` or two named `regions`, never a global ignore. Region allowances follow stable component IDs across replacement; deleted face/region allowances are retired. Findings remain visible when intentional. Topology separately reports boundary loops, nonmanifold edges and connected components, including loose vertices. Duplicate faces compare positions even when vertex IDs differ. Coplanar overlap uses projected triangle clipping; noncoplanar contact uses segment/triangle intersections with ordinary shared-edge/vertex contacts excluded within an object. AABB overlap is only the broad phase. Adjacent objects touching are still reported so callers can assess intent.

`measure_clearance` computes unsigned minimum triangle-surface distance with face pairs and closest locations; it is not a signed solid-volume separation. Regions must be nonempty and within a 2,000,000 triangle-pair budget. `inspect_volume` clips triangles against an axis-aligned protected box, includes touching, and checks center-point parity containment for complete closed objects. Open/partial regions explicitly lack a solid-inside interpretation. These are floating-point polygon/triangle diagnostics, not exact CSG, material displacement or collision simulation. Near-coplanar flicker is detected only within the supplied coplanarity tolerance. Arbitrary solid containment is not checked by `inspect_defects`.

Surface findings are paged with `next_offset`; `max_pairs` defaults 250,000 and is limited to 2,000,000. Scans also stop at 8,192 distinct findings and report incomplete. `response:"full"` gives exact arrays; default bounded topology metadata can be expanded with a full query. Inspect both completeness and the selected scope before asserting a clean result.

## Regions and reusable construction

`region_define {name,faces:[...],object?}` names an explicit existing face region. `region_remove {name}` removes only the label. `select_region {region,object?}` selects its vertices. Face-oriented editing/query commands such as `delete_faces`, `dissolve_region`, `shade_region`, UV operations and `texture_assign` accept `region` instead of manual face lists. `mesh_region` is an equivalent explicit selector; use it with `uv_project` when its existing numeric `region:[u0,v0,u1,v1]` also specifies an atlas rectangle. Selection transforms use `select_region` first. Region names are global to the native project and resolve to saved face IDs; they do not search by visual proximity.

`select_related {object,kind,...}` supports `component` from seed `vertices`/`faces`, `boundary_loop` with an index from `query_boundaries`, `adjacent_faces` with `faces` and `rings:1..64`, `coplanar_patch` with one seed face and optional tolerance, and `mirrored` with faces/vertices plus `axis:"X"|"Y"|"Z"`, optional plane coordinate and tolerance. Mirrored lookup returns explicit vertex pairs and rejects missing/ambiguous matches. It selects an existing counterpart; it never silently creates or deforms one.

```json
{"command":"construction_define","name":"cab","parameters":{"width":2.0,"rake":0.2},"steps":[{"command":"extrude_polygon","object":59,"mode":"append","region":"cab_upper","points":[[0,0],[2,0],[{"parameter":"rake","scale":-1,"offset":2},1],[0,1]],"depth":{"parameter":"width"}}]}
{"command":"construction_apply","name":"cab","parameters":{"width":2.2,"rake":0.3}}
```

Definitions contain numeric parameters and 1..64 generator steps with explicit object, append mode and distinct region names. Parameter descriptors evaluate `parameter * scale + offset` recursively in command data; omitted scale/offset mean 1/0. `construction_apply` regenerates all dependent steps in recorded order as one atomic edit, initially appending each missing region and subsequently replacing it. Failed parameters/construction restore everything. All participating steps share the same parameter values. Manual details within replaced regions are deliberately replaced; details sharing vertices require surface repair instead. This is an explicit recorded construction recipe, not an inferred constraint solver or unrestricted scripting language. Query parameter plans with paged `query_constructions` and generated face records with `query_components`; use `response:"full"` for exact saved data.

## Export verification

Define the same preset in each workspace to compare variants at identical world-space scale. `standard_views:true` adds front, side, top, three-quarter, and intended-camera material captures. All inherit the fixed center, projection scale and resolution from `view`.

```json
{"command":"review_define","name":"asset","view":{"width":800,"height":600,"center":[0,3,0],"zoom":75,"yaw":35,"pitch":12},"standard_views":true,"export":{"format":"glb"}}
{"command":"review_run","name":"asset"}
```

An optional `export` object passes the format and options to the exporter during the review. The report includes the source revision, preset version, options, artifact hash, source measurements, and findings from inspecting the exported bytes. Static GLB geometry is reimported in memory. OBJ and STL record pivot limitations.

To check an existing workspace file, send `{"command":"export_verify","path":"exports/asset.glb"}`. This validates the file and reports its settings. Add `"baseline":"source"` to compare against a fresh export of the current revision, optionally supplying `"export":{"format":"glb","merge":"all"}`. Alternatively, pass a workspace-relative verification receipt or review report path as `baseline`. A receipt with `status:"failed"` identifies the invalid structure or mismatched field.

Check runtime mesh and material primitive counts separately from export validity. For GLB, read `observed.meshes` and `observed.primitives` in the verification receipt and compare them with the asset budget. When a target runtime is available, check its imported mesh and material submesh counts as well. An export consolidation can reduce mesh count while material groups still produce separate primitives. Record the counts and any budget findings alongside the receipt.

## Saved reference reviews

`review_define` stores a named preset in `workflow.json` and freezes the resolved camera and resolution. Supply a registered `reference` and optional crop to request a comparison overlay. Omit the reference for native model reviews against a written brief. Optional `visibility` accepts hide/solo object and collection lists. Optional `dimensions`, `clearances` and `protected_volumes` arrays save up to 64 checks each.

```json
{"command":"review_define","name":"cab-side","reference":"resource-1","view":{"yaw":90,"pitch":0,"zoom":100,"width":800,"height":600},"dimensions":[{"name":"upper cab","region":"cab_upper"}],"clearances":[{"name":"cargo gap","a":{"region":"cab_upper"},"b":{"region":"cargo_interior"},"minimum":0.05}]}
{"command":"review_run","name":"cab-side"}
{"command":"review_define","name":"operator-approach","view":{"projection":"perspective","position":[3,1.7,4],"target":[0,1.3,0],"fov":42,"width":1000,"height":700},"wireframe":false,"defects":false}
{"command":"review_run","name":"operator-approach"}
```

One `review_run` produces a neutral PNG and a report with the mesh revision, preset version, fixed camera and requested measurements. Set `wireframe:false` for a shaded-only view or `tessellation:true` to review how a surface triangulates. Pass `defects:false` to skip the surface scan or `defects:{"objects":[2,3]}` to scope it to those objects. Single-camera presets include the topology view and full-model defect scan by default. Named-camera presets enable these outputs on request. Reference presets also produce a silhouette overlay and track the reference content hash. Use `query_reviews` to list presets, filter by exact `name`, or pass `object` for presets that solo the object or its collection. Use `review_update` to change a preset. Runs reject inline camera overrides and changed reference contents. Presets survive reopening.

Use `views` for one to eight named cameras in a single preset. Choose unique labels of up to 48 characters using ASCII letters, digits, spaces, hyphens, underscores or periods. All views share the preset's visibility. For example, substitute your boot's object ID and frame the cameras in workspace coordinates:

```json
{"command":"review_define","name":"boot-shape","visibility":{"solo_objects":[1]},"wireframe":false,"defects":false,"views":[{"name":"Outer side","view":{"projection":"perspective","position":[3,0.4,0],"target":[0,0.4,0],"width":400,"height":400}},{"name":"Front quarter","view":{"projection":"perspective","position":[2,1,2],"target":[0,0.4,0],"width":400,"height":400}},{"name":"Rear quarter","view":{"projection":"perspective","position":[2,1,-2],"target":[0,0.4,0],"width":400,"height":400}}]}
{"command":"review_run","name":"boot-shape"}
```

Read the `contact_sheet` image to compare the labeled views side by side, or open an individual `view_1`, `view_2`, or `view_3` artifact. Run the same preset after an edit to repeat the frozen cameras. Retain a useful run with `resource_add` and the run's trace.

## Removing disconnected parts

`object_delete_components` removes complete vertex-connected components inside one object, preserving surviving IDs, origin and collection membership. Supply seed `vertices:[ids]` and required `expected_vertices` for the total expanded deletion; a count mismatch, foreign seed, or attempt to empty the object fails atomically. Multiple seeds in the same component are deduplicated. Selection and flat-face overrides are cleaned up; deletion participates in undo, workspace saves and replay. Use `object_delete` for a whole object.

```json
{"command":"object_delete_components","object":35,"vertices":[6981,7001],"expected_vertices":40}
```

## Collections

Collections are flat, named sets of object IDs with overlapping membership. Workspace saves, undo/redo and replay retain them. They do not introduce parenting, shared transforms or FBX hierarchy; object origins and exports keep their existing meaning.

```json
{"command":"collection_create","name":"ceiling","objects":[67,68,69,70]}
{"command":"collection_update","collection":1,"objects":[67,68,69,70,98]}
{"command":"query_mesh","kind":"collections","limit":16}
{"command":"query_mesh","kind":"objects","collection":1,"limit":16}
{"command":"query_mesh","kind":"vertices","collection":1,"limit":32}
{"command":"inspect_region","collection":1}
{"command":"object_move","collection":1,"value":[0,0.1,0]}
{"command":"shade_smooth","collection":1,"angle":45}
{"command":"select_collection","collection":1}
{"command":"capture","mode":"collection_ids","solo_collections":[1]}
{"command":"compare_reference","reference":"resource-1","hide_collections":[1]}
{"command":"collection_delete","collection":1}
```

`collection_update` can rename via `name` and replaces membership via `objects`. For lean membership changes, use `add_objects:[ids]` and/or `remove_objects:[ids]` instead of sending the whole set; do not combine these with `objects`. Empty collections are allowed. Deleting a collection preserves objects; deleting an object removes memberships. Duplicates inherit memberships and primary collection. Unknown IDs, duplicate/empty names and invalid primary memberships fail atomically. Queries return counts and paginated records. Collection records provide a member-query command rather than dumping membership or geometry.

Direct collection targeting supports `query_mesh` (objects, vertices, faces, selection), `inspect_region`, `select`, `move_in_view`, `object_move`, `object_rotate` and `shade_smooth`. Moves translate each member and its origin once. Rotations use each member's own origin. Each command is one undoable transaction. For other selection-based edits, use `select_collection` followed by the existing command. Unsupported direct targets and empty collection transforms fail clearly. No shared pivot is inferred.

Capture and comparison `solo_collections` unions memberships, then intersects with `solo_objects` if present. `hide_collections` unions with `hide_objects` and wins over solo filters. Empty solo lists render nothing. Filters are temporary and preserve framing. Picking, occlusion and comparison landmarks obey the same visibility. Replay retains the original request; capture visibility metadata reports resolved object IDs and counts.

In **Collection IDs** mode, an object's primary collection determines its colour; unassigned objects are neutral grey `[128,128,128]`. Capture replies include `collection_id_colors` (hex colour to collection ID), retaining entries for hidden collections. Membership updates assign a primary only to objects without one. `primary:true` explicitly assigns this collection to all members; `primary:false` clears its primary assignments. Removing a primary membership leaves that object unassigned until reassigned. Other memberships remain available for targeting.

The viewer Objects panel presents expandable collection branches with member objects underneath, plus Ungrouped for objects without membership. Objects in multiple collections appear in each branch with synchronized visibility; counts and bulk actions deduplicate object IDs. Search reveals matching branches and objects, then restores expansion choices when cleared. Expansion survives live updates within a workspace. Overlapping collections show partial visibility where appropriate. Controls use existing viewer-local object visibility; they do not edit membership, exports or CLI captures. Membership and colours update with live edits.

## Capture object visibility

`capture` and `compare_reference` accept optional `hide_objects:[ids]` and `solo_objects:[ids]`. IDs must exist; invalid IDs/types fail without consuming a view or changing the document. If both are supplied, start with the solo list and then hide the listed objects. `solo_objects:[]` produces an empty render; `hide_objects:[]` keeps everything visible. Duplicate IDs are deduplicated. Filters apply only to that command: no geometry, selection, exports, saved reference view or browser visibility is changed. Camera framing stays fixed for comparisons; adjust camera options explicitly to frame a solo object.

```json
{"command":"capture","mode":"shaded","solo_objects":[141]}
{"command":"capture","hide_objects":[67,68,69,70]}
{"command":"compare_reference","reference":"resource-1","layout":"overlay","solo_objects":[141]}
```

Replies include `visibility` with canonical filter lists and visible/total object counts. Replay retains the full request and result. The full scene's face/object palettes remain unchanged, including entries for hidden geometry, so matching IDs keep the same colors across filtered captures. Hidden geometry is excluded from surfaces, edges, labels, automatic depth ranges and occlusion. `select_image`, including `through:true`, can select only objects included in its source capture; hidden objects do not block selection of geometry behind them. Normal view revision/expiry guards still apply.

Filtered comparisons omit bound landmarks with any hidden vertices and omit entire contours crossing omitted landmarks, avoiding misleading connections. Reference-only guides remain. The returned alignment counts/residuals apply to this retained subset and report `omitted_hidden_landmarks`; `project_reference` still reports all saved bindings. Filtering does not establish accuracy or excuse a whole-model review.

## Capture cameras

Orthographic capture remains the default (`yaw`, `pitch`, `zoom`, `center`). For perspective, set `projection:"perspective"`, `position:[x,y,z]`, and `yaw`/`pitch` or `target:[x,y,z]`. `fov` is the vertical field of view in degrees (default 60, range 5â€“150); `near` defaults to 0.05 world units. Optional `lens_shift:[x,y]` shifts the image center by fractions of its width/height. Both cameras accept `width`/`height`. Perspective rendering clips triangles and edges at the near plane and interpolates depth/normals correctly; geometry is unchanged.

Saved reference views retain these options. An explicit yaw/pitch override clears a saved target unless a new target is supplied. Behind-camera landmarks are reported as unprojectable. `move_in_view` and `move_in_reference` convert pixel offsets at the selected centroid's depth (optional world-space `anchor` for `move_in_view`), preserving depth and translating the group rigidly. Points at different depths can therefore move different pixel distances.

Concept images and drawings may contain inconsistent perspective. A fitted camera and low residual are diagnostic aids, not accuracy requirements. Constrain plausible camera values, inspect independent regions and other views, and preserve coherent geometry where the source is ambiguous. A single image does not determine hidden depth.

```json
{"command":"capture","projection":"perspective","position":[6,1.8,2],"target":[6,3,-8],"fov":65,"near":0.05,"width":1200,"height":800}
```

## Validation render modes

The browser's mode menu and CLI `capture` provide complementary inspection views:

| Mode | Purpose | Encoding |
| --- | --- | --- |
| `shaded` (default) | Shape, ledges, proportion and reference comparison | Neutral-gray material and fixed white lights; light-gray capture background |
| `topology` | Connectivity | Gray shading with visible polygon edges. Use `clean:false` to add vertex markers |
| `tessellation` | Inspect renderer triangulation | Gray shading with visible triangle edges, including internal diagonals; counts and nonplanar face sample |
| `lit_vertex_colors` | Inspect painted cages under studio lighting without UVs | Uses the neutral grey material with vertex tint, light_yaw and exposure. Use vertex_colors for raw values. |
| `reflection_stripes` | Inspect the continuity of curved surfaces | Bands from a virtual striped environment reflected by the geometry's shading normals |
| `face_ids` | Distinguishing and querying individual faces | Vivid unique flat colors, no lighting; exact `face_id_colors` map in capture metadata |
| `object_ids` | Identifying separate mesh objects | One vivid flat color per object; exact `object_id_colors` hex-color-to-object-ID map in capture metadata |
| `normals` | Surface directions and discontinuities | Interpolated world-space shading normals, RGB = round(255 Ã— (N + 1) / 2), no lighting or gamma |
| `depth` | Relative depth and overlap | Linear camera-space z, far=32 and near=255; background=0 |
| `silhouette` | Outer shape and openings | Black geometry on white background |
| `uv_checker` | UV scale, continuity and distortion | Unlit 8Ã—8 repeating checker; incomplete face mappings are magenta |
| `textured` | Direct image mapping and painted tint | Unlit nearest-sampled repeating texture multiplied by interpolated vertex RGB; unassigned texture is gray and missing UVs are magenta |
| `vertex_colors` | Vertex painting and interpolation | Unlit normalized RGB, interpolated across polygon fan triangles; unpainted vertices are white |
| `orientation` | Face orientation. Capture metadata includes depth-visible back-facing and total surface pixel counts, and their ratio (null for an empty frame). | Front-facing gray, back-facing red; double-sided rasterization |

Use multiple views together. Face and object colors are categorical IDs, not materials. Object IDs use the same palette order in the browser, inspector and CLI; hiding objects does not reassign browser colors. CLI example: `{"command":"capture","mode":"object_ids"}`. Use capture metadata for exact PNG identification; browser edges can be antialiased. Colors may change after objects are added or removed. CLI captures ignore browser visibility; use `hide_objects` or `solo_objects` explicitly to filter them. A color difference can mark a coplanar face boundary without a geometric step. Colors are unique per capture and the returned mapping is authoritative; topology changes can reassign colors. PNG face-ID pixels are unlit and un-antialiased for exact decoding. Browser edge pixels may be blended by GPU antialiasing. Both renderers use the same vivid palette sequence; exact identification should use the capture's mapping rather than visual color names.

Captures default to clean shaded images. `mode: "topology"` defaults to clean edges; `clean: true` hides vertex markers while retaining topology edges. `clean: false` adds edges and vertex markers to shaded captures. Other modes require clean output so their diagnostic colors remain unambiguous. All modes support orthographic and perspective cameras and can be passed to `select_image` via their view ID. They do not mutate geometry or history.

Depth metadata reports `[far_z, near_z]` in world units after camera rotation; larger z is closer to the camera. It auto-ranges to the mesh vertices unless `depth_range: [far_z, near_z]` is specified. Use a fixed range and identical camera when comparing changes, since auto-ranging can conceal a global depth change. Planar meshes with a constant camera-space z render at mid-gray. Normal colors preserve face winding rather than flipping backfaces. Face colors and diagnostic values are encoded directly, without shading/gamma conversion.

The CLI uses a CPU triangle rasterizer with a per-pixel depth buffer. Default replies return PNG and SVG artifact paths; `response:"full"` returns `png_base64` plus the SVG image wrapper inline. SVG output is no longer a set of independently editable vector polygons. The browser uses WebGL with a perspective camera and an optional ground plane; its camera is independent. Captures and browser views share mode semantics and neutral lighting conventions, but are not pixel-identical renderers.

## Prototype limits

Image selections must reference a CLI capture's view ID. The browser uses studio-style directional lighting and an approximate contact shadow. Both renderers use a fan for convex faces and projected ear clipping for concave faces. Use simple planar faces for predictable tessellation. Edits reject invalid references, non-finite coordinates and zero-area faces, but do not detect self-intersections, folded quads, inconsistent winding or all non-manifold topology. Edge incidence diagnostics are reported separately. Extrusion accepts a displacement vector; choose one pointing outward. This prototype stores polygon adjacency rather than a half-edge structure.

Projects contain mesh and selection, not history or cameras. The server is single-document, serialized and local-only, with no authentication or MCP adapter. The CLI is the initial Codex interface.

## UV editing and vertex painting

This toolset exposes explicit values. An agent chooses coordinates, colors, seams and texture assignments, then queries and captures the result. No projection, unwrap, packing or painting algorithm is required. Inspect the existing IDs before editing. These commands use normal atomic edits, revision guards, undo/redo, save/load and replay.

| Command | Fields and behavior |
| --- | --- |
| `uv_set` | `values:[{vertex,uv:[u,v],face?},...]` (1â€“4096 entries), optional `object`, `faces`. Without a per-entry `face`, writes that vertex's corners on every incident face in scope; with `face`, writes only that corner. Each face/vertex pair may appear once per command. |
| `uv_clear` | Optional `object`, `faces`, `vertices`; removes mapped values in scope. Without `vertices`, clears all mapped corners in scope. |
| `uv_transform` | Same scope as clear; optional `offset:[u,v]`, `scale:[u,v]`, `center:[u,v]`, `rotation` in degrees. Scales about center, rotates counterclockwise, then offsets existing assignments. Missing values remain unmapped; negative/zero scales are permitted for experiments. |
| `uv_project` | Use `objects:[1,2,3]` for independent per-object fits in one atomic edit. Supply distinct master IDs without `object`, `faces`, `collection` or `masters_only`. Filters apply per object. The same UV region is reused, so islands can overlap. Optional convenience mapping: `mode:"planar"`, `"box"`, or `"cylindrical"`; on a project-wide projection, `masters_only:true` skips direct writes to linked copies so they inherit their mastersâ€™ UVs; optional `object`, `faces`, `filter`, `bounds:[[min_x,min_y,min_z],[max_x,max_y,max_z]]`, `region:[u_min,v_min,u_max,v_max]` (default unit square). Fits bounds to the whole object when supplied, otherwise the unfiltered face scope; explicit bounds override fitting. Planar uses `axes:[0,1]`; box chooses XY, ZY or XZ by each face's dominant area normal. Cylindrical uses `axis` (0=X, 1=Y default, 2=Z), `phase` in turns, optional `fit_sections` and nonnegative `section_tolerance` in model units. Writes explicit corners in one undoable edit. |
| `query_uv` | Optional `object`, `faces`, `revision`, `offset`, `limit` (1â€“256, default 32). Exact face records in ID order, with each corner's vertex and UV (null if unmapped), completeness and texture name. `kind:"textures"` instead pages texture names/dimensions without pixel payloads. |
| `inspect_uv` | Optional `object`, `faces`, `offset`, `limit`. Counts incomplete, degenerate, mirrored and outside-0â€“1 faces; pages the issues. Mirroring, tiling and overlap can be intentional. Does not automatically classify overlap/distortion or repair anything. |
| `capture_uv` | Optional `object`, `faces`, `texture`, `size` (64â€“2048, default 512), `bounds:[min_u,min_v,max_u,max_v]` (default `[0,0,1,1]`). PNG/SVG layout with pink mapped edges over the named texture or checker. Missing endpoints leave gaps. Includes revision, inspection summary and a query template for exact corner IDs/values. |
| `texture_import` | `name`, `path` to a PNG inside the model workspace. Reimport updates flat base colour on every assigned face. Existing maps require matching dimensions. Export legacy layers with material_source before replacing a stack. Use a new name for another size or explicitly discard maps and layers with `replace_stack:true`. |
| `texture_define` | `name`, `width`, `height`, `rgba_base64`: direct pixel assignment for experiments. RGBA8 bytes, top-to-bottom rows, four bytes per pixel. |
| `material_handoff` | Optional `object`, `faces` or `region`, `offset`, `limit`, `revision`. [Read-only material coverage](material-handoff.md), GLB channel packing and losses for face-averaged colour pipelines. |
| `texture_settings` | `texture:"name"`, optional `filter:"linear"|"nearest"`, `double_sided:true|false`. Updates the shared material used by every face assigned to that texture. Creation and import commands accept both settings. Query them with `query_uv {kind:"textures"}`. Its sidedness suggestion records open boundary edges on assigned faces. |
| `texture_assign` | `texture:"name"`, optional `object`, `faces`. Assigns an existing image to faces; `texture:null` clears bindings. UVs may be assigned before or after the image. |
| `texture_remove` | `texture:"name"`. Removes an unassigned image; clear face bindings first. |
| `texture_export` | `texture:"name"`. Read-only PNG output using the normal artifact response and CLI `--output image.png`. Preserves image alpha. |
| `vertex_color_set` | `values:[{vertex,color:[r,g,b]},...]` or `vertices:[ids]` plus one `color`; optional `object`. Assigns 1â€“4096 distinct vertices. RGB values are finite normalized 0â€“1 numbers in the object's vertex color space. New painted objects default to display RGB. |
| `vertex_color_clear` | Optional `object`, `vertices`. Removes painted values; omitted vertices means every vertex in scope. |
| `vertex_color_gradient` | `start:[x,y,z]`, `end:[x,y,z]`, `from:[r,g,b]`, `to:[r,g,b]`. Projects vertex positions onto the start/end line and clamps the interpolation to 0â€“1. Optional `object`, `faces`, `filter`, `vertices`, `blend:"replace"` (default) or `"multiply"`. Without vertices, paints every face corner vertex in scope. |
| `vertex_color_shade` | Same scope/blend as gradient. `direction:[x,y,z]`, optional `color:[r,g,b]` (white), `ambient` (0.5), `strength` (0.5), `absolute_axes:[0,1,2]` (empty by default). Uses normalized, area-weighted vertex normals from all incident faces; optional axes are made absolute before the dot product. Direction is deliberately not normalized, allowing explicit weights. Factor is `clamp(ambient + strength * clamp(dot,0,1),0,1)`; color is multiplied by factor. This writes paint, rather than adding live lighting. |
| `query_vertex_colors` | Optional `object`, `ids`, `revision`, `offset`, `limit` (1â€“256, default 32). Exact vertex IDs and RGB, or null for unpainted vertices. |

UVs are stored by stable face ID and vertex ID (`mesh.uvs[face][vertex]`). A single geometric vertex can therefore have distinct UVs on adjacent faces, providing an explicit seam without splitting geometry. Coordinates may tile outside 0â€“1; they must remain finite within Â±1,000,000. Editing UVs never changes vertex positions. UV commands with no face/object scope apply across the model, independently of the geometric vertex selection.

Texture names and face bindings live in `mesh.textures` and `mesh.face_textures`. Images are limited to 1024Ã—1024 each and 4,194,304 pixels total per project; PNG input is limited to 8 MiB and animation is rejected. Normalized RGBA data is embedded in native projects and replay snapshots, so a later edit/deletion of the source PNG does not alter the registered texture. Reimport explicitly to update it. The HTTP request limit is 64 MiB. Layer sources and baked maps together have a 32 MiB decoded image budget. Pixel data increases project/replay size and live-state transfer size; use small textures when experimenting.

UVs repeat with the origin at the bottom left. Base-color inspection samples individual texels. Material previews and GLB exports use the texture filter. New version 9 projects use linear filtering with mipmaps. Existing projects retain nearest filtering until explicitly changed. Materials default to double-sided. Textures without an alpha cutoff use their authored RGB in surface previews. Set `alpha_cutoff:0.5` on `texture_import` or `texture_define` to discard texels below the threshold in `textured` and `material` views. The threshold accepts 0 through 1. Texels at or above it use their RGB as opaque color. Use **Base color** in the viewer for unlit sprites, and use the axis gizmo and projection button below the render toolbar for an axis-aligned orthographic view. Painted values live in `mesh.vertex_colors[vertex]`. Unpainted vertices contribute white when interpolating or tinting a texture. The `vertex_colors` and `textured` modes show unlit display RGB. The `shaded` mode retains neutral lighting. Captures and the browser offer `uv_checker`, `textured` and `vertex_colors`. These three modes require clean captures. Textured mode multiplies sampled RGB by interpolated vertex color.

After creating a cube with `{"command":"cube"}`, assign four explicit corners and tint two vertices:

```json
{"command":"uv_set","faces":[2],"values":[{"vertex":5,"uv":[0,0]},{"vertex":6,"uv":[1,0]},{"vertex":7,"uv":[1,1]},{"vertex":8,"uv":[0,1]}]}
{"command":"texture_import","name":"body","path":"resources/body.png"}
{"command":"texture_assign","faces":[2],"texture":"body"}
{"command":"vertex_color_set","vertices":[5,6],"color":[1,0.5,0.25]}
{"command":"query_uv","faces":[2]}
{"command":"query_vertex_colors","ids":[5,6]}
{"command":"capture","mode":"textured","yaw":0,"pitch":0}
{"command":"capture","mode":"vertex_colors","yaw":0,"pitch":0}
{"command":"capture_uv","faces":[2],"texture":"body"}
```

Use actual IDs on an existing mesh. Supply your own `resources/body.png` inside the workspace. Save captures with CLI `--output preview.png`, save the layout with `--output layout.png` or `layout.svg`,. Use `capture_uv` for UV-space diagnostics. Read-only queries/captures preserve the model revision.

Moving geometry preserves bound values. Topology edits retain values for surviving face/vertex bindings and remove deleted bindings; newly created corners/vertices remain unmapped/unpainted until explicitly assigned. Incomplete faces show magenta in UV/texture previews. Duplication copies appearance, and linked instances inherit UVs, texture assignments and paint from their master; edit the master or make the instance unique. Linking existing objects requires matching appearance as well as geometry.

Basic UV/texture/vertex-paint data requires at least version 3; layers/maps use version 4, extended shared masks use version 5, and authored components/construction metadata uses version 6. Legacy versions still load, and models without newer data retain their earlier format level. Use the updated tool for version 3 projects. FBX exports UVs and vertex RGB by polygon corner. If any face of an object has UVs, FBX requires that object's entire mapping to be complete rather than inventing coordinates. OBJ emits explicit `vt` indices and supports partially mapped faces; painted `v` records append the common RGB extension, whose reader support varies. GLB embeds supported images. For OBJ and FBX, use `texture_export` to deliver the maps separately. See *Editable solids and subdivision* for automatic UV unwrapping and packing.

### Native appearance recipes

`filter` is available on face-based UV queries/edits, texture assignment, and the new gradient/shade commands. Its fields intersect: `bounds:[[min_x,min_y,min_z],[max_x,max_y,max_z]]` tests the face centroid, `flat:true/false` tests the authored flat-face flag, and `normal:{direction:[x,y,z],range:[min,max],absolute:false}` tests the normalized face normal against a normalized direction. Ranges are inclusive dot products; `absolute:true` includes both sides. Empty matches fail clearly. Query with `query_uv` first to inspect exact IDs, corners, area-weighted `area_normal` and `flat` before editing. Painting affects shared geometric vertices, including their other incident faces.

For proportional cylindrical charts use `uv_unwrap` with `cylinder_axis` (0 X, 1 Y, 2 Z) on axis-aligned objects. Sidewalls use arc length and axial distance. Caps use planar projection. For unique space unwrap or repack all faces sharing a texture together. Both `uv_unwrap` and `uv_pack` accept positive `texels_per_unit` with square pixel resolution. Omit it for automatic fit. Check `inspect_uv` density.stretch_over_2_area_fraction for the share of measured surface exceeding 2:1 stretch. Refresh Materials geometry after UV edits.

Cylindrical projection measures `atan2(second_radial_axis,first_radial_axis)` using cyclic radial axes (Y cylinder: Z then X). `phase` offsets this angle in turns. Adjacent seam faces get independent corner values; seam-crossing faces unwrap by subtracting one turn from high U values. This can put coordinates slightly outside the atlas region; inspect the layout when moving a seam through a face. The cylinder fits an ellipse to the scope bounds. With `fit_sections:true`, vertices sorted by axial position are grouped within `section_tolerance` of each group's first vertex, and each group fits its own radial bounds. Default tolerance is zero. Use this for sampled rings, including gently tilted rings with an appropriate tolerance; arbitrary meshes may need different mapping or direct UV assignments. Map caps separately with planar/box projection. These are optional coordinate operations, not an unwrap/packing pipeline; overlap and mirrored faces can be intentional.

Save a JSON array of native commands and run it with `atk-mesh-cli --port 17891 --batch --input recipe.json`. See [batch commands](#batch-commands) for reply and failure behavior. Texture import paths resolve from the server workspace.

For example, on an inspected starter cube:

```json
[
  {"command":"uv_project","object":1,"mode":"box","region":[0.012,0.512,0.488,0.988]},
  {"command":"vertex_color_gradient","object":1,"start":[0,-1,0],"end":[0,1,0],"from":[0.3,0.2,0.15],"to":[1,0.9,0.8]},
  {"command":"vertex_color_shade","object":1,"direction":[-0.25,0.45,0.85],"absolute_axes":[2],"ambient":0.66,"strength":0.3,"blend":"multiply"},
  {"command":"inspect_uv"},
  {"command":"capture","mode":"uv_checker","yaw":30,"pitch":15}
]
```


## Layered textures and material previews

Use atk-materials `painted` with a three-colour palette and import the saved revision as usual. Project each plank or fitting separately to place painted borders. Optional `vertex_color_shade` controls `edge_light` and `cavity` (0..1) use signed local curvature to lift convex rims and cool creases. Use blend multiply over existing gradients. Reapply after geometry edits. Painted unlit displays the baked illustration and vertex paint. Painted soft adds a broad warm key and cool shadow with the studio direction. Both viewer modes ignore PBR maps.

Author paint, patterns, PBR maps and masks in atk-materials. Mesh keeps UVs, texture bindings, sampling, projection from geometry, preview and export. Existing embedded stacks stay readable with their saved pixels.

1. For an existing stack, run `{"command":"material_source","revision":12,"texture":"Canvas","geometry":true}` in Mesh. Omit geometry for image-only work. For geometry only, omit texture and select mapped faces. Use query_texture_faces to check the scope.
2. In a fresh Materials session named cloth under the same project, run `{"command":"texture_from_mesh","texture":"Canvas","mesh_session":"model","mesh_revision":12,"expected_revision":0}`. Use the actual session and revision. Edit layers there.
3. Return the published result with `{"command":"material_import","session":"cloth","material_revision":2,"name":"Canvas","revision":12,"replace":true}`. Replacement keeps face bindings and stores baked pixels. The editable stack lives in Materials. Omit replace for new names.
4. Use texture_assign with existing UVs or material_bind with objects or faces and an optional tile size. Check capture in material mode and material_handoff before export.

`capture` mode `material` and the viewer's **Lit material + detail maps** share one physically based, non-raytraced shading model: gamma-2.2 base-color conversion, linear data maps and UV-derived tangents with mirrored handedness feed a metallic-roughness Cookâ€“Torrance BRDF (GGX distribution with alpha = roughnessÂ², height-correlated Smith visibility and Schlick Fresnel) with Fresnel-weighted Lambert diffuse under three fixed studio lights. Ambient light comes from an analytic sky/ground hemisphere and a procedural overhead softbox sampled along the reflection vector, blurred by roughness and weighted by the split-sum environment BRDF approximation. Output applies the highlight compression and desaturation of the Khronos PBR Neutral tone mapper without its shadow toe, so values below the 0.76 knee keep their base color exactly. There is no ray tracing, shadowing or image-based environment map. The prior `textured` mode remains unlit for base-color/vertex-paint inspection. Degenerate UV triangles ignore normal perturbation; missing UVs remain magenta. The preview uses a procedural reflection with a brighter overhead region.

In Textured and Textured lit previews, textures without an alpha cutoff use their RGB as opaque color. An explicit alpha cutoff still discards masked texels. Textured lit and CLI material captures use the same procedural softbox environment and GGX highlights.

## Linked mesh instances

For circular repeats such as tread or wheel studs, read `linked-radial-patterns`. Use `array.axis` and `array.pivot` in place of `array.step`.

Use `object_instance` for repeated parts that should share future shape edits. `object_duplicate` still creates an independent copy. Any independent object can be a master; no registration step is required.

Identify repeated shapes within each assembly before building it. For an office, build one workstation master and reuse the typical-floor placement offsets at each storey elevation. Batch direct instances from the master, and use separate masters for geometry variants. Verify placements in fixed review views and preview a representative master edit. Object queries include each master's linked instance IDs and names in `instances`.

```json
{"command":"object_instance","object":1,"name":"Support 02","value":[0,0,-4]}
{"command":"object_rotate","object":2,"value":[0,90,0]}
{"command":"query_mesh","kind":"objects","ids":[1,2]}
{"command":"query_instance","object":2,"kind":"vertices","ids":[9]}
{"command":"object_make_unique","object":2}
```

Use IDs returned by your model. Object queries report `master_object` and `instance_count`; the viewer labels each relationship. `query_instance` maps picked instance vertices/faces back to master IDs without dumping a complete mesh. After detaching, edit the object normally or create a new family of instances from it.

For evenly spaced copies, use `{"command":"object_instance","object":1,"name":"Vent","array":{"count":4,"step":[0.13,0,0]}}`. This creates four new linked instances named `Vent 1` through `Vent 4`, at one through four steps from the master. The step is a nonzero world-space vector. The array accepts 1â€“256 copies and at most 150,000 new vertices. The operation returns their IDs in placement order and undoes as a single edit.

Master vertex, topology and shading edits propagate in the same undoable transaction. Surviving source IDs retain their instance mappings; new topology receives new IDs, and deleted topology is removed from every linked copy. Each instance has its own name, pivot, collections and placement. Use `object_move`, `object_rotate` and `object_set_origin` for placement; these commands also work on a master without moving its followers. Collection transforms apply once to each member. Selection-based shape edits on instances are rejected with instructions to edit the master or make unique. Instance-specific scaling and nested instance chains are not supported yet. Create additional copies from the reported master.

A direct `object_move` on a linked master reports `operation.linked_instances_unchanged` and a `shared_shape_edit` recipe. If you meant to change the shared shape, restore the master's intended placement first, then use the supplied selection and vertex move to update its copies.

Deleting an instance leaves its master intact. A master with linked followers cannot be deleted until its instances are detached or deleted. Links survive save/load, undo/redo and workspace replay. Existing projects load without conversion. Copies inherit source collection memberships initially, and can then be organized independently.

The master owns editable shape data. World-space instance geometry is currently materialized for stable picking IDs and the existing renderer/export pipeline, so this feature reduces modeling commands, not mesh storage or GPU draw calls. OBJ and FBX export each copy as a separate mesh object with its own pivot and resolved geometry; they do not preserve the internal link as a shared engine mesh resource.

### Export-only consolidation

For GLB, FBX, and OBJ exports use `merge:"all"` for a single mesh or `merge:"collection"` to combine members by primary collection. With no primary collection, the lowest-numbered membership wins. Objects without a collection export separately. Each group uses its lowest-numbered member's pivot. The project retains all source objects, placements, and links. Each merged group records the source names, IDs and world pivots in `sourcePivots` metadata (GLB node extras, FBX model property, or OBJ comment). OBJ vertices are world-space and OBJ readers may discard comments.

Merged FBX writes source corner normals, UVs, and named material slots. On a merged mesh with a UV layer, corners from wholly unmapped source objects receive (0,0). Merged OBJ writes explicit corner normals and `usemtl` boundaries. FBX and OBJ users can bind the separately exported images to those slots.

### Linking existing scene objects

`object_link_instance` takes target `object`, independent `master`, optional Euler `rotation:[x,y,z]` in degrees, and optional `vertex_map` mapping every master vertex ID to a target vertex ID. Translation is inferred from mesh centroids, independently of the object pivots. It preserves object names, IDs, pivots and collection memberships. Vertex/face IDs survive the conversion.

The command requires equivalent positions within 1e-7 world units, identical topology and face winding, and matching smoothing/flat-face overrides. It rejects geometry differences instead of reshaping a target to fit. Coincident vertices require an explicit bijective vertex map; topology is still checked. Existing masters with followers cannot be converted into nested instances. This is useful for migrating repeated independent objects into linked families without deleting and recreating them.

### Semantic form-guide markings

Set the optional `marking` field on `form_guide_set`. Omit it to retain the existing role on edits, or pass null to restore a plain guide. Review with `capture.form_guides` and inspect named paths with `query_form_guides`. All coordinates remain fixed in world space during mesh edits.

| Marking | Authoring convention | Capture |
| --- | --- | --- |
| `edge_flow` | Trace a desired loop or continuation between features. | Blue path |
| `crisp_transition` / `blended_transition` | Trace the intended corner or center of a gradual turn. | Red / amber path |
| `attachment_footprint` / `attachment_axis` | Use a closed perimeter for the seat and a two-point open axis from base to tip for direction. Use either independently. | Green perimeter and arrow |

### Joint guides

Use a joint guide to lay out articulated forms before adding skin or rigging. Place one world-space point at each pivot and a final point at the tip. Each consecutive pair forms a straight segment. Give each segment a frame at its starting pivot. The cyan `axis` crosses the knuckle. The optional amber `pad` points toward the pad surface and makes thumb roll visible. Both are world-space offsets whose magnitudes control their displayed lengths.

```json
{"command":"form_guide_set","name":"Index","marking":"joint","points":[[0,0,0],[0.04,0,0],[0.064,-0.005,0],[0.08,-0.013,0]],"joints":[{"axis":[0,0,0.008]},{"axis":[0,0,0.006]},{"axis":[0,0,0.005],"pad":[0,-0.006,0]}]}
```

Bend about the second pivot with `{"command":"form_guide_set","name":"Index","bend":{"joint":1,"degrees":25}}`. The signed angle follows the right-hand rule about the current axis. The operation turns the downstream chain and its frames together. Query `query_form_guides` for the resulting frame vectors and `segment_lengths` in world units. To specify a different opposition axis at the thumb base, edit the frames. Apply bends incrementally; resending a bend turns the chain again. Use the ordinary Form guides toggle in the viewer or select this guide by name in a capture. Mesh vertices, bone poses and animation clips are independent of these edits.

### Check a panel against a plane

On a current view rectangle, add `"plane":{"object":6,"origin":[0,0,0],"normal":[1,0,0],"tolerance":0.005}` to `inspect_patch`. The normal is normalized. Green faces are within tolerance; red/violet mark the sign of the worst vertex. Distances are world units. By default this measures the visible faces of that object in the crop; add `plane.faces` for explicit coverage, including hidden faces (reported, not drawn). Reported distances include every vertex of measured faces even if individual vertices fall outside the crop. Capture the same view with `"patch_base":"vertex_colors"` (or `"material"`) and no plane tint to check the paint boundary separately from creases.

### Action parameters

Before guessing a field, run `atk-mesh-cli discover FAMILY ACTION` offline. The parameters entry uses the same action schema as the editor. In a document, send `{"command":"help","family":"deform","action":"taper","object":1}`. Read actions.taper.usage, required, inputSchema (including alternatives), and geometry. Omit object for schema alone. Supply object, faces or vertices for bounds, span, bounds_center, active selection overlap and median length of incident polygon sides. Coordinates are world units. A face seed measures all its corners. Measurement never changes the selection.

- Taper affects the **active selection**. Use select_object or accept a vertex pick first. Choose X, Y or Z deliberately. A profile sample has the position relative to center followed by two positive scales. Use increasing positions, equal scales for a uniform cross-section change, and 1 for an unchanged dimension. Measure the actual end planes. A bounding-box midpoint is not necessarily the design pivot.
- A grab uses object and dabs, an array of objects with center, radii and delta, all XYZ triples. Start with the picked hit.position. Use spacing and nearby shells to size the ellipsoid. Delta is strongest at its center and falls to zero at its radii.
- To fit a frozen reference use object, reference and max_move. For a patch use faces, for protected vertices use pinned. A vertex box is not a fitting surface. Compare inspect_topology with the same reference before and after for actual surface deviation.
- For an edit use preview:true and review impact and geometry. The retopologize preview action is already read-only. Geometry summarizes faces added, removed, rewired or incident to moved vertices on each side. Unchanged faces are excluded. A changed scope can alter boundary statistics. Use inspect_topology and inspect_defects on the resulting object, especially when subdivision appends a second object.
- For coordinate strips compare geometry.sampling.current and suggested. The suggestion balances average edge spacing under the existing quad budget. Re-evaluate the original curves at the proposed counts if possible. Keep constrained rows and exact shared boundaries. A spacing estimate cannot certify skew, silhouette or curvature. Check actual aspect_p95 and angle_error_p95 in another preview. No automatic resampling occurs.

### Visual picking

Start with `pick` for a read-only preview. Choose **one** seed from a current capture.

| Intended selection | Input to pick | What to check |
|---|---|---|
| One visible point or element | `at:[x,y]`, target vertex, edge, face or surface | hit, candidates and detail labels |
| Rectangular patch | `rect:[left,top,right,bottom]` | face_count and highlighted area |
| Irregular patch | `polygon:[[x,y],...]` | Covered visible faces, including small slivers |
| Box of vertices | rect with `target:"vertex"` | Set through:true only to include occluded vertices |
| Open rim | at with target edge and expand boundary | Ordered closed path, including the hidden side |
| Reusable input | vertices, faces, landmark or guide | Selection kind and membership |

A rectangle or lasso defaults to visible faces. Each face needs min_pixels (default 1) and min_coverage (default 0.5) of its **visible** pixels. Use inspect_lasso when you need per-face coverage data. select_image still applies a vertex rectangle immediately.

**Guided patches.** Never calculate neighboring IDs from the first face. Enclose the whole patch with rect or polygon. Add `anchor_pixels:[[x1,y1],[x2,y2]]` at opposite perimeter vertices in guide order. Check blue A and B and face_count. For example:

```json
{"command":"pick","view_id":17,"rect":[100,80,260,240],"anchor_pixels":[[100,160],[260,160]],"name":"ridge-area"}
```

Read `reroute_inputs.anchors` and, for a regular grid with clear side midpoints, `reroute_inputs.rows`. Use the returned fields with `retopologize` action `preview`, object, guide and the selected faces. Use the returned faces directly at the current revision, or execute the named apply first and use `"faces":{"selection":"ridge-area"}` at the new revision. Review the reroute before applying it. If rows are absent, choose an even row count deliberately. An ambiguous anchor needs a more precise pixel or closer view.

Use a saved image to select geometry before an edit. Capture `mode:"topology"` for clean edges. Use `mode:"face_ids"` and the `face_id_colors` map to identify faces by colour. Work in the **original PNG** pixel coordinates, measured from the upper left. Rescale coordinates if your display resizes the image.

1. Send `{"command":"capture","mode":"topology","width":800,"height":600}`. Use its actual view_id. Only the latest 32 ordinary views are retained.
2. Send `{"command":"pick","view_id":17,"at":[342,218],"target":"vertex","radius_px":12}`. Inspect the orange proposal on the PNG. Cyan marks nearby alternatives. If several hits are in range, inspect the magnified `views.detail` image (artifact `detail`) and `candidates`. Repeat the same request with `"candidate":"B"` to review B. Labels apply only to that exact query and view. A close tie sets `ambiguous`. For coincident projections rotate and recapture.
3. Review `hit.position`, `vertices`, `faces` and `selection`. Only sending the returned `apply` changes the document. It selects vertices by default. Include a fresh `name` in the pick to save a typed selection instead. Use `{"selection":"rim"}` in a compatible vertices, faces, edge, path or loop argument. Recapture after any revision change.

Vertex and edge hits use the nearest visible point within radius_px (default 12, maximum 128). Face and surface use the exact front hit. Both return the containing face and its corners. For a surface sample use hit.position alone. Object filtering never sees through a foreground object. Use solo_objects on capture to isolate an object.

Non-image seeds include explicit vertices or faces, a saved selection or region in those fields, a bound landmark name, or a guide name with object and world-space radius. These explicit seeds can include occluded geometry. Use the area inputs above for previewable patches or boxes.

| expand | Scope |
|---|---|
| rings | Include the seed and up to rings edge steps (default 1). |
| boundary | Follow an unbranched open rim from a vertex or boundary edge. Returns a closed ordered path. |
| feature | Follow connected two-face creases at or above angle in degrees (default 40). |
| angle | Grow from a face across shared edges with successive normal changes at most angle. |
| path | From one vertex to the nearest visible vertex at to:[x,y], minimizing edge count. |
| mirror | Include reflected vertices on the same object across the origin using axis x, y or z and tolerance (default 0.000001). |

Expansion follows mesh connectivity, including hidden sides. Inspect the returned counts and preview the IDs on a second capture if needed. Pick does not infer semantic features. For a rim try `{"command":"pick","view_id":17,"at":[342,218],"target":"edge","expand":"boundary","name":"rim"}`.

### Image lasso and opening rake

Use a current saved capture with the same dimensions and visibility filters as the image used to draw the outline. Image coordinates start at the upper-left. Unlike the rectangular vertex picker, the lasso selects **visible faces**:

```json
{"command":"inspect_lasso","view_id":17,"polygon":[[280,114],[760,109],[782,378],[260,390]],"object":210321,"min_coverage":0.5,"min_pixels":4}
```

The command is read-only. It returns the exact camera, visibility, revision, the selected face IDs and counts for each face hit by the polygon. Coverage divides in-mask pixels by that face's **visible, on-screen** pixels, not its total surface area. The PNG shows the outline in pink and the complete selected visible faces in cyan. Use an additional view for hidden surfaces. The polygon uses even-odd fill; an overlap or boundary pixel cannot create new mesh edges.

For a simple open rim, pick four ordered corners in one capture: the two held-side endpoints, then the opposite endpoints in perimeter order. Both corners on the held side define the rotation axis.

```json
{"command":"inspect_opening","view_id":17,"object":210321,"anchors":[[322,368],[740,368],[724,121],[337,121]],"snap_pixels":14,"blend_radius":0.36}
```

The four points snap to visible vertices of one simple open boundary. Use the resolved `corners` instead of `anchors` to review the same feature from another current view. The PNG marks fixed points blue, the moving rail pink, and partial influence and all incident faces amber. The opposite rail rotates by the full angle, each side rail blends along its length, and surrounding influence decays along connected edges in world units. Other open boundaries are pinned. Optional `pinned` IDs can fix other vertices on the same object; pins that conflict with moving rails are rejected. This does not infer or move separately indexed attachments.

Invoke `rake_opening` with the inspected `object`, `corners`, `revision`, `blend_radius`, optional `pinned`, and signed `degrees` (right-hand rotation from the first held point to the second, up to 30 degrees). Wrap it in a transaction with `commit:false` for a before/after preview and applicable defect or protected-object guards. The command changes positions, not topology. It rejects invalid faces and near-collapse/inversion against the original local triangulation. Check detached neighboring parts visually even if the defect scan finds no new intersections.

## Agent-authored visual brief

Optionally save a specific shape or fit check for handoff or later review. For routine iteration, the current brief and a relevant view usually suffice. Distinguish reference evidence from your own assumptions.

```json
{"command":"visual_brief","action":"set","id":"lid-meets-body","requirement":{"subject":"Front lid join","target":"The lip runs straight and meets both side returns without a step","basis":"Front reference and oblique design sketch","check":"Compare the front silhouette and an oblique close-up"}}
{"command":"visual_brief","action":"status"}
```

When keeping a review record, use the session and event of the relevant capture, comparison or review run.

```json
{"command":"visual_brief","action":"review","id":"lid-meets-body","observation":{"finding":"differs","note":"The right end stands proud in the oblique view. Reshape the return instead of adding a trim strip.","evidence":{"session":"CAPTURE_SESSION","event":12}}}
```

The first mesh change each editor session and the inspect, review, and export commands can include advisory notes for an empty brief, unchecked or stale evidence, and observed differences or uncertainties. No aesthetic judgment is inferred. Accepted observations must reference the current mesh revision; later edits can stale them. Changing a requirement clears its observation. Use action "remove" to delete a requirement by ID. No brief, finding, or advisory ever blocks modeling or export, and there is no score or approval stage.
### Measure and fit a guide surface

Use `form_guide_set` to author at least two corresponding sections in the same direction. Match sample counts, closure and starting points. The guide order defines a temporary triangulated strip, including the closing edge of closed sections. Ends remain uncapped.

`{"command":"query_surface_deviation","object":1,"guides":["jaw","cheek","brow"],"vertices":[4,5,6],"limit":3}`

Returns unsigned mean and maximum distances in mesh units and worst vertex IDs with vectors toward the closest point. This measures selected cage vertices, not face interiors or a subdivided preview. Omit vertices for the whole object. Limit controls reported rows only.

`{"command":"fit_form_guides","object":1,"guides":["jaw","cheek","brow"],"vertices":[4,5,6],"max_move":0.002,"strength":0.5}`

Moves each selected vertex by the requested fraction (default 1) capped by max_move. Returns before and after measurements. Set `seam_x:true` to keep vertices on the X=0 mirror plane. Exclude openings from the selection to protect them. Check folds visually. Nearest points can cross between nearby sheets.
## Vehicle body surfacing

For a multi-part vehicle start with `construction-and-feature-importance`. Use a continuous skin within each flowing shell and preserve distinct assemblies. For a skin intended for subdivision, follow **Loft topology** (`loft-topology`) and override the ellipse triangle default before building the cage.

**Build the skin first.** For a fuselage, hull or fairing, use one continuous loft through measured stations. Keep changing widths, floor heights and tapers in the same skin. Avoid burying separate capped volumes inside each other. Use shared vertex loops for extensions and cut openings in the skin for glazing. Keep genuinely separate moving parts editable.

```json
{"command":"connect","action":"loft","name":"Shell","region":"skin","ellipses":{"axis":"Z","sides":24,"stations":[[0,0.2,-2,0.18,0.2],[0,0,-1,0.6,0.75],[0,0,0,0.7,0.8],[0,-0.1,0.8,0.45,0.5],[0,-0.2,1,0.08,0.1]]},"cap_start":true,"cap_end":true}
{"command":"inspect_defects","spatial":true,"group_by":"object_pair","limit":8}
```

Use exactly one of ellipses, contours or loops. Each station is [x,y,z,radius_u,radius_v], with strictly increasing centres along the specified positive axis. Radii follow X,Y for Z, Y,Z for X and Z,X for Y. Use 2–256 stations, 3–64 sides, and positive radii. Rings are closed. End caps are optional and default off. Sides default to triangles to accommodate changing aspect ratios. Add stations at curvature changes. For non-elliptical or asymmetric sections use explicit contours or the guide cage below. Check silhouette and reflection_stripes in two views.

**Check before repeating.** After fitting one new part, substitute its ID below. Inspect against the entire assembly, including unchanged neighbours. Move or reshape clipping parts, or trim and join their boundaries. Verify again before adding the opposite side. Repeat after each major group. Finish with an unfiltered whole-model check.

```json
{"command":"inspect_defects","objects":[2],"include_neighbors":true,"group_by":"object_pair","limit":8}
```

Grouped inspection uses a spatial index. Each row names one unordered object pair with counts by kind and one sample face pair. The highest counts without an intersection allowance appear first. Equal object IDs indicate internal findings. Read total for pair count, finding_count for distinct face findings and next_offset for more pairs. Omit group_by for detailed face rows. The grouped limit is 65,536 face findings, versus 8,192 for detailed checks. Always check complete and coverage.stopped_by. Incomplete means unresolved. Surface tests do not detect enclosed solids. Use grouping only on direct inspect_defects requests.

**Guide cage workflow**

1. Set units, axes and landmarks. For an aligned orthographic image use the local CLI command `reference_guides` with camera width and height matching the image, explicit yaw and pitch, and 2–128 anchors of the form `{"world":[0,0,0],"pixel":[400,300]}`. Supply guides such as `[{"kind":"edge","points":[[400,300],[500,300]]}]`. Fit uses one scale and two image translations. Check fit_diagnostics.rms_canvas_pixels and a held-out landmark. Camera depth is unchanged. Ray origins lie on the camera centre plane. Use another view to establish missing depth. Use perspective fitting for photographs.
2. Save sparse open cross sections with form_guide_set. Use the same landmark order in each, e.g. centre, crown, shoulder, sill. Check query_form_guides and capture.form_guides. Use measured sections or design dimensions when working without an image.
3. Build a cage with `{"command":"connect","action":"strip","name":"Body","region":"skin","section_guides":["nose","axle","cowl"],"mirror_axis":"x"}`. Supply 2–256 open guides of equal point count. Each authored point becomes a vertex. For optional x/y/z mirroring start every row exactly on coordinate zero and keep remaining points strictly on one common side. Reflected points precede the single shared seam. Reverse section order if normals face inward. Maximum 4096 vertices per expanded row and 16384 total.
4. Keep the cage. Use `{"command":"refine","action":"subdivide","source":1,"name":"Review","region":"smooth","levels":2}` with the returned cage ID. Inspect only the review object with capture mode reflection_stripes and `solo_objects:[2]` from two angles. Check for pinching and unexpected direction changes before cutting panel gaps.
5. To revise both halves, edit guides by name and run regenerate_component on the cage object and region first, then on the review object and region. Refresh IDs after changes. Regeneration replaces manual edits in that region. For direct cage edits regenerate only the review surface. Symmetry is applied during construction, not enforced on later vertex moves.

## Curved panel cuts

Keep an uncut copy. On a smooth, unrigged sheet before vertex painting or UV mapping, draw a closed form guide along the centre of the intended seam. Use the evaluated surface for a final cut. Supply either `parts` for existing faces or `panel` to cross edges and split faces.

```json
{"command":"form_guide_set","name":"lid","closed":true,"interpolation":"spline","points":[[-0.3,0,0],[0,0.2,0],[0.3,0,0],[0,-0.2,0]]}
{"command":"object_separate_faces","object":1,"panel":{"guide":"lid","normal":[0,0,1],"gap":0.0035,"name":"Lid","origin":[0,0.2,0]}}
```

Normal points out of the sheet. Projection ignores guide depth. Use one front-facing layer, with both rims clear of folds, open boundaries and silhouettes. The gap is the full nominal width in mesh units. The cutter offsets by half on each side in local tangent planes, splits crossed triangles and removes the intervening strip. Original vertices stay in place. Very short edges may remain. For tight bends increase the guide resolution or reduce the gap. The guide limit is 1024 sampled points.

For a panel that owns part of a free edge, set `panel.to_boundary:true` and use an open U-shaped guide. Extend both ends beyond the same boundary. The straight line joining the ends determines winding only. Keep it outside the sheet. The panel inherits the intervening free edge. Both returned rims are open chains (`operation.panel.closed:false`). Hide the panel and check that the opening joins the original boundary.

Read `operation.panel.inner` for ordered panel vertex IDs and `outer` for the body. The measured minimum is the shortest 3D edge-to-edge distance. The maximum is sampled from vertices to the opposite rim in both directions. These are straight distances, not arc lengths. Compare with the requested gap and inspect the corners. Use `inspect_defects` and `reflection_stripes` before adding lips with connect extend. Without `fit` the result consists of open skins. Replay from the original to change the outline.

For a bonnet extending into a wheel arch, start with one continuous sheet over the top and shoulder. Choose an outward diagonal normal such as [0,1,1] for a +Y top and +Z flank. Both ends of the open guide must run past the arch into empty space. Hide the insert to check that the upper arch went with it. A guide on a solid with a second layer may leave a blocked opening.

```json
{"command":"object_separate_faces","object":1,"panel":{"guide":"shut","name":"Bonnet","normal":[0,1,1],"to_boundary":true,"gap":0.008,"fit":{"thickness":0.004,"inset":0.001,"returns":[[0.014,1]]}}}
```

Each return station is [depth inward along the projection normal, lateral scale about the rim centre]. Scale 1 follows the original outline. The insert receives thickness and the body receives the return. Keep `floor` off for open cuts. Compare `operation.panel.measured` before fitting with `operation.fit.measured` on the final visible rims. Neither measurement checks hidden returns, trim or hinge travel. Inspect the underside and run a spatial check after fitting.

See `panel-edge-finishes` for chamfer, roll and fold examples. Smooth surfaces retain interpolated corner normals on the trimmed faces and their immediate neighbours. Editing a stored face's positions, topology or shading invalidates its transferred normals. Keep the native project for subsequent edits.

### Panel edge finishes

On a fitted opening, supply `panel.fit.returns` during `object_separate_faces`. This continues the body edge as connected faces. For the insert use `fit.thickness`. Start with the open bonnet cut in `curved-panel-cuts`. On a free closed rim after extraction use `connect` with action `extend` and a surface frame instead. See `boundary-extension` for the distance-based profile syntax.

For an opening about one metre wide, try one of the following `fit` fragments. Replace the returns array, keeping the insert thickness and inset. All depths below are in metres. Each station is absolute. Scale acts in the projection plane around the rim centre, so a 0.997 scale shifts a point 0.5 m from the centre by 1.5 mm towards it. The width varies around an irregular opening. Use these profiles for visual edge shaping where an exact constant radius is unnecessary.

- Chamfer the face into a straight wall.
```json
{"returns":[[0.003,0.997],[0.014,0.997]]}
```
- Approximate a rolled lip with three short steps into the wall.
```json
{"returns":[[0.0006,0.998],[0.002,0.997],[0.004,0.9965],[0.014,0.9965]]}
```
- Fold the wall back under the body. The final station comes forward while staying behind the outer skin.
```json
{"returns":[[0.014,1],[0.014,1.01],[0.008,1.01]]}
```

Hide the insert for a close oblique view of the open ends. Then restore it and run `inspect_defects` with `spatial:true` to check the return against the insert and itself. A positive front rim gap alone cannot rule out hidden collisions.

## Panel joints and clear covers

Explain how the parts meet before following a visible contour. Which pieces can move independently? Which surfaces should continue smoothly? What occupies the space behind the opening? Treat inferred clearances as design choices until measured.

- Compare opposing edge paths in section. Give separate panels a consistent reveal and a return or recessed backing where the interior should be hidden. Inspect the corner where three boundaries converge.
- For a transparent cover, fit the cavity, seat, seal and interior first. Check that the cover clears the highest internal feature. Keep its curved skin separately addressable through its face assignment.
- Use `uv_project` on cover faces, `texture_define` with uniform `opacity`, then `texture_assign`. Capture `lit_vertex_colors` from two angles to check parallax and inspect the solid outer surface with `reflection_stripes`. Check the subdivided result as well as the cage when clearances are tight.

## Fitted layers

For a rounded fastening tab, flap, pocket or curved panel independent of the host grid, use extract_surface directly. No vertex arrays needed. This creates a separate object. The anchor is the center of the projection plane outside the source. Rays travel along direction to the first surface. The local Y axis follows up, X points right. Width, height and spacing use mesh units.

```json
{"command":"extract_surface","object":1,"name":"Rounded overlay","anchor":{"position":[0,0,60],"direction":[0,0,-1]},"up":[0,1,0],"outline":{"type":"rounded_rectangle","size":[24,16],"radii":[3,4,4,3]},"spacing":2,"profile":[[0.6,0.25],[0,0.45],[0,0.9],[0.4,1.2],[1,1.2],[1.2,1.1],[1.5,1.2]]}
```

Profile rows are absolute [inset from outline, height toward viewer along reverse ray] from underside to top. A dip forms a seam. Keep insets below each rounded corner radius. For simpler skins replace profile with offset and optional positive thickness. Radii start bottom left, then bottom right, top right, top left. A single radius also works. Alternatively outline type polygon accepts strictly convex CCW points in local XY. Reduce spacing on tight bends. Check for collisions and avoid folded profiles that cross themselves.

To preview, pass object, anchor, up, outline and spacing to surface_region. Bind as patch in a transaction and pass "region":{"ref":"patch.region"} to profile_perimeter with profile or to extract_surface. Both create a new layer. Returned base, boundary, rings and bands identify perimeter rows and connecting faces. Use full responses for long arrays.

To follow existing faces instead, after extend_boundary bound as lip use {"command":"surface_region","object":1,"bands":{"ref":"lip.bands"},"rows":[1,4],"columns":[21,2],"wrap":true,"as":"area"} then {"command":"extract_surface","region":{"ref":"area.region"},"offset":0.4,"thickness":1}. Ranges are zero-based, end exclusive, wrapping columns only. Returns faces and ordered boundary IDs for one disk.

## Boundary extension

For an overlapping fitted tab or panel use extract_surface with anchor, rounded outline and profile. See fitted-layers for the complete example.

Use a free closed rim to make a rolled edge, hem or flange. Supply the object and ordered boundary vertex IDs from query_boundaries (or a closed path selection). Either winding works. Each profile pair is an absolute distance along the continuing surface and a signed offset along the source normal in mesh units. Start at [0,0] (implicit). Reverse the first coordinate to turn back.

```json
{"command":"extend_boundary","object":1,"boundary":{"selection":"hem"},"frame":"surface","profile":[[0,0],[12,0],[13,-1],[12,-2],[2,-2]],"as":"lip"}
```

rings includes the original row. end is the final open row. bands[i][j] is the face between rows i and i+1 at boundary edge j to j+1 wrapping around. For a separate fitted layer take a connected disk of face IDs from the outside bands. extract_surface copies geometry into a new object along averaged patch normals. Offset is the inner clearance. Positive thickness adds an outer skin and closes the sides. Zero makes a single skin. Check tight bends for intersections.

```json
{"command":"extract_surface","object":1,"faces":{"selection":"fastening_area"},"name":"Flap","offset":0.8,"thickness":1.2}
```

## Attached folds

For an existing open rim see boundary-extension (extend_boundary and extract_surface).

For a continuous ear, fin or curled leaf, distinguish the attachment perimeter from the silhouette and internal ridges. A section through an ear might follow this shape.

```text
                  outer rim       inner ridge
                     /\              /\
                    /  \____________/  \___ bowl
    host ____root__/
```

Use `inspect_patch` on the intended disk of host faces. For a simple nested opening, see `boundary-preserving-patch-edits`. For an overhanging rim, save a checkpoint and keep the ordered perimeter before removing the disk with `delete_faces`. Keep those perimeter vertices in the host. Match a closed guide's first point and winding to that row.

`{"command":"quad_strip","object":1,"mode":"append","guides":[[21,22,23,24,25,26,27,28],"root"],"segments":8,"guide_sampling":"landmarks","response":"full"}`

Use actual boundary IDs and a matching guide. Reuse the returned second ring as the next strip's first row. Give the outer rim, groove and inner ridge independent turning points. Where the fold branches, span the interior with a small grid using `surface_add` and raise only the intended arcs. Check the rear silhouette and the attachment edges. Use `inspect_defects` on the edited object if the ridge folds tightly into the bowl. A clean shaded view can conceal intersecting faces.

### Surface queries and binding compatibility

Use `probe_surface` with point and optional end (model coordinates) and exactly one of object (optional faces), reference (frozen), or structure. Read nearest separately from ordered hits. Multiple hits return ambiguous. Check normals and distances before choosing a side. A field ray samples 1024 intervals and can miss tangencies and thinner features. Triangle queries rebuild from current geometry. Compare frozen geometry in both directions with inspect_topology. Use a separate subdivided copy for final inspection.

Existing projects require no conversion. Network sampling defaults to controls, or set sampling to samples to follow the interpolated guide. Saved guide data determines staleness. Rebinding an owned disk requires forget_structure or forget_surface first. Save a checkpoint before detaching, which retains geometry and removes the recipe.

### Retopology across turns

For a folded disk on an existing object, use preview_patch with feature, fit_sheet:true and ridge_patch.sheet.charts. Start with `"charts":{"attachment":7,"rear":5,"rim":4,"front":6}` inside sheet. Keep outline, center, columns, inset and release as usual. Each count controls rows across a strip. Keep a close roll at four rows, increase by twos when needed. Ranges are 2–20 for attachment, 3–16 for rear/front and even 4–16 for rim. Sheet returns shared entry and exit IDs and half-open face ranges into created_faces. The cap uses columns and corner. Use regenerate_feature with charts such as ["front","cap"] to preserve the exterior of that edit. Count changes need full retopology. Release describes physical separation. Keep flush sections at zero, taper over several controls and reserve full release for the free edge. Check the underside, silhouette and subdivision before accepting.

For a separate cage over a structure, supply options.spacing and options.network like
`{"charts":[{"id":"left","edges":["base","join","-upper","-west"],"normal":[0,0,1],"hit":0},{"id":"right","edges":["eastBase","east","-eastTop","-join"],"normal":[1,0,0],"hit":0}],"counts":{"join":6}}`.
Edges are open form guides in winding order with coincident endpoints. Prefix minus to reverse. Place guides directly on the surface. Their arc-length samples are fixed during fitting. Set sampling to samples for spline interpolation. Counts lock entire opposite-edge chains. Each interior ray starts outside along positive normal and travels inward. Set zero-based hit explicitly, check probe_surface, and split where the order changes. Default max_jump is twice spacing from the interpolated point. A single row has no interior rays. Use locked:true for stationary charts. Inspect_structure with chart gives its range and frame. Preview_structure with charts selects a fixed-layout edit. Changed guide users are included automatically, outside faces remain fixed. Read layout.affected, seam vertices and normal_jump_max_degrees. Selection masks writes after recomputing the layout. Seed and network remain mutually exclusive.

## Boundary routes

For a connected collar, use connect strip with object, mode append and closed true. Each sections row may mix existing vertex IDs and new [x,y,z] positions. Use IDs for fixed rims. Coordinate coincidence does not weld vertices.

For ordered closed ID loops on one object, omit sections and supply route and loops. The first rim count must be divisible by four (8 to 2048). Set face_budget for a total object face limit. Input winding and cyclic starts are normalized. Preview before applying.

- transition takes [fine,coarse] in a 2:1 ratio. Two staggered reduction phases compete on p95 aspect. Review operation.routes and operation.irregular alongside the silhouette. Best for aligned similar cylindrical rims.
- branch takes [trunk,outletA,outletB] in a 2:1:1 ratio. Use parallel cross-sections and separated outlets. The split follows the line between outlet centers. A central saddle joins the two transitions.

Routes preserve existing faces. Check intersections and pole placement after joining. A convexity or count error needs revised boundaries. For constant-width walls in retopologize preview, use consecutive opening guides with matching projected landmarks at distinct depths.

## Transport and sampling

Use deform section with object, vertices, origin, initial normal and width_axis toward the bend. Add bend with positive length and either angle_degrees (a circular arc preserving centerline length) or path (2–4096 ordered XYZ centers starting at origin). Path stations use cumulative distance normalized to the supplied original length. The initial normal sets the starting tangent. Subsequent tangents use adjacent segment bisectors and shortest rotations, with optional cumulative roll_degrees. Review tight turns for self-contact. Do not combine bend with section scaling.

For unlocked XYZ rows on a new connect strip, preview:true and compare_layouts:true return geometry.alternatives. Both use the proposed face budget factorization. One interpolates uniformly in sample index and one weights intervals by distance and turn. Compare measured quality and bidirectional sampled surface deviation with the original before choosing an apply. Deviation samples up to 256 vertices per direction against triangulated strips. It cannot recover an unsupplied analytic curve. Omit comparison for locked stations or fixed seams.

## Rolled strips and physical checks

For connect strip, supply two corresponding sections (base and terminal margin). Add roll with unit direction axis, thickness (positive number or one per column), rows (2–128) and max_move. The intermediate surface rises from linear interpolation toward a raised lip and turns through two bands to the fixed margin. Travel is measured from the interpolated position. Optional sphere with center and radius bounds the intermediate positions along the axis. Endpoint positions stay fixed. Preview against the actual obstacle to catch contact between vertices.

inspect_topology accepts constraints for the whole object, including when quality metrics concern a smaller selection. Optional sphere reports minimum signed clearance over triangulated faces. Optional rays takes up to 4096 start/end segments, cast from behind the host toward the outside.

- kind flush expects a single hit within tolerance of target.
- kind return expects host, underside and exterior in that order. Supply min_gap and thickness [low,high]. Projected distances follow the supplied ray. Normal distances follow the local underside triangle normal to first contact in each direction. Missing or extra layers fail. Inspect the positions and normals near boundaries. Samples do not guarantee continuous clearance or identify semantic parts.
- subdivide true repeats checks on a disposable one-level refinement. Review failed sample indices and worst_index. Subdivision face IDs belong to the temporary copy.

Object previews of connect strip, retopologize preview and fit reference accept the same constraints. A failed check returns measurements without an apply. Change the proposal and preview again. These checks are opt-in, with no persistent constraint state.

## Project styles

New models open in Project style with simple_lit as the fallback. Saved camera and render choices take precedence. Legacy files keep their original view and standard_pbr fallback. Use material_source with style_only true and the current mesh revision to read default_shader, preset slots and the active style. Author styles in atk-materials in the same project. Bindings resolve by texture name, with the default for unmatched faces. Open the shader menu in the viewer toolbar. Project default follows the active style. A named style keeps texture bindings and screen effects. A material instance applies its parameters across the mesh, while a custom shader uses graph defaults across the mesh. These choices are saved per workspace and viewer mode without editing Materials. Reopen the menu to refresh available choices. No reimport is needed for shader-only changes. Texture edits still require material_import. Project style is a WebGL viewer option and is independent of offline capture and GLB export.

Project styles may include ordered screen effects. material_source with style_only returns their names in render order. Geometry is sampled before wireframes and guides. Use Materials pipeline_compile to export the screen shaders. For buffer semantics see the Materials project styles reference.

### Review a formed shell

For a folded panel, sweep one closed section with explicit sheet thickness, a crown and a return along the fold. Place more path stations at the turn. Keep the cowl seam, wheel lip and removable trim separate. Use a through feature in mold_panel for a lamp bucket, then revolve the seat, bezel and lens around the same axis. In a section view check the lens against the outer lip and the rear wall.

Use one revision-guarded transaction per editable dimension. Query object IDs first. When replacing a complete single-slot part, record the old faces and texture, create the replacement, join into the original ID, and delete just those old faces with orphan removal. Reproject UVs before assigning the texture and apply shade_smooth with area_weighted true where broad planes meet narrow bevels. Preserve authored UVs on untouched parts. Reopen and check the exported triangle count, not just polygon counts. Compare inspect_defects object pairs with include_neighbors true before and after each clearance change. Page through the full result. Review topology, orientation and reflection_stripes separately from paint.

For an offline studio check, submit a clean material capture:

```json
{"command":"capture","mode":"material","clean":true,"review":"studio","width":1080,"height":640,"center":[0,0.94,0],"zoom":179,"yaw":-43,"pitch":16,"light_yaw":0,"light_direction":128,"environment_intensity":0.5,"exposure":-0.6}
```

For capture_views or a saved inspection, put review at the named entry level, camera fields in view, and the four light and exposure fields in lighting. Keep the original request for exact replay. Omit review to restore the ordinary capture. Unknown presets fail before rendering. No external environment file is needed.

Studio v1 uses the existing material room, specular response and display transform. It filters directional shadows on visible geometry and a neutral ground at the lowest visible vertex along Y. Hiding wheels can move the floor. The floor receives shadows without occluding geometry. The shadow map approximates transparency, ignores per-texel masks and uses a single key light. Contrast filtering softens diagonal steps and can soften fine detail. Use raw diagnostic modes for measurements. This preset does not change interactive WebGL or save lighting into the asset.

### Linked radial patterns

Use object_instance with array.axis and array.pivot for a full ring around a world-space axis.

```json
{"command":"object_instance","object":1,"name":"Stud","array":{"count":7,"axis":"X","pivot":[0,0.47,1.65]}}
```

The master occupies the first position. Seven new linked objects make eight equally spaced positions. Each copy rotates around the pivot, including its local origin. Axis accepts X, Y or Z. The existing 1–256 copy and 150,000 new vertex limits apply. Omit linear step and value. The result lists new IDs in station order. Undo removes the array as one edit.

For a cut pattern, pass the master and the returned copy IDs as `solid_boolean.tools` with `operation:"difference"`. Set `consume_tools:true` for a disposable ring. Include every linked copy and keep the base for later edits. A Boolean accepts at most 64 tools.

For staggered rows, start each row with its own master at the desired angular offset. To resize an unscaled radial array, supply its ordered copy IDs in array.members, the same master, axis, pivot and name prefix, and a new count. For example, use {"command":"object_instance","object":1,"name":"Stud","array":{"axis":"X","pivot":[0,0.47,1.65],"members":[2,3,4,5,6,7,8],"count":5}} to keep IDs 2 through 6, remove copies 7 and 8 and redistribute the retained copies. Guard the revision and keep the returned IDs for subsequent edits. Growth appends copies. Reordered, scaled or independently repositioned members are rejected. Omit members only when creating a new ring. Geometry edits on the master propagate through the linked copies.

## Construction warnings

Use `{"command":"inspect_defects","spatial":true,"quality":{"ground_y":0,"max_aspect":40,"gaps":[{"a":{"object":1},"b":{"object":2},"max":0},{"a":{"faces":[10]},"b":{"faces":[20]},"min":0.002,"max":0.004}]}}` with actual IDs. Read `quality.warnings` separately from defect counts and coverage. Ground and sliver checks report the worst selected face per object. Aspect is longest edge divided by shortest altitude after triangulation. Narrow the selection if truncated (64 warnings).

Supply up to 16 explicit pairs independent of selection. Use max zero to flag floating fittings. Sample separate patches along a seam to check consistency. Each pair measures only nearest unsigned distance in metres within inspection tolerance. Contact alone cannot prove support or exclude penetration.
