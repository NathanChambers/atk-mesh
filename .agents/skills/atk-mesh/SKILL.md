---
name: atk-mesh
description: Use atk-mesh to create, edit, inspect, render or export 3D meshes.
---

# atk-mesh

Use Mesh MCP directly when available. If it offers `select_workspace`, pass the absolute project root and session, with `create:true` only for a new mesh. Use `help` for discovery, `mesh_schema` for parameters and `mesh_edit` for inline visual feedback.

Construct and edit geometry with native Mesh commands and declarative batches. Scripts may submit commands and handle results. Do not use external scripts to generate vertex coordinates, polygon connectivity or modelling algorithms unless you first try a native operation and demonstrate where it falls short. Limit any fallback to that gap and report it.

Before starting a new task, search by intent and read the most relevant returned topic. The `--commands` schema list omits the workflow guidance.

- Run `atk-mesh-cli discover "your task"`, then `atk-mesh-cli discover --topic TOPIC [OFFSET]` using `read.topic`. Use `atk-mesh-cli discover FAMILY ACTION` for parameters.
- Through JSON or MCP, send `{"command":"help","intent":"your task"}`, then send the returned `read` request. Use `{"command":"help"}` for the index.

Continue pages with `offset` set to `next_offset` until null.
