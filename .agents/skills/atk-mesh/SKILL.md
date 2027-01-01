---
name: atk-mesh
description: Use atk-mesh to construct, edit, inspect, render or export 3D meshes and topology.
---

# atk-mesh

## Connect

Prefer direct atk-mesh MCP calls. Call `list_workspaces` with the absolute project directory. Pass the same `project` and the exact returned `session` to `select_workspace`. Standalone models use `.` for the directory itself or `./name` for a child directory. Set `create:true` only for a new blank mesh. Check `current_workspace` when resuming and reselect when switching projects. After writable open, `mesh.toml` identifies the current saved tree. Any original `project.json` is a recovery copy.

## Discover once

For an open design, start before command discovery with a specific situation. Who uses this, where, and what unusual problem has shaped it over time? Imagine three different situations within the brief. In fantasy, let an invented property of the world change what people physically do. Set aside the first obvious visual shorthand and choose the idea with the most distinctive consequences for shape, space and materials. If removing one oversized prop erases the idea, develop the structure further. Respect fixed designs and local edits.

Before modelling, send one help intent with the subject, major shapes, finish and known commands. For an original manufactured object use `{"intent":"...","brief":true}` and follow its procedure. Reuse the signatures. Get missing ones together with mesh_schema names (1..16). Use name and optional action only for unresolved constraints. Help and schema work before selection.

Follow applicable curated procedures. Read each needed topic once through next_offset:null. For matched references or resuming read modelling-intent and reference-modelling-workflow. For characters use character-construction, for faces anatomical-edge-flow, for curved deforming surfaces loft-topology, for material transfers or project styles material-workflow. Follow the relevant technique topic for complex regions. If blocked, explain why and verify the alternative against the same criteria.

## Build and verify

For assembly from saved components, see `modular-equipment-import` for editable native snapshots and `importing-glb-geometry` for static interchange. Check what each route retains before choosing.

For open designs, let a moment of use drive the main forms. Judge the plain blockout from the audience's position before detailing or repeating parts. If the intended impression depends on the description, revise the forms and compare the same views. Respect fixed designs and intentional simplicity.

### Playable interiors

Compose at three scales. Reuse the same intent and player views throughout.

1. **Environment.** Compare two ways the activity could shape the room. Block out the enclosure, working space and clear route together. Walk the sequence in plain shading at eye height. What draws you in, what unfolds as you move, and what leads you back? If every view shows the same bay, change sightlines, levels or cross section. Keep one dominant impression.
2. **Regions.** Follow the activity beyond the focal point. Where does it begin, change hands or leave a trace? Give each important place a local composition through mass, spacing and negative space. Let a shared construction detail or material carry across boundaries and adapt to local use. Turn away from the main attraction. Can you tell where you are and why this area has this shape? Revise the weakest occupied area before adding detail. Preserve deliberate quiet and clear paths.
3. **Objects.** At a main interaction and a supporting one, trace what a person touches, what moves and what carries the load. Let reach, attachment and repeated handling shape the profiles, materials and signs of use visible at playing distance. Check the joins up close, then step back. Remove detail that competes with the room's hierarchy.

Revisit the approach, working position and reverse view after detailing. Check the weakest transition as well as the strongest shot. Compare from the same positions after correcting lost landmarks, blocked routes or competing accents.

### Construction and review

Save the complete intent. Give important objects their own character within the whole. Explore how proportion, silhouette, material behaviour and the way parts meet express it. Spend effort where the viewer will notice. At delivery size, challenge the least convincing choice and keep changes that improve the whole. Leave simple forms alone when they work.

Use `form-and-fit` for craftsmanship and shaped materials. Prove the hardest join in shaded and topology views and inspect the master for duplicate skins, buried caps and overlapping trim. Correct it before copying.

Use mesh_edit at visual milestones and batch between them. Prefer summary:true on compatible edits. Keep revision guards, warnings and failed steps. Inspect details when a result is ambiguous. Use save_once:true only when intermediate saves are unnecessary.

Scripts may submit commands and handle results. Do not generate vertices, connectivity or modelling algorithms in scripts unless a native attempt demonstrates a gap. Limit and report that fallback.

With final captures in view follow assembly-review for original manufactured objects, critical-review in full for other finished assets, complex cases or uncertain findings. Correct and recheck visible failures before delivery.

## Offline

Use `atk-mesh-cli discover --brief "intent"` for original manufactured assets or `discover "intent"` otherwise. Use `discover --commands NAME...` for missing signatures and `discover --topic TOPIC [OFFSET]` for procedures. Build new recipes with `--new-workspace DIR --file recipe.json --output model.glb` using fresh destinations. For live commands use `--port EDITOR_PORT`.
