---
name: atk-mesh
description: Create, edit, inspect, render, or export 3D meshes in atk-mesh. Use for modeling requests in a project, including turning existing artwork into a 3D asset, or when the user names atk-mesh.
---

# atk-mesh

Use the public modeling families for new work. Send command and action at the top level with the usual arguments. For example, use {"command":"retopologize","action":"preview","feature":"fold","fit_sheet":true,"object":1,"faces":[1],"ridge_patch":{...}} on a suitable disk and execute the returned apply unchanged. Use {"command":"refine","action":"subdivide","source":1,"name":"Check","levels":1} for a separate smooth check. Most edits support preview:true for an impact report and revision-guarded apply. The preview action itself needs no preview flag. Earlier examples use supported replay names.

- deform — `shape_region` → `region`, `shape_section` → `section`, `sculpt_grab` → `grab`, `sculpt_stroke` → `stroke`, `sculpt_profile` → `profile`, `radial_offset` → `offset`, `radial_profile` → `radial`, `taper` → `taper`, `stretch_band` → `stretch`, `rake_opening` → `pivot`
- connect — `quad_strip` → `strip`, `loft` → `loft`, `bridge_loops` → `loops`, `bridge_faces` → `faces`, `extend_boundary` → `extend`
- fit — `fit_surface` → `clearance`, `fit_form_guides` → `guides`, `align_to_guide` → `chain`, `conform_surface` → `reference`
- retopologize — `preview_patch` → `preview`, `replace_patch` → `patch`, `reroute_edge_flow` → `reroute`, `retriangulate_region` → `triangulate`
- refine — `optimize_surface` → `optimize`, `relax_surface` → `relax`, `improve_triangulation` → `triangles`, `subdivision_surface` → `subdivide`


First decide what must survive. To bend an existing mesh keep connectivity with shape_region or sculpt_grab. For a free edge reuse ordered vertex IDs through quad_strip loops or a guide paired with an existing row. Coordinate sections allocate points. Use bridge_loops to align closed rings. For occupied faces inspect_patch then preview_patch and execute the returned revision-guarded apply. Use freeze_surface and inspect_topology to check drift over matching regions. For a closed solid where all topology can change, remesh_surface with preview:true and max_faces reports the proposed triangle cost. Inspect operation.old_faces and operation.triangles before committing apply.

For branching shapes, folds and cavities use help topic structural-modeling. Design the shape with define_structure, inspect_structure sections and constraint probes, then preview_structure. Choose a closed automatic cage, a projected guide network for deliberate loop flow or a seed for fitting an existing quad disk. Check thin sections, pole counts, feature depth and both sides of each return. Rebuild through regenerate_structure and verify protected regions.

For attached folds or ears start with preview_patch and top-level "fit_sheet":true alongside ridge_patch.sheet and feature. Use a closed weighted outline, release zero along the attachment and one on the free return with gradual transitions. Supply normal, up, spacing, sheet center, inset and columns. Use a first outline preview to test clearance. Read fit.trials and inspect fit.correction for broad support that could fill a depression. Trace internal ridges as separate open guides, including branches and short protrusions. Add those paths and local depressions to a revised preview. Read probe_surface on the host and through the result. Compare the heights of the rim, floor and attachment against the intended sections. Check the underside, silhouette and wire before accepting the returned apply. With sheet.charts the fit checks one subdivision level as well as the cage. Geometric validity alone does not measure resemblance.

For structural modeling, trace the fixed attachment and the free return separately. Use form_guide_set roles, a weighted sheet outline and variable sections. Preview a ridge_patch with a unique feature name and commit via replace_patch. Change guides and regenerate_feature locally with center, radius and pinned vertex IDs. Check the underside and wire before detailing. Freeze accepted faces with freeze_surface before changing connectivity. Compare matching faces with inspect_topology and a reference, then try bounded conform_surface or optimize_surface. Inspect the worst pair, poles and a subdivided view. A low distance alone cannot certify edge flow.

When project intent or source paths are missing and Workspace is available, run `atk workspace brief <task-id-or-asset-uri>`. Follow the relevant decision and reference links. Skip this step for standalone work or a current brief.

For an existing model, use `{"command":"query_mesh","kind":"objects"}` for IDs and revisions. For Vector inputs, query `contours` for one outline or `registered_contours` for measured views. Check scale and silhouette before detailing.

Use `atk-mesh-cli --port EDITOR_PORT` when choosing or switching editors during a task. Use MCP tools already attached to the intended editor when available. Follow an explicit user preference for either transport. If atk-mesh cannot perform a required operation, explain the limitation and ask before switching to external authoring.

