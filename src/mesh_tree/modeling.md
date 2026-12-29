# ATK-Mesh filesystem modelling

## Choose a workflow

- `tree revise SOURCE NEW OP PATH ARGS` reads a saved JSON or native workspace
  and creates a separate native result. Use a fresh destination. To undo,
  resume from SOURCE. Use `tree migrate SOURCE NEW` for a copy without edits.
- `tree update ROOT OP PATH ARGS` edits a native workspace in place. Close the
  editor first. Small writes can still involve scanning and linking many files.

For checked file exchange, see `tree help compatibility`.

## Repeated in-place edits

Run `atk-mesh-cli tree update ROOT --stream` once to avoid launching a
process per edit. Write one JSON array of argument strings per stdin line.
For example, with an existing corner selection, send

    ["move","objects/1/selections/corner","0","0","0.01"]
    ["move","objects/1/selections/corner","0","0","0.02"]

Read one JSON reply per line. Each request locks and reloads the current
workspace independently. Other writers can edit between requests. Use "--"
inside a single array for operations that must commit together. The first
error ends the stream with a failure reply and nonzero exit status. Earlier
commits remain saved. Close stdin to finish.

## Managed sparse updates

Use `tree sparse SOURCE NEW` to make an opt-in schema 5 workspace. Do this
once before repeated local edits. Use `tree update NEW ...` as usual.
For example, given a named selection on object 1, run

    tree sparse model trial
    tree update trial move objects/1/selections/top 0 0.01 0
    tree migrate trial editable

The last step materializes the current mesh as editable schema 4. Use
`tree sparse trial compact` for a fresh compact schema 5 copy. Both require
a new destination. Keep the source for session history.

Only edit managed workspaces through Mesh. Files under tree-* are a base
snapshot plus positions.log and sometimes positions.spare. Keep both logs.
Local saves recycle old pages incrementally. tree_files.maintenance_bytes
reports the bytes copied during a save. Base files omit current geometry or bounds
on their own. Keep the manifest, full generation and textures together.
Outside changes to individual files are not monitored. Eligible vertex
edits append changed pages. Use schema 4 for direct file edits or older
readers. Connectivity indexing increases setup and disk use. To index an
older managed tree, run `tree sparse OLD NEW` with fresh output.

For local topology updates, use current Mesh IDs from queries. The base
files may be stale. These examples each start from the original object.

    tree update trial split-edge objects/1 1 2 0.5
    tree update trial split-face objects/1 1 1 3
    tree update trial inset objects/1 1 0.02 -- extrude objects/1 1 0.05

The index follows incident faces across seams and appends changed pages.
New faces keep the parent patch ID. tree_files.patches_processed counts
the source patches visited. A single log write with no reused files
indicates a sparse save. UVs, colors, rigs, instances, edge or path
selections, mixed command kinds or cross-object batches can require a
full save. Rebuild or compact with tree sparse to refresh the base.

## Native modelling

Paths refer to resources inside the current
generation. Never include the generation name. The following examples omit
the executable name.

    tree branch bird trial
    tree update trial section objects/4 tail --axis x --at 0.35 --tolerance 15mm
    tree update trial select-falloff objects/4/sections/tail soft --falloff 30mm
    tree update trial relax objects/4/selections/soft --iterations 3 --strength 0.25 --limit 2mm --preview
    tree update trial relax objects/4/selections/soft --iterations 3 --strength 0.25 --limit 2mm
    tree update trial inspect-continuity objects/4/selections/soft --limit 5
    tree compare bird trial
    tree promote trial bird

Branch requires a new destination. Compare uses shared vertex IDs and reports
counts and distances. Promote requires the original parent at its original
generation. It publishes the candidate as a new generation of the parent.
Use compare with multiple candidate paths for side-by-side measurements.

## Addressing and options

Use `tree update ROOT COMMAND PATH [NAME] [OPTIONS]`. Chain operations with
a standalone -- for one publication. --preview validates the whole update
without saving. A failing step aborts the batch. For a persistent trial use
branch or `tree revise ROOT NEW COMMAND ...`. Inspect commands produce JSON
on stdout, which can be redirected to a report file outside the workspace.

PATH can be objects/1, objects/1/selections/name or objects/1/sections/name.
Selection producers take a destination name after PATH. Use lowercase letters,
digits, underscores and hyphens. Membership is a snapshot. Re-run the selection
to refresh it. Topology changes can invalidate and remove named selections.
See vertices.tsv and bounds.toml in each directory and membership.toml for
typed selections. All are generated previews.

Pass values as JSON, plain strings, or @path to JSON. A single JSON object
or @file can replace the options. Quote arrays in the shell. Scalar lengths
accept mm or cm assuming one mesh unit per metre. Angles use degrees.
Axis defaults to x. Width and height follow cyclically (y,z for x).
All geometry uses object coordinates.

