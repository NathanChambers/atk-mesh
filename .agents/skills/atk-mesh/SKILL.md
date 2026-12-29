---
name: atk-mesh
description: Use atk-mesh to construct, edit, inspect, render or export 3D meshes and topology.
---

# atk-mesh

## Connect

Prefer direct atk-mesh MCP calls. Call `list_workspaces` with the absolute project directory. Pass the same `project` and the exact returned `session` to `select_workspace`. Standalone models use `.` for the directory itself or `./name` for a child directory. Set `create:true` only for a new blank mesh. Check `current_workspace` when resuming and reselect when switching projects. After writable open, `mesh.toml` identifies the current saved tree. Any original `project.json` is a recovery copy.

## Discover

General `help` and `mesh_schema` work before selection. Search `help` with an `intent` and follow the most relevant `read` request. Continue with `next_offset` until null. Use `mesh_schema` for command parameters.

Follow applicable curated workflows as procedures. Use reference entries for syntax and examples for illustration. If a step cannot apply, explain the constraint and preserve its purpose. Before choosing individual edits, look up the task in native help. Follow the recommended construction method for each major region. Prove the hardest transition in shaded and topology views before repeating it. If a native attempt fails or the brief requires another approach, record why and check the replacement against the same criteria. For a local command reference, search the corresponding heading.

| Task | Help topic | Reference heading |
|---|---|---|
| Loft curved cloth, limbs or panels for deformation or subdivision | `loft-topology` | Loft topology |
| Build a figure or game character | `character-construction` | Character construction |
| Build a face or portrait | `anatomical-edge-flow` | docs/anatomical-edge-flow.md |
| Critique the first complete pass before delivery | `critical-review` | Critical review |
| Process project review comments, annotations and recordings | `review-feedback` | Review feedback |
| Infer scope, style and completion criteria from a brief | `modelling-intent` | Modelling intent |
| Design a hard-surface blockout or primary forms | `primary-form-blockout` | Primary form blockout |
| Decide how a product is made and where detail matters | `construction-and-feature-importance` | Construction and feature importance |
| Construct a continuous fuselage, fairing or hull and check joins before repeating parts | `vehicle-body-surfacing` | Vehicle body surfacing |
| Adjust adjoining panels, arches or seams | `linked-panel-controls` | Linked panel controls |
| Build and finish sets of buttons, dials, lamps or engine parts | `fitted-assemblies` | Fitted assemblies |
| Start from photos or a brief, resume or verify a revision | `reference-modelling-workflow` | Reference modelling workflow |

## Complete hard-surface assets

Read `modelling-intent` and `reference-modelling-workflow` before choosing topology. Keep every explicit outcome in the expanded finished-asset brief with `intent` (also in offline recipes). Reuse it on resume and at critical review. Default to a complete object within scope. For manufactured objects start with `construction-and-feature-importance` before laying out parts.

Before delivery, once the assembled asset passes routine checks, open `critical-review` with the finished captures in view. Follow its completion test against the original request. Continue through correctable gaps, including changing approach when necessary.

## Execute

Use `mesh_edit` for native commands with inline previews and `batch` without automatic feedback. Scripts may submit commands and handle results. Do not generate vertex coordinates, polygon connectivity or modelling algorithms in scripts unless a native attempt demonstrates a gap. Limit the fallback to that gap and report it.

If MCP is unavailable, run `atk-mesh-cli discover "intent"` and `atk-mesh-cli discover --topic TOPIC`. Send edits through `atk-mesh-cli --port EDITOR_PORT`.

## Materials

Author PBR channels, patterns, paint and masks in atk-materials. Mesh owns UVs, assignments, geometry normal baking and rendering. Use material_source with current revision and texture to transfer an existing stack. Include geometry:true for mapped surfaces. Import the published result with material_import using session, material_revision and name. Replacing a binding requires replace:true and current Mesh revision. Check material mode under matched lighting.

For hand-painted assets project each fitting separately. Use Materials painted recipes and optional vertex_color_shade edge_light and cavity values from 0 to 1. Compare Painted unlit and Painted soft in the viewer.

## Project styles

New models open in Project style with simple_lit as the fallback. Saved camera and render choices take precedence. Legacy files keep their original view and standard_pbr fallback. Use material_source with style_only true and the current mesh revision to read default_shader, preset slots and the active style. Author styles in atk-materials in the same project. Bindings resolve by texture name, with the default for unmatched faces. Open the shader menu in the viewer toolbar. Project default follows the active style. A named style keeps texture bindings and screen effects. A material instance applies its parameters across the mesh, while a custom shader uses graph defaults across the mesh. These choices are saved per workspace and viewer mode without editing Materials. Reopen the menu to refresh available choices. No reimport is needed for shader-only changes. Texture edits still require material_import. Project style is a WebGL viewer option and is independent of offline capture and GLB export.

Check the pass names in the style_only reply. Preview screen effects in Project style. Author and export them through Materials.