For a substantial new asset, try `atk-mesh-cli discover "intended outcome, materials and relationships"` before choosing commands. This needs no editor. In a session use `{"command":"help","intent":"..."}`. Compare regional needs before repeating a convenient operation. A blockout can be reshaped locally after the first capture.

When a region needs a different construction approach, scope an intent to actual geometry, e.g. `{"command":"help","intent":"integrate padded panel on curved support","object":1,"faces":[12,13]}`. Use current IDs or `"region":"selection"` instead of faces. Check whether a detail needs a shared surface, a free edge or separate motion. No selection change or checklist is needed.

When construction is unclear, imagine a cross-section. What supports, moves or continues behind the visible surface? Model the relationships that affect the intended view. Try `help` with a physical intent like "layered contact" or "moving assembly", `query_neighborhood` for local surfaces, or `inspect_section` for a shared cut. These are optional cues, not steps to repeat or record. See `help` topic `physical-construction`.

A result may include an optional `suggestion` with a reason and a read-only request. In scripts print `result.get("suggestion")` before truncating long replies, including offline build summaries. Follow it only when it could affect the model.

## Reusable construction and transfer

A free edge needs a front high enough to clear the return. Start with a broad ridge in ridge_patch.guide_fields. Give the open guide three controls for side, peak and top. Preview that support before adding valleys. If quads fail near the attachment or fold, adjust spacing, release or thickness. Changing corner only affects the central grid.

For a separate weighted ribbon use `quad_strip.envelope_guide`. For an attached open ridge or a fork, preview a disk with `preview_patch.ridge_patch`. Supply normal, up, spacing and paths with guide, height and signed curl. Join branches explicitly. Inspect routes and sections before committing the returned apply command. See “Weighted ribbons and attached folds” in the command reference.

- For related panel, seal, recess or sweep variants see `docs/mesh-recipes.md` and `tools/mesh_recipe.py` in this checkout. Preserve hand edits by targeting a fresh workspace. Use `material_handoff` on saved parts and check the intended export path.
- For layered finishes in a suite checkout see `tools/atk-material/README.md` at the toolkit root. Compare an oblique reveal and a silhouette before changing material to address a geometry problem.

## Select the workspace

- When modeling from an existing design, look for editable source in the consuming project. For atk-vector, look under `.vector/sessions/` and pass the project and session to `atk-vector-cli`. Use `inspect` for part IDs, `bounds` for proportions, and `contours` for outlines. Map artboard points to the chosen model plane and scale before extrusion. Choose depth and bevel in atk-mesh. Open paths and holes need different treatment from solid outer polygons.

- If a required executable is missing, use `cargo install --path . --locked` from the atk-mesh source checkout when installation is in scope.
- Use the workspace and editor port specified by the user or project. If a project viewer is running, list saved workspaces with `atk-mesh-cli --port VIEWER_PORT --list-workspaces`.
- Reuse a running editor for the intended workspace. Verify its workspace with `atk-mesh-cli --port EDITOR_PORT --list-workspaces` before editing if the port assignment is uncertain.
- When an editor is needed, run `atk-mesh --workspace PATH --port 0` from the consuming project and keep it available for the task. Read the assigned port from the startup output. Use a fresh workspace for a new model. If multiple existing workspaces fit the request, resolve the target before editing.
- When configuring a stdio MCP host, use `atk-mesh-cli --mcp --port EDITOR_PORT` as its launch command. For an HTTP MCP host, use `http://127.0.0.1:EDITOR_PORT/mcp`. Both target the running editor on that port.
- Pass the editor port explicitly for command requests. When the user wants a browser view, use the read-only project viewer started with `atk-mesh --project ROOT --port VIEWER_PORT` on a different port.
- Editors expire after 30 idle minutes by default. Use `editor_lease` with `action:"renew"` before extended work away from the editor. When done with an editor you launched for the task, request `action:"close_when_idle"` unless it needs to remain open. Active batch jobs finish before shutdown.

## Finish or revise a mesh

- Read `help` topic `silhouette-and-finish-pass` for image or description matching, blockout refinement, and silhouette revisions.
- For a blockout, distinguish protected features from editable geometry. Trace the intended transition independently of the cage. If the edges cross it, consider rerouting the patch. If the boundary is part of the mismatch, move it or select a wider patch. See `help` topic `reworking-a-blockout`.
- Treat the current outline as editable unless the user explicitly approved it. List the recognizable shape and detail features, fix the largest visible mismatch first, and rerun the same view after editing. Do not call a blockout finished unless the user asked for a blockout.

