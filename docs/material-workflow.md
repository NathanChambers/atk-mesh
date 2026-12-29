## Materials

Author PBR channels, patterns, paint and masks in atk-materials. Mesh owns UVs, assignments, geometry normal baking and rendering. Use material_source with current revision and texture to transfer an existing stack. Include geometry:true for mapped surfaces. Import the published result with material_import using session, material_revision and name. Replacing a binding requires replace:true and current Mesh revision. Check material mode under matched lighting.

For hand-painted assets project each fitting separately. Use Materials painted recipes and optional vertex_color_shade edge_light and cavity values from 0 to 1. Compare Painted unlit and Painted soft in the viewer.

## Project styles

New models open in Project style with simple_lit as the fallback. Saved camera and render choices take precedence. Legacy files keep their original view and standard_pbr fallback. Use material_source with style_only true and the current mesh revision to read default_shader, preset slots and the active style. Author styles in atk-materials in the same project. Bindings resolve by texture name, with the default for unmatched faces. Open the shader menu in the viewer toolbar. Project default follows the active style. A named style keeps texture bindings and screen effects. A material instance applies its parameters across the mesh, while a custom shader uses graph defaults across the mesh. These choices are saved per workspace and viewer mode without editing Materials. Reopen the menu to refresh available choices. No reimport is needed for shader-only changes. Texture edits still require material_import. Project style is a WebGL viewer option and is independent of offline capture and GLB export.

Check the pass names in the style_only reply. Preview screen effects in Project style. Author and export them through Materials.
