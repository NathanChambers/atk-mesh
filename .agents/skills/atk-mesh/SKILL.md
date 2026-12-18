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
