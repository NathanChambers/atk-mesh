# Mesh modeling workflow

## Choosing a construction strategy

For a new asset, send one help intent with the shape, finish and any known command names. Reuse its signatures directly. Use `modelling-intent` to establish art direction before laying out the main forms. For a continuous turned form use a single revolve profile through all sections and paint ring ranges. Inspect the preview and resolve unintended intersections before finishing.

For existing work, start with `{"command":"query_mesh","kind":"objects"}` for object IDs. Use `query_resources` for linked sources and work-in-progress images and `query_reviews` for saved inspection setups. Link a new source with `resource_add`.

Start manufactured objects with `construction-and-feature-importance` for shape and assembly. Use `hard-surface-modeling` to choose geometry, edge treatment or mapped detail at the intended viewing distance.

For figures read {"command":"help","topic":"character-construction"} before choosing topology. Check the shoulder, hip and face studies before extending them.

For organic character heads read {"command":"help","topic":"anatomical-edge-flow"} and {"command":"help","topic":"edge-networks"}. Establish front and profile volumes. Use surface_add flow to build the orbital and muzzle loops and shared cheek rows first. Check a shaded study at three angles before filling the skull. Judge the final shaded forms separately from the topology.

For connected features, sketch the paths between them as well as their outlines. On a face, follow the brow through the nose and the lower orbit through the cheek to the mouth corner. A narrow row at every junction leaves no room to redirect flow. Inspect the first opening in wire view and check correspondence.rows[].spacing for bunched samples. Adjust the surrounding surface together with the rim. For a partly free fold, verify a flush root, a gap behind the released portion and shared edges with the support. Run inspect_defects across all objects as well as the individual surfaces.

Scale the process to the job. A single edit can go directly to action help. For a complex form, use these decisions before committing resolution.

1. Identify landmarks, silhouettes and depth relationships. Take an imaginary cut through the hardest junction. Decide which surfaces continue, separate or turn back.
2. Describe the primary masses with sparse guides or a structure. Distinguish measured contours from required mesh edges. Compare a continuous surface with a local patch or a shared guide network where directions change.
3. Use the first assembled view to judge proportions. Add another angle if depth is unclear. Correct visible silhouette problems before adding detail.
4. Test one junction in context. Trace edge paths into both neighbours. Reserve transition space and pin only genuine constraints. If every local cut travels around the whole asset, reconsider the layout.
5. Add density where curvature requires it. Inspect the cage, one subdivision and a section through an attachment. Check shape, flow, spacing and intersections independently. A closed mesh can still have an unintended crease.

Use help with an intent from the list below. Add object and faces for an existing region. Follow the returned technique, then request family and action help for exact fields. Keep preview suggestions visible when summarising results. All these reads work inside Mesh.

- Volume first for proportion and silhouette.
- Intersecting profiles for shared directional surfaces.
- Surface-integrated detail for a continuous local change.
- Branch junction for splitting paths.
- Folded relief for partial attachment and a free return.
- Nested openings for apertures and cavities.
- Density transition for a change in resolution.
- Surface refinement for pinching and curvature.

Use the brief and the intended viewing distance to choose how to build or edit the asset. On a resumed task, inspect the current mesh, references and saved views. Existing geometry can be reshaped as the brief requires.

