# Before transferring a finish

Use the read-only `material_handoff` command through the CLI or the MCP tool of the same name. In an editor with a model open, run

```powershell
'{"command":"material_handoff"}' | ./target/release/atk-mesh-cli.exe --port 7879
```

Scope by `object`, `region` or `faces` to isolate a part. Use the saved revision to detect changes. Page by material with `offset` and `limit`. Counts above the items cover all scoped source polygons, including hidden ones. Unassigned polygons share the null texture row. Corner counts include shared vertices once per incident face. Texture names identify resources within this model revision.

## Decide which channel to fix

- **GLB** drops the binding on faces with missing UV corners. Inspect up to eight face IDs per group in `incomplete_uv_examples`, repair those UVs and query again. Opaque material maps use sRGB base colour, tangent normals with inverted green and linear occlusion in red, roughness in green and metalness in blue. Opaque alpha becomes 1. Masked materials are unlit and only carry base colour and alpha. Use `texture_export` for channels in `export_separately`. Omitted roughness and metallic use the listed defaults.
- **Vertex tint** multiplies base color. New GLB imports with COLOR_0 use linear RGB. Mesh applies the display transfer after interpolation. Existing untagged objects and new hand-painted objects keep display RGB. Use `vertex_color_space` on the imported masters to identify older linear data. The exporter copies the raw floats to linear COLOR_0 for compatibility, so legacy display paint can look brighter there. Check a neutral swatch in the receiving renderer before adjusting the texture.
- **Face-average RGB** describes importers that average display RGB over polygon corners before triangulation. Check missing corners against the importer fallback. Mixed faces flag varying paint or incomplete coverage. Assigned texture faces lose their image contribution even with perfect UVs.

These predictions describe source bindings. Visibility selection, degenerate geometry, exporter failures, target shader overrides and runtime lighting still need inspection. Compare an actual exported artifact and the target render from a fixed camera.

## Match the Materials studio

Select Textured lit and use Settings → Material lighting. The default white key rotates in the XY plane at 128 degrees with a fixed positive Z component. Exposure starts at -0.6 EV and the room intensity at 0.5. Native captures accept the same settings, for example:

```json
{"command":"capture","mode":"material","light_direction":128,"environment_intensity":0.5,"exposure":-0.6,"yaw":0,"pitch":0}
```

The existing light_yaw option additionally rotates the key about Y. Match camera direction and projection, use neutral vertex paint and compare a flat region. The viewer and native renderer use a compact, six-level lookup of the Materials room and an eight-bit scattering table. Small differences from the original cubemap are expected, especially near bright reflections. Regenerate web/studio.js with node tools/studio.cjs using three 0.187.0, esbuild and Playwright with Chromium. See web/THREE-LICENSE.

Use `material_import` with session, material_revision and name to import the published PBR maps together. See [material previews](command-reference.md#layered-textures-and-material-previews).

## Reuse a coating

Run the [industrial paint batch](../tests/fixtures/industrial-paint.json) in a disposable workspace with the three names free. The batch defines or replaces `safety-amber` and temporarily uses `primer-roughness` and `primer-metallic`. Keep existing projects safe by choosing unique names before reuse.

```powershell
./target/release/atk-mesh-cli.exe --port 7879 --batch --input tests/fixtures/industrial-paint.json
```

This defines warm dielectric paint (display RGB 213, 128, 33, linear roughness 124/255, metallic zero). Assign it with `texture_assign` to a UV-mapped region, then query that region. One texel keeps the finish independent of scale. Start with unpainted corners for an untinted preview. Exposed metal needs its own material. The fixture is a transfer control, with no claims of measured paint properties.

## Kestrel trial

A disposable copy of cabin-v3 revision 38 (project SHA-256 `d9a722f084a9eb07ec93ac7c27742aa012d4c5feee39bf0c3190033214ad6f71`) gave 34,761 faces using one 4 by 4 Enamel base image, 120,818 painted corners, complete UV coverage, zero mixed faces and no normal or roughness or metallic maps. The GP1 `tools/bake-kestrel.py` path reads raw vertex colours in `triangles`, then changes selected finishes by object and coating in `put`. Averaging loses no within-face gradient on this revision. Changing just an image map cannot propagate to that baker. Report counts are before any baker omissions and generated hardware. No game files were changed.

Run `cargo test --release --locked --test material_handoff --test appearance` for the recipe, actual GLB mask and opaque bindings, mixed corners, paging and appearance checks.
