# Hard-surface modeling

Follow `construction-and-feature-importance` for the initial shape and visual checkpoint. Use the closest intended view and one angle that exposes depth to budget detail. Save the camera and lighting for comparisons. If the reference has a simple outline, preserve it. A rectangular machine can look convincing through the way its parts meet.

## Plan the representation before construction

List the features that dominate the closest shot. For each, decide what must survive a change of viewpoint and what can live on the surface. Estimate the cost of one repeat multiplied by the number visible. Compare that with the UV space and texture resolution needed to resolve the same feature. Test the most uncertain choice on one small section before building the full run.

| Visible cue | First technique to try | Check |
| --- | --- | --- |
| Outline or visible opening | Shape the contour and model the visible gap | Check the profile and look through the opening at an angle. |
| Required mechanical fit or motion | Separate parts with working clearance | Check the specified fit or travel. |
| A bracket slides across its backing in the view | Offset the bracket and recess the backing | Look for parallax and a contact shadow. |
| Light catches a plate rim | Geometric bevel | Move a grazing light across the edge. |
| Shallow grooves, welds or stamped fasteners | Height-derived tangent normals and roughness | Check both light directions for inverted relief. |
| Repeating channels, cables or cooling fins | UV strips on a shared trim sheet | Compare feature size across long and short parts. |
| Labels, paint boundaries or repairs | Masked layers or decals | Check orientation, repetition and legibility at delivery size. |

Normal maps leave the outline and gaps unchanged. Promote a mapped feature to geometry if an oblique view exposes the flat surface. Reduce detail that flickers or disappears when the image is resized.

## Combine geometry and mapped relief

Split a repeated feature where its visibility changes. Model the exposed ends, perimeter, deep openings and parts that move independently. Carry the repeating interior on a simpler surface. For a wound cable, keep the outer turns around a cylinder, unwrap the cylinder along its axis and repeat a height pattern across its length. Align the pitch and phase where the modeled turns meet the map. Derive normals from height and vary roughness across the ridges.

Compare the transition at delivery size and at a grazing angle. If the interior needs real gaps, a moving shadow or a visible profile, keep those repeats in geometry. Linked instances simplify editing, but each visible copy still has a rendering cost.

## Build one representative assembly

1. **Primary form.** Inspect the main masses in plain shading. Compare the proportions and negative space with the reference. If the outline already matches, lock those dimensions for the next pass.
2. **Secondary form.** Trace how a load reaches the main body. For a cargo rack, follow the container shoe through a diagonal brace into the upright. Give the shoe a seat, the brace a pivot and the upright a flange. Leave a visible gap behind the brace. A dark service channel can carry several shallow cable runs on one backing surface.
3. **Edge treatment.** Cutting corners off a profile changes its outline. The cap can still meet the side at a sharp angle. For a new solid plate, try extrude_polygon with bevel and bevel_segments. On existing geometry check bevel_edges eligibility for an isolated edge or a complete convex rim. Start with one segment and increase it only if the highlight breaks into visible facets. Inspect thin lips and adjacent gaps after the cut.
4. **Repetition.** Fit one master between its neighbours. Check its visible support. Test loading or service access when the brief requires it. Use object_instance for shared parts, with array for regular spacing. Check both ends of the run. Keep distinct end fittings independent. Shared UVs repeat the same damage and serials, so reserve unique markings for separately mapped surfaces.

## Finish and inspect

In Mesh, check UV coverage and scale before painting. For a trim sheet, align the long UV axis with the channel and leave padding between strips. A box projection across several disconnected pieces can stretch one marking across the whole set. Inspect each piece with a checker.

Author the coating in ATK Materials. Use a shared mask for changes that belong together, such as exposed metal and smoother paint wear at a latch. Place grease around pivots and scuffs along travel paths. Leave broad areas quiet. Use a familiar feature such as a handrail or hatch to establish scale.

For mapped work, send material_source with the current Mesh revision and geometry enabled, then texture_from_mesh in Materials. Refresh the snapshot after UV changes. Import the published revision with material_import and bind it with texture_assign or texture_assign_many. Check material_handoff for unmapped faces. Compare the same camera in plain shading, material mode and the destination renderer. Check seams, clipped highlights and dark recesses separately.

## Review component costs before delivery

Count exported triangles by component, grouping repeated parts by function. Check how the destination handles instances. Identify the largest contributor and the visual cue it buys. Try a cheaper version of that component if its cost looks disproportionate. Compare matched views before deciding which version to keep.

Check texture dimensions, channel packing, material count and file size alongside triangles. Measure runtime memory and draw calls in the target renderer when relevant. Leave unmeasured costs unknown. Report the trade-off and any visible loss at the closest angle.