## Use Form Guides

Trace folds only where they rise. For open paths inspect `tapered_align` and `blend_candidates` with response full. Set fade_start or fade_end in metres where a ridge merges into the host. Carry only the affected bank with blend_vertices. A closed ring may force a lip through a smooth junction.

Request `"response":"full"` for edge, band and preview queries when calculating edits. Compact replies sample large arrays.

For a fold or ridge on an existing surface, try `sculpt_profile` with ordered vertex IDs, or a form guide and seed. Check coarse spacing warnings before adding finer folds. Use `shape_region` for connected falloff or relaxation with pins. See `local-sculpting`.

For a feature revision, use `inspect_edge_flow` (object, guide, radius in metres, response full). Compare candidates by ordered IDs, deviation, target movement and neighbours. Each offers an alignment request. Open paths may offer a validated patch preview request. Closed loops can identify the enclosed disk for reconstruction. See `guide-directed-editing`.

For an ear, look at the attachment from behind and the side. Trace the helix into the head, where the inner fold branches, and how the bowl recedes into the skull. Check the lobe and tragus separately. Existing concentric loops are a starting hypothesis. Use closed guides to locate the root and folds, then decide where the connectivity or silhouette needs changing.

For unfamiliar construction or a difficult junction, describe the shape and connection in `{"command":"help","intent":"attach a folded fin to an existing body"}`. Use the returned alternatives, pitfalls and related topics to choose a technique. A seamless attachment needs shared boundary vertices. A separate overlapping object can be useful for a removable part.

- For an opening in existing geometry, inspect a disk with `inspect_patch`. Pass the ordered boundary and nested `opening_guides` from socket to rim. Read `correspondence.rows[].max_sample_deviation` in the preview. If sparse rays miss corners, align one guide control with each perimeter vertex in the same order and use `guide_sampling:"landmarks"`. Verify the open rim in topology mode. The opposite wall stays intact.

- Plan the join before adding detail. Keep measuring sections out of the edge graph. Mark a preferred direction with `edge_flow`, reuse vertex IDs for required shared edges and keep separable contacts on distinct paths. Check depth at projected crossings.
- For a lobe or padded edge give the side outline a `thickness` with a world `direction` and `widths` in model units, one full width or one per control. Compare front and underside captures with `form_guides`. Query with `samples:true` for both envelope paths.
- Build one opening with its neighbours before mirroring. Preview `quad_strip` on two guides in a transaction. Omit segments for automatic pairing or specify counts for authored order. Reuse the returned ring IDs for the next band. On an existing disk preview `opening_guides` outside in with `preview_patch` and inspect the returned `apply` request. Leave the last ring open. See `build-and-revise-an-eyelid-strip`.
- Check the actual binary with `atk-mesh-cli --version` and `--commands`. Older installed builds may require explicit contours or sections. Automatic pairing only connects the two rows supplied. Keep measurement and separable contact guides out of construction. For a cuff, extend a shared boundary and inspect the underside before continuing.
- Uniform sampling can skip sharp corners. Give both rows corresponding controls and use `guide_sampling:"landmarks"` to retain them. For example, after drawing two closed loops from the same corner in the same direction, preview `{"command":"quad_strip","name":"Cuff","guides":["opening","return"],"guide_sampling":"landmarks"}` in a transaction. Verify both rings before adding a third.
- To steer a row, draw one open guide across a disk and inspect the proposed `anchors` and `anchor_distances`. Include `reroute_edge_flow` in a transaction with `guards.preserve_openings:true` to keep every open edge and its positions fixed. Remap the affected UVs if requested.
- Compare fixed clay and wire views. Trace a wrong turn with `inspect_edge_flow` and preview a bounded correction with `preview_patch` on a compatible disk. Check `inspect_shading` before moving geometry. Preview the transaction, check protected IDs and UVs, then commit its preview ID and revision. Recompute on conflict. Undo a failed commit and verify bindings before retrying.