## Select

- select-vertices --vertices [1,2], select-edges --edges [[1,2]],
  select-faces --faces [1], select-path --vertices [1,2,3] [--closed]
- select-connected --seed 1, select-loop --edge [1,2] (ordered continuation
  until ambiguous), select-ring --edge [1,2] (opposite edges across quads)
- select-grow and select-shrink --steps 1, select-boundary
- select-curvature --min 0.1, select-normal --normal [0,1,0] --min 0.8
- select-near --point [0,0,0] --radius 20mm
- select-mirror --axis x --tolerance 1mm (reflection around zero)
- select-combine --other objects/1/selections/b --mode union, intersection
  or subtraction. Set operations work on vertex membership.
- select-falloff --falloff 20mm stores smooth radial weights.
- section --axis x --at 0.35 --tolerance 15mm stores a vertex band in sections.
  Use inspect-section for actual plane intersections.

## Deform

Use --strength 0..1, --iterations N, --axis x|y|z, --pivot [x,y,z],
--space object, --falloff R (Euclidean), --blend N (edge steps),
--pin endpoints or a selection path, --preserve-boundary, --mirror x
[--tolerance D], and --limit D for total displacement. Position edits
retain UVs automatically (--preserve-uv). On smoothing, --preserve-volume
restricts movement to tangent planes, an approximation. Large offsets may
fail native face validation. The native limit is 16384 offsets per step.

- grab, slide, section-move take --delta [x,y,z] or --axis y --distance D.
  Slide projects the delta onto the tangent plane.
- inflate --distance D, bulge --radius R --distance D, pinch, crease --distance D,
  round --radius R, flatten (fitted plane or explicit axis), align --axis y
- smooth averages neighbors, relax redistributes tangentially, fair smooths
  along normals. Use small strengths and inspect after each pass.
- section-resize scales transverse spans, section-shape fits an ellipse.
  Both use --width W --height H. reshape and fit-profile interpolate
  --profile [[station,width,height],...] along the selected axis. The former
  scales the original cross section and the latter uses elliptical radii.
- bend and twist --angle 20, taper and stretch --factor 1.1, wrap --radius R
- project --target 2 --axis z uses the nearest hit along either axis direction.
  shrinkwrap --target 2 uses the nearest triangle. Optional --distance adds
  an offset along the source normal.
- straighten projects an ordered path onto its endpoint line. distribute
  spaces it evenly on that line. Use --pin endpoints.
- slide-loop --axis x --factor 0.2 moves along transverse edges. Use a signed
  fraction strictly between -1 and 1.

## Construct and repair

Native operations accept their usual JSON fields. CLI flags replace
underscores with hyphens. For example, use `tree update ROOT insert-loop
objects/1 --edge [1,2] --factor 0.3`.

- loft objects --contours @contours.json, sweep objects --profile @profile.json
  --path @path.json. A selected path can also supply sweep coordinates.
- bridge, bridge-loops and loft accept two ordered paths via PATH and --other,
  or --loops [[...],[...]] on an object.
- insert-loop uses the first selected edge. dissolve and bevel take edge sets
  or --edges. Bevel takes --width, --segments and --corner-mode.
- extrude-region and inset-region take a face set and --distance.
  create-opening deletes the selected faces and defaults to removing orphans.
  fill accepts an ordered path or --vertices.
- replace-region uses replace_patch fields including the ordered boundary
  and interior/polygons or grid layout. reroute-flow uses reroute_edge_flow
  with an existing --guide and faces. Both accept a face selection.
- thicken --thickness D works on an open surface. weld uses exact coincidence
  with --expected-removed-vertices N as a count guard.

## Inspect

Per-vertex reports support --min, --max, --limit and --save NAME to capture
all matching vertices independently of the output limit.

- inspect-curvature reports mean 1 minus neighboring normal dot product.
  inspect-continuity reports the largest adjacent normal angle in degrees.
- inspect-density reports mean incident edge length. inspect-flow reports
  valence, or invokes native guide analysis with --guide and --radius.
- inspect-silhouette --axis z estimates contour vertices from normal sign
  changes and open boundaries. inspect-symmetry measures reflected error.
- inspect-deviation --target 2 samples vertex-to-surface distance.
  inspect-clearance --target 2 measures closest surface separation.
- inspect-section --origin [0,0,0] --normal [1,0,0] --width-axis [0,1,0]
  and inspect-intersections run native diagnostics on the object.
  Native reports do not support --save.

Simple vertex and weighted deformation updates can load only incident
patches. Expanded selections, mirrors, geometry targets, complex metadata,
topology operations and previews can require the full document. Check
tree_files.patches_processed in the update receipt.

## Fitted garment features