For realistic character work, follow [Layered character geometry](command-reference.md#layered-character-geometry) or read the `layered-character-geometry` help topic. Review body junctions and garment fit in neutral shading before investing in equipment detail.

For work expected to go beyond a blockout, use the [Silhouette and finish pass](command-reference.md#silhouette-and-finish-pass). Treat the outline as editable unless the user approved it; repeat the same checks after reshaping it.

## References and guides

For a new mesh, sketch the few guides that decide where the first faces belong. On an existing mesh, apply the same approach to the feature you are revising.

1. **Establish the volume.** Use `form_guide_set` for the silhouette in its defining view. Add a profile or cross-section where depth is ambiguous. Check the layout from a second angle.
2. **Mark the construction decisions.** For an eye, trace the lid opening as a closed `edge_flow` guide and add open paths toward the brow and cheek. For a mounting collar, draw the seat as an `attachment_footprint`. Add an `attachment_axis` from the seat toward the rim when direction matters. Mark the sharp lip with `crisp_transition` or the rounded root with `blended_transition`. Choose the marks that affect this build.
3. **Build one coarse feature against the guides.** Read the ordered world-space points with `query_form_guides`. On the eye, lay out the first strip along the lid and reuse its boundary vertices as you extend toward the cheek. On the collar, use the footprint points for the base ring and place the rim along the axis. The surface commands create the vertices and faces.
4. **Check before adding density.** Capture the blockout from the defining views with `form_guides:true`, then hide the overlay and inspect the silhouette and shading. The guides stay fixed while you revise the mesh. If the design target changes, update its named guide.

For fingers, thumbs and hinged parts, block out the straight segments and bend axes with [joint guides](command-reference.md#joint-guides). Check the thumb pad direction from a second view before fitting the surface around the joints.

After the first complete pass, run the [Critical review](command-reference.md#critical-review) at the intended viewing distance. Keep the original views for comparison and repeat any checks affected by corrections.

## Choosing an inspection

Use `capture` for a single view. Use `review_define` and `review_run` to repeat the same framing and measurements as the mesh changes. A preset with named `views` renders a labeled contact sheet and individual images. For examples see [Saved reference reviews](command-reference.md#saved-reference-reviews). Keep a run or capture with `resource_add` when it will be useful to compare an earlier revision.

For a close-up prop, pair a material overview with tightly framed inspection views. Each named view accepts its own `mode` and optional `visibility` object. Visibility on a named view replaces the preset filters for that view. Use `reflection_stripes` on glossy curved parts to see where the bands kink or ripple. Check the same framing in `shaded` and `tessellation` to see how the issue relates to the silhouette or triangulation. Set a smaller width and height in the view camera for quick checks.

For a head, establish the silhouette and place fixed landmarks for the brow, lid corners, nose tip, mouth corners, chin, and ear attachment before detailing. Use one orthographic front view and one profile view. Each named view can select its own `form_guides`, and both can share the preset's `landmark_pairs`. Bind the corresponding mesh landmarks as you build, then run the same preset to check width and projection before spending triangles on fine folds. Lay out the eyelid and mouth edge paths as part of the surface construction so they have room to transition into the surrounding face.

```json
{"command":"review_define","name":"Head proportions","landmark_pairs":[{"target":"nose tip target","actual":"nose tip mesh"}],"views":[{"name":"Front","mode":"shaded","view":{"yaw":0,"pitch":0}},{"name":"Profile","mode":"shaded","view":{"yaw":90,"pitch":0}}]}
```

- Generating inside an existing object requires explicit `mode:"append"` or `mode:"replace_region"`. Query components before appending; replace a named region when iterating the same part. Bounds overlap warnings are candidates, not surface-intersection findings.
- Distinguish object joining, face deletion, bridging and welding. `object_join` combines ownership only. `delete_faces` requires an explicit orphan-vertex choice. Preview a multi-step repair with protections, read the final report, then commit the accepted `preview_id` with its revision. A changed revision requires a fresh preview.
- Scope `inspect_defects` to the changed surfaces and their neighbors for local overlap checks. When functional fit or movement matters, use `measure_clearance` for unsigned surface separation, `inspect_volume` for protected-box intrusion and representative poses for moving interfaces. Read completeness and limitations. Record intentional contact only for explicit face or region pairs with reasons.
- Save fixed camera presets for player height and comparison angles. A written brief can use camera-only `review_run` presets with scoped dimensions, clearances, and protected volumes. Include wireframe, tessellation, or defect reports where the planned edit needs them. Reference presets can also render overlays. Change framing through `review_update` and read the evidence before assessing. Use named regions and recorded construction parameters where practical.
- Plan edge flow around curves, recesses, seams, and parts expected to move or change. For curved sections that will bend or subdivide, read `loft-topology` before choosing diagonals. A flat static cap can use a planar n-gon. Compare clean `topology` and `tessellation` captures before accepting a complex panel or preparing export. Use `retriangulate_region` for a planar patch that needs a better fill. Rebuild warped or edit-sensitive surfaces with deliberate loops and validate one likely future edit.
- Verify camera framing with a capture before running a new preset with clearance or defect checks. Reuse a successful transaction preview receipt while its revision is current.
- For a connected patch edit, use `inspect_patch` to get the directed perimeter and `replace_patch` to keep it fixed while changing the interior. Use transaction boundary guards and fixed-camera preview images to check that the edit preserves surrounding features.

- Use the native mesh CLI for geometry creation and localized edits. Do not replace a mesh with a modeling script. Preserve existing objects and stable IDs where practical.
- Use the project-root viewer to discover meshes. Run a separate API-only editor with `atk-mesh --workspace PATH --port PORT` for each mesh being edited. Send commands and batches to that editor's port.
- Batch prepared sequences with `atk-mesh-cli --port PORT --batch --input FILE` or pipe a JSON array into `atk-mesh-cli --port PORT --batch`. One invocation sends up to 1,024 commands in one request and returns one JSON line per attempted command. The server runs them in order and stops at the first failure. Earlier edits remain applied. Send separate requests when a later command depends on a returned ID, revision, or review result. Read the `batch-commands` help topic for examples.
- For reference matching, register named image landmarks and mesh bindings with `reference_landmarks`. Calibrate framing with trusted anchors using `fit_reference`, then inspect independent regions with `project_reference` and overlay captures. Image targets are original-image pixels, not crop-local pixels. Do not deform trusted geometry to compensate for a bad camera. Single-view residuals do not establish depth or material accuracy.
- Treat concepts and drawings as approximate observations: perspective and local proportions may be inconsistent. Use plausible camera bounds and trusted anchors, inspect independent regions, and preserve coherent geometry rather than forcing every residual to zero. Document ambiguous or inferred structure.
- Keep `project.json`, `workflow.json`, resource files and `sessions/` together when moving the workspace.
- When a CLI limitation, error, or gap in guidance blocks progress, forces a meaningful workaround, or repeatedly misdirects the work, submit one report per distinct issue with `feedback_submit`. See the `cli-feedback` help topic or run `atk-mesh-cli --help`.