- For a patch on a curved support, slice existing bands with `surface_region` or project an independent outline and edge profile with `extract_surface`. See `help` topic `fitted-layers`.
- For a free closed rim, `extend_boundary` sweeps a profile into shared quad rows. `extract_surface` copies a fitted layer from selected faces with optional thickness. Use transaction references or `response:"full"` for complete row IDs. See `help` topic `boundary-extension`.
- Use `form_guide_set` when a world-space profile, cross-section or part boundary helps shape the asset. Choose the modeling sequence and level of finish from the brief and intended viewing distance.
- Use `capture` with `form_guides:true` to compare geometry against the guides from the views that define the shape. Guides stay fixed as you edit the mesh.
- For facial anatomy, establish front and profile silhouettes and fixed landmarks before detailing. Reuse the same `landmark_pairs` in both views of a saved review and in a transaction's `preview`. Read each pair's `status`. Show hidden objects before measuring. For missing anchors check `binding_audit` with a full response, verify side and path membership, then add explicit `landmark_set` steps and preview again with `guards.preserve_bindings:true`. Coincident candidates can belong to another surface.
- Use `surface_add` when edge flow needs explicit control. Author each face and reuse existing vertex IDs at joins. Start with the lid, mouth, or other important feature paths when their connections determine the surrounding surface.

## Discover and use commands

- Keep the brief in context. Use `visual_brief` only when saved requirements or review notes will help later work. Skip status, setup and logging for ordinary edits. Revisit the affected view when a change could alter the result.

- For unfamiliar work, send `{"command":"help"}`, then read the relevant topics via `{"command":"help","topic":"workflow"}` or `{"command":"help","topic":"command-api"}`. Follow `next_offset` to read additional pages.
- Use `query_resources` and `query_reviews` to find saved references, work-in-progress images and inspection setups. Use `query_mesh` to find current object IDs and revision. Use the returned IDs and revision guards for edits that depend on the inspected state.
- Pass JSON via stdin or `--input FILE`. For example, PowerShell accepts `'{"command":"query_resources"}' | atk-mesh-cli --port 7879`.
- Use MCP `batch` or CLI JSON arrays. Bind a step with `"as":"rim"` and reuse `{"ref":"rim.items.0.vertices"}` in later arguments. `selection_define` saves exact faces, vertices or ordered paths for reuse as `{"selection":"hem"}`. See `help` topic `composition`. Split when you need to interpret results. Earlier edits in a failed batch remain applied.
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

### Surface queries and binding compatibility

Use `probe_surface` with point and optional end (model coordinates) and exactly one of object (optional faces), reference (frozen), or structure. Read nearest separately from ordered hits. Multiple hits return ambiguous. Check normals and distances before choosing a side. A field ray samples 1024 intervals and can miss tangencies and thinner features. Triangle queries rebuild from current geometry. Compare frozen geometry in both directions with inspect_topology. Use a separate subdivided copy for final inspection.

Existing projects require no conversion. Network sampling defaults to controls, or set sampling to samples to follow the interpolated guide. Saved guide data determines staleness. Rebinding an owned disk requires forget_structure or forget_surface first. Save a checkpoint before detaching, which retains geometry and removes the recipe.

### Retopology across turns

For a folded disk on an existing object, use preview_patch with feature, fit_sheet:true and ridge_patch.sheet.charts. Start with `"charts":{"attachment":7,"rear":5,"rim":4,"front":6}` inside sheet. Keep outline, center, columns, inset and release as usual. Each count controls rows across a strip. Keep a close roll at four rows, increase by twos when needed. Ranges are 2–20 for attachment, 3–16 for rear/front and even 4–16 for rim. Sheet returns shared entry and exit IDs and half-open face ranges into created_faces. The cap uses columns and corner. Use regenerate_feature with charts such as ["front","cap"] to preserve the exterior of that edit. Count changes need full retopology. Release describes physical separation. Keep flush sections at zero, taper over several controls and reserve full release for the free edge. Check the underside, silhouette and subdivision before accepting.

For a separate cage over a structure, supply options.spacing and options.network like
`{"charts":[{"id":"left","edges":["base","join","-upper","-west"],"normal":[0,0,1],"hit":0},{"id":"right","edges":["eastBase","east","-eastTop","-join"],"normal":[1,0,0],"hit":0}],"counts":{"join":6}}`.
Edges are open form guides in winding order with coincident endpoints. Prefix minus to reverse. Place guides directly on the surface. Their arc-length samples are fixed during fitting. Set sampling to samples for spline interpolation. Counts lock entire opposite-edge chains. Each interior ray starts outside along positive normal and travels inward. Set zero-based hit explicitly, check probe_surface, and split where the order changes. Default max_jump is twice spacing from the interpolated point. A single row has no interior rays. Use locked:true for stationary charts. Inspect_structure with chart gives its range and frame. Preview_structure with charts selects a fixed-layout edit. Changed guide users are included automatically, outside faces remain fixed. Read layout.affected, seam vertices and normal_jump_max_degrees. Selection masks writes after recomputing the layout. Seed and network remain mutually exclusive.
