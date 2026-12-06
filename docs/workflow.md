# Mesh modeling workflow

Use the brief and the intended viewing distance to choose how to build or edit the asset. On a resumed task, inspect the current mesh, references and saved views. Existing geometry can be reshaped as the brief requires.

## References and guides

Use `query_mesh` for current object IDs, `query_resources` for linked sources and work-in-progress images, and `query_reviews` for saved inspection setups. Link a new source with `resource_add`. Use [Form Guides](command-reference.md#form-guides) when a world-space profile, cross-section or boundary helps you place geometry. Use `capture` with `form_guides:true` to inspect it alongside the mesh.

## Choosing an inspection

Use `capture` for a single view. Use `review_define` and `review_run` to repeat the same framing and measurements as the mesh changes. A preset with named `views` renders a labeled contact sheet and individual images. For examples see [Saved reference reviews](command-reference.md#saved-reference-reviews). Keep a run or capture with `resource_add` when it will be useful to compare an earlier revision.

- Generating inside an existing object requires explicit `mode:"append"` or `mode:"replace_region"`. Query components before appending; replace a named region when iterating the same part. Bounds overlap warnings are candidates, not surface-intersection findings.
- Distinguish object joining, face deletion, bridging and welding. `object_join` combines ownership only. `delete_faces` requires an explicit orphan-vertex choice. Preview a multi-step repair with protections, read the final report, then commit the accepted `preview_id` with its revision. A changed revision requires a fresh preview.
- Scope `inspect_defects` to the changed surfaces and their neighbors for local overlap checks. Use `measure_clearance` for unsigned surface separation and `inspect_volume` for protected-box intrusion. Check moving interfaces in representative poses. Read completeness and limitations. Record intentional contact only for explicit face or region pairs with reasons.
- Save fixed camera presets for player height and comparison angles. A written brief can use camera-only `review_run` presets with scoped dimensions, clearances, and protected volumes. Include wireframe, tessellation, or defect reports where the planned edit needs them. Reference presets can also render overlays. Change framing through `review_update` and read the evidence before assessing. Use named regions and recorded construction parameters where practical.
- Plan edge flow around curves, recesses, seams, and parts expected to move or change. A flat static cap can use a planar n-gon. Compare clean `topology` and `tessellation` captures before accepting a complex panel or preparing export. Use `retriangulate_region` for a planar patch that needs a better fill. Rebuild warped or edit-sensitive surfaces with deliberate loops and validate one likely future edit.
- Verify camera framing with a capture before running a new preset with clearance or defect checks. Reuse a successful transaction preview receipt while its revision is current.
- For a connected patch edit, use `inspect_patch` to get the directed perimeter and `replace_patch` to keep it fixed while changing the interior. Use transaction boundary guards and fixed-camera preview images to check that the edit preserves surrounding features.

- Use the native mesh CLI for geometry creation and localized edits. Do not replace a mesh with a modeling script. Preserve existing objects and stable IDs where practical.
- Use the project-root viewer to discover meshes. Run a separate API-only editor with `atk-mesh --workspace PATH --port PORT` for each mesh being edited. Send commands and batches to that editor's port.
- Batch prepared sequences with `atk-mesh-cli --port PORT --batch --input FILE` or pipe a JSON array into `atk-mesh-cli --port PORT --batch`. One invocation sends up to 1,024 commands in one request and returns one JSON line per attempted command. The server runs them in order and stops at the first failure. Earlier edits remain applied. Send separate requests when a later command depends on a returned ID, revision, or review result. Read the `batch-commands` help topic for examples.
- For reference matching, register named image landmarks and mesh bindings with `reference_landmarks`. Calibrate framing with trusted anchors using `fit_reference`, then inspect independent regions with `project_reference` and overlay captures. Image targets are original-image pixels, not crop-local pixels. Do not deform trusted geometry to compensate for a bad camera. Single-view residuals do not establish depth or material accuracy.
- Treat concepts and drawings as approximate observations: perspective and local proportions may be inconsistent. Use plausible camera bounds and trusted anchors, inspect independent regions, and preserve coherent geometry rather than forcing every residual to zero. Document ambiguous or inferred structure.
- Keep `project.json`, `workflow.json`, resource files and `sessions/` together when moving the workspace.
- When a CLI limitation, error, or gap in guidance blocks progress, forces a meaningful workaround, or repeatedly misdirects the work, submit one report per distinct issue with `feedback_submit`. See the `cli-feedback` help topic or run `atk-mesh-cli --help`.
