# Shared edge networks

Use `surface_add` with `name` and `flow` to turn sparse curves into a connected quad surface. Each path is an ordered XYZ row. Write the landmarks and bands directly in JSON. Mesh generates polygon connectivity, maintains shared IDs and orients neighbours. Use one flow for the complete connected layout.

## A closed rim with a partial extension

    {"command":"surface_add","name":"Study","flow":{"paths":{"inner":[[-1,0,0],[0,-1,0],[1,0,0],[0,1,0]],"outer":[[-2,0,0],[0,-2,0],[2,0,0],[0,2,0]],"base":[[-3,-3,0],[0,-4,0],[3,-3,0]]},"bands":[{"id":"rim","rows":["inner","outer"],"closed":true,"steps":2},{"id":"lower","rows":["outer:0:2","base"],"steps":3}]}}

For a head, define an orbital oval, lid margin, muzzle and lip margin. Align the first sample and direction within each pair. Use two closed bands for the eye and mouth. Build the cheek between the lower orbital arc and an upper lateral muzzle arc. Supply an intermediate curved cheekbone row to control depth. Reuse the cheek sides for the nose and temple. Extend outwards to the skull. For bilateral work build one side with midline coordinates exactly X=0 and set mirror_x true. Use open half-mouth paths ending at the midline. Keep the entire eye on one side.

## Inputs inside flow

Prefer ordered `curves` to calculating samples. Each entry has an id and one shape. Refer to paths, guides or earlier curves including partial arcs. The following makes 48 quads from two sections.

    {"command":"surface_add","name":"Shell","flow":{"curves":[{"id":"base","shape":{"ellipse":{"center":[0,0,0],"u":[3,0,0],"v":[0,0,2],"count":16}}},{"id":"top","shape":{"offset":{"source":"base","scale":[0.8,1,0.8]}},"shift":[0,3,0]}],"bands":[{"id":"shell","rows":["base","top"],"closed":true,"steps":3}]}}

- Ellipse uses XYZ radius vectors u and v at 0 and 90 degrees. Add `"degrees":[-90,90]` inside ellipse for an inclusive arc. Omit for a full loop. To create a half section with ends on X=0 use u along X and v along Z.
- Other shape values are `{"spline":{"points":[[0,0,0],[1,1,0],[2,0,0]],"steps":4,"closed":false}}` (steps per span), `{"offset":{"source":"base","center":[0,0,0],"radius":0.2}}` (optional axis scale and additive radial distance about the sample mean or center), or `{"blend":{"a":"base","b":"top","t":0.4}}` for equal counts.
- On any curve, after shape, optional `shift` translates, `"profile":[[0,[0,0,0]],[0.5,[0,0,2]],[1,[0,0,0]]]` adds linearly interpolated XYZ displacements and `"sphere":[[0,0,0],3]` projects onto a sphere last. Profile keys use sample fractions, ending at the seam for a full ellipse or closed spline and the last sample otherwise.
- On a band set `smooth:true` with steps greater than one to loft equal-count sections with cubic interpolation. For closed transition rings use `align:true` instead to match winding and start automatically by minimum total squared distance (equal counts up to 1024).
- For an existing disk use preview_patch then replace_patch with `opening_guides` set to an array of closed curve definitions, outermost first. Offset from `boundary` or supply an ellipse. Radial sampling matches the selected perimeter and preserves its IDs. Check deviation and redirect boxed host edges separately.
- To edit parameters send the full updated options to regenerate_structure. Stable flow paths and quad connectivity retain IDs. Changes to path assignments or connectivity require retopology.

- `paths` maps names to arrays of XYZ controls. `guides` maps other names to saved form guide names. Shared coordinates must be identical. Avoid repeated closing points. Names cannot start with minus or contain plus or colon.
- `counts` optionally maps path names to sample counts, including endpoints for open paths. List closed paths to resample in `loops`, e.g. `"loops":["lid"],"counts":{"lid":24}`. Closed form guides are recognised automatically. Without counts the controls are the samples. Split at critical landmarks before resampling.
- `bands` is an ordered list. Each has unique `id`, two or more `rows`, optional `closed` and `steps` (spans between each pair, default 1). Use `"rim:2:6"` for five inclusive samples, `"rim:6:2"` to wrap around, `"-rim:2:6"` to reverse, and `"a+b"` to join paths at an identical endpoint. Later rows can use an earlier open band's `id.start` and `id.end` side paths.
- For unequal counts the difference must be even and at most the coarse span count. Use steps 1. Mesh inserts a support row and replaces groups of four fine spans with two coarse spans. `reduce_at` chooses the first coarse span, default centred. Move it away from a crease. Split a row into arcs for separated reductions. To branch, share different arcs of the same trunk with neighbouring bands.
- `fills` contains lists of four paths in boundary order, e.g. `[["bottom","right","-top","-left"]]`. Match opposite counts. Mesh interpolates the interior from all four sides. Join exposed paths this way to close gaps. Use `relax` from 0 to 8 to smooth generated regular interior vertices while holding control rows.
- `flip` reverses the seed winding. The first quad runs along the first row and back along the next. `mirror_x` reflects the half surface with shared midline IDs. `face_budget` checks the new faces including the reflection.

Read the operation's `flow.paths` for ordered vertex IDs, `bands` for half-open face ranges before reflection, `open_edges` for unfilled boundaries, `components` for disconnected pieces and `poles` for interior valence changes. Inspect the outer paths with inspect_loop and the cage with inspect_defects. The report does not decide which openings to keep.

## Editable reference fitting

To extend an existing mesh directly use `surface_add`, `object`, `mode:"append"` and `flow.existing` mapping path names to ordered boundary vertex IDs from the current revision. Reference those names in bands as usual. Keep the existing count and orient the first band opposite the host rim. The open edges report covers the new layout only. Check query_boundaries on the combined object.

Set a Structure recipe with define_structure. Pass the same flow under `options.network.flow` on preview_structure with positive `options.spacing` and `fit` from 0 to 8. Use saved guide names for editable rails. Explicit rails stay fixed while interior samples fit the reference field against subdivision error. Fit 0 retains the interpolated shape. Inspect layout, quality and fit, then submit the returned apply request at its revision. After guide changes use regenerate_structure. Fixed layouts retain IDs, pins and local falloff. Changing the network or its connectivity requires retopology true. For multiple layers requiring explicit ray hits use network.charts instead.
