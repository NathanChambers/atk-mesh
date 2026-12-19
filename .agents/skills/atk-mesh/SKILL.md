---
name: atk-mesh
description: Use atk-mesh to construct, edit, inspect, render or export 3D meshes and topology.
---

# atk-mesh

## Connect

Prefer direct atk-mesh MCP calls. Use `list_workspaces` if the session is unknown. Call `select_workspace` with the absolute project root in `project` and the session ID in `session`. Set `create:true` only for a new blank mesh. Check `current_workspace` when resuming and reselect when switching projects.

## Discover

Search `help` with an `intent` and follow the most relevant `read` request. Continue with `next_offset` until null. Use `mesh_schema` for command parameters.

## Execute

Use `mesh_edit` for native commands with inline previews and `batch` without automatic feedback. Scripts may submit commands and handle results. Do not generate vertex coordinates, polygon connectivity or modelling algorithms in scripts unless a native attempt demonstrates a gap. Limit the fallback to that gap and report it.

If MCP is unavailable, run `atk-mesh-cli discover "intent"` and `atk-mesh-cli discover --topic TOPIC`. Send edits through `atk-mesh-cli --port EDITOR_PORT`.

## Materials

Author PBR channels, patterns, paint and masks in atk-materials. Mesh owns UVs, assignments, geometry normal baking and rendering. Use material_source with current revision and texture to transfer an existing stack. Include geometry:true for mapped surfaces. Import the published result with material_import using session, material_revision and name. Replacing a binding requires replace:true and current Mesh revision. Check material mode under matched lighting.

For hand-painted assets project each fitting separately. Use Materials painted recipes and optional vertex_color_shade edge_light and cavity values from 0 to 1. Compare Painted unlit and Painted soft in the viewer.

## Project styles

New models open in Project style with simple_lit as the fallback. Saved camera and render choices take precedence. Legacy files keep their original view and standard_pbr fallback. Use material_source with style_only true and the current mesh revision to read default_shader, preset slots and the active style. Author styles in atk-materials in the same project. Bindings resolve by texture name, with the default for unmatched faces. Use the Project style viewer mode, refocus or reselect to refresh, and compare to Simple Lit, Standard PBR or Painted at the same camera and light. No reimport is needed for shader-only changes. Texture edits still require material_import. Project style is a WebGL viewer option and is independent of offline capture and GLB export.

Check the pass names in the style_only reply. Preview screen effects in Project style. Author and export them through Materials.
