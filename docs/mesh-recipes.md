# Editable construction recipes

Start with [the recessed grip fixture](../tests/fixtures/mesh-recipe.json) and [the Python 3 companion](../tools/mesh_recipe.py). Run these from the toolkit root with the checkout release binaries built.

```powershell
python -B atk-mesh/tests/test_mesh_recipe.py
python atk-mesh/tools/mesh_recipe.py atk-mesh/tests/fixtures/mesh-recipe.json --check
python tools/atk_run.py run --keep -- python atk-mesh/tools/mesh_recipe.py atk-mesh/tests/fixtures/mesh-recipe.json
python tools/atk_run.py run --keep -- python atk-mesh/tools/mesh_recipe.py atk-mesh/tests/fixtures/mesh-recipe.json --set width=0.46 --set cut=0.031 --set seed=17
```

Each run prints a new project directory. Compare `result/front.png` and `result/edge.png` across runs. Both use the same camera in metres and the lit material mode. The 360 mm case and 24 mm cut become 460 mm and 31 mm. The opening grows from 322 to 422 mm, the ring remains 8 mm wide and the floor moves from 34 to 27 mm above the rear datum. The seed changes just the grip. Keep the wider camera margin when comparing variants.

Use `--out PATH` to choose a new destination explicitly. An existing directory is refused. Open the saved project with `atk-mesh/target/release/atk-mesh.exe --workspace PATH/model --port 0`. To propagate changes edit the saved `recipe.json` and run into a fresh destination. Edits to generated objects remain in their project and do not propagate back into the recipe. Never overwrite hand work by replaying in place.

## Design rules

Version 1 parameters are numeric literals or arithmetic expressions with names, parentheses and + - * /. References can point forward. A numeric override replaces that definition before evaluation. Cycles and unknown names fail. Optional `fits` entries reject a build when available is less than required. Declare the clearances important to your own design. `--check` resolves expressions, checks the recipe and prints native construction commands without starting an editor. Native geometry checks still require a build.

Parts have a unique name, a material key, width, height and depth in metres. Optional `at` is the centre of the rear plane in XYZ, default [0,0,0]. Front is +Z. Use dimensions or expressions for coordinates. A cut corner is the 45 degree setback along each axis.

- `panel` supports a corner and an optional three-segment bevel. The editor rejects self-crossing bevel offsets.
- `trim` and `seal` share the same through-hole extrusion. Set band thickness independently from depth and inset the corners along their normal.
- `recess` creates distinct .floor and .rim solids with a real opening. The floor meets the underside of the rim. Choose a positive cut less than depth. Add an independently editable seal and liner as needed.
- `organic` sweeps a seeded section along +Z. Use an integer seed and variation 0 to 0.15. At zero the outline is elliptical with a symmetric bulge. Width and height are nominal, not guaranteed bounds. Fixed sample counts and shared phases avoid independent jitter around the sweep. Inspect shape clearance when changing the seed.

Materials require display RGB as six hex digits. Optional roughness and metallic are linear scalars in [0,1]. Edit a named finish to update every part bound to it. The companion defines native one-texel maps, box-projects UVs and assigns textures. It does not bake lighting into colours. Up to eight named views take zoom, yaw, pitch and center using [Mesh camera conventions](command-reference.md).

## Evidence and limits

The companion owns a private editor and uses only public commands. `construction.json` records the geometry batch. `appearance.json` uses actual IDs from that run. Replay the recipe to re-resolve IDs. All generated objects must report zero boundary and non-manifold edges on creation. A second editor opens the saved workspace, checks object names, [material coverage and source channels](material-handoff.md), and captures PNGs. `receipt.json` records these checks and resolved camera settings. These checks cannot prove aesthetic quality, intersections, physical fit, an actual GLB transfer or continuity between deliberately separate solids. A CLI failure can leave a partial new directory for inspection. Fix the input and choose a fresh path.