- inspect-surface-region objects/ID takes --anchor, --up, --outline and --spacing.
  Preview the footprint before using extract-surface or profile-perimeter
  with the same projection and a profile of [inset,height] pairs.
- set-guide guides --name NAME --points XYZ_ARRAY --closed defines a loop.
  cut-panel objects/ID --panel SPEC separates a panel using its guide,
  name, normal and positive gap. Inspect the host and insert separately.
- sculpt-profile objects/ID --strokes ARRAY supports tapered folds.
  shade-smooth objects/ID --angle 60 sets smoothing.
- delete-object objects/ID removes one whole object. Branch before replacing a feature.
- tree export-glb WORKSPACE NEW.glb reads the current generation without editing it.

## New assets

Start a blank workspace with tree new NAME. Use tree update NAME with
extrude-polygon objects or revolve objects for profiles, duplicate objects/ID
for repeated components and rotate-object objects/ID with --value and --pivot.
Use subdivision objects/ID --levels 2 --name New for a new smooth surface.
Use color objects/ID --color [r,g,b] for linear vertex colour. Use uv-project
objects/ID --mode box for projection. Use uv-unwrap objects to create
a shared layout, or uv-pack objects to repack existing complete UV islands.
Both accept --resolution 1024 --padding 2 and replace prior projection
bounds on affected faces. Baking sets the bounds to the tile interior.

## Production and rigid animation

Run these with tree update WORKSPACE. Use tree revise SOURCE NEW for
destructive work on a copy. Global commands take objects as their path.

    inspect-budget objects
    decimate objects --target 17000 --protect [8,12] --sharp 55
    decimate objects/1 --target 400
    atlas-bake objects --name gear --size 512 --tiles '[{"objects":[1],"color":[89,96,65],"roughness":140},{"source":"metal"}]'
    material-consolidate objects
    join objects/1 --objects [2,3]
    pivot-set objects/4 --pivot [0,0,0.04]
    parent objects/4 --parent 1
    clip-create objects --clip Open --duration 0.6
    keyframe objects/4 --clip Open --keys '[{"time":0},{"time":0.6,"rotation":[-47,0,0],"translation":[0,0.002,0]}]'
    clip-sample objects --clip Open --time 0.3 --render '{"mode":"material","width":512,"height":512}'
    inspect-motion objects/4 --target 1 --clip Open --steps 18

The budget uses editable vertices, triangles after tessellation, stored
RGBA8 bytes without mipmaps and an estimated GLB primitive count.
Decimation triangulates eligible faces and collapses compatible edges.
It preserves boundary and seam vertices, tests sharp edges in degrees
and rejects local flips. Check the achieved count. Minimum reachable
counts vary by topology. Protect custom-normal panels. Work on unskinned,
unique objects. Inspect close views before accepting a reduction.

Run tree generate-lods SOURCE NEW_DIRECTORY 17000 12000 to write independent
lod0 and lod1 workspaces from one source. Targets must decrease. Verify the
individual receipts and use tree export-glb on each workspace.

Atlas tiles accept a source texture name (implicitly all faces using it)
or object IDs with sRGB color, roughness and metallic bytes. A source tile
uses the existing maps and cannot also specify objects or overrides.
Use separate tiles for distinct materials. Use normal_png
for a square normal map, with optional integer repeat. Supply --tiles @file.json
for large lists. Requires complete normalized UVs. Size is 16 to 2048 pixels,
at least 16 per tile. Square tiles resample inputs with two pixels of padding.
Use opaque double-sided flattened materials. Color swatches replace vertex
paint in their scope. Consolidation deduplicates identical textures and
discards unbound textures. Join retains face materials and uses the target's
object shading settings. Join before setting parents or tracks.

Pivots are absolute rest positions. Parent 0 detaches. Object keys use
seconds, local displacement and XYZ degrees. Matching times are replaced.
Translation is linear and rotation uses quaternion interpolation. Add
intermediate keys for easing. Each clip is independent of skinning.
Sample returns world origins and XYZW rotations, optionally png_base64.
Motion inspection reports the first intersecting triangle pair per
sample including endpoints. It is not continuous collision detection.
Export rigid node tracks with tree export-glb.


For untextured masters, tree generate-lods SOURCE OUTPUT --reunwrap 13000 10000
regenerates UVs per level after reduction, allowing old seams to collapse.
The source is read once. Apply atlas-bake after this step.
Use tree export-glb WORKSPACE NEW.glb --compact to share compatible
corners per primitive, retaining normals, UV splits and mirrored seams.
Optionally pin fitted assemblies across levels. For example, use
tree generate-lods SOURCE OUTPUT --reunwrap --protect '[4,16,80]' 13000 10000
to keep the topology and positions of objects 4, 16 and 80 at both levels.
Re-unwrapping still changes their UV coordinates.
