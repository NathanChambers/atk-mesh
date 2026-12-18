# Anatomical edge flow

Start with `surface_add` and `flow.curves`. Read {"command":"help","topic":"edge-networks"} for syntax. Describe an orbit with an ellipse, use sphere projection for lids and derive the surrounding rows with offset and profile. Use spline landmarks for the lip contour and smooth bands between sparse skull sections. Mesh calculates samples, intermediate rows, count changes and symmetry. Connect partial arcs across the cheek.

Build the orbital loops, muzzle and shared cheek rows together before filling the skull. Avoid rectangular cutouts bridged to oval rims. Trace the outer transitions with inspect_loop and check flow_review.nearby_frames. Then hide the wires and check the same forms in plain clay. Revise any visible failure even when the numeric checks pass.

## Establish depth before adding loops

Set the scale from your subject. Use front and profile form guides at the same scale. Mark the crown, brow, eye centres, nasal base, lip seam, chin, jaw angles and ear roots. For a neutral adult without a likeness reference, start with the eyes near halfway from crown to chin, about one eye width between them, the nose base roughly halfway from brow to chin and the mouth seam about a third of the way from nose base to chin. Vary these for the design. Check the profile independently. Carry the forehead into the temples, the cheekbone into the jaw and the underside of the chin into the neck without a step.

Before committing detail, capture front, true profile and three-quarter shaded views with fixed centre and zoom. Make a sparse orbital, cheek and muzzle study first. Check depth at the eye centre, nasal wing and mouth corner with inspect_section or the profile guides. Interpolate surrounding skin across several rows. Repeatedly offsetting rings along the viewing axis creates raised tubes.

## Shape the connected study

- **Eyes.** Place each globe before fitting the lids. Compute the lid margin from the sphere at each sample, allowing for lid thickness and subdivision clearance. Wrap both corners back around the globe. The upper lid overlaps more of the eye. Make the lower lid nearly flush with the upper cheek. Let the brow overhang the crease. In profile a stack of parallel ridges means the support rows need to blend into the socket. Check the inner corner obliquely for an exposed globe edge.
- **Nose.** Give the bridge width, a rounded tip spanning several vertices, separate wings, nostril rims and a short central divider. Turn the openings underneath. The wings roll outward and then back into the cheek. Look up from below to distinguish real recesses from marks on a pointed wedge.
- **Mouth and jaw.** Fit both lips onto the curved dental volume. Pair seam landmarks, taper lip height into the corners and draw the corners back around the muzzle. Keep several cheek rows between a corner and a direction change. Check for a starburst, a horizontal shelf or a hard line across the cheek. Relax the surrounding rows while holding the lip seam. Preserve a soft hollow below the lip and a broad chin.
- **Ears.** Inspect front, side and rear. A flat front attachment leads into a recessed bowl, a branching inner ridge and a rolled rear rim with a gap behind it. Check the lower lobe in silhouette. A stack of uniform rings produces a cup.

After subdivision on a copy, compare the same three shaded views with the cage. Correct the largest silhouette error first using bounded move_vertices or deform region. Recheck the eye and mouth close-ups, both sides of each attachment and inspect_defects across all objects. Name any visible failure even if every numeric check passes.

## Connect the loops

Start the actual cage with **an orbital loop, a muzzle loop and the cheek between them**. Prove this small connected piece before extending it over the skull. If you already have a skull loft, use it as a shape reference. Replace the whole facial field between the temples, forehead and jaw together. Cutting separate rectangular index ranges for the eyes and mouth, then bridging to ovals, preserves four corner poles even after smoothing.

For a practical half-face layout, split the lower orbit at the inner corner, pupil and outer corner. Split the upper muzzle at the philtrum, nasal wing and lip corner. Join the pupil-to-outer arc to the wing-to-corner arc with matching span counts and two or more curved intervening rows. Use those rows' inner endpoints to bound the nose side and their outer endpoints to start the lateral cheek. Reuse the existing arcs as sides of the neighbouring patches. Continue the upper orbital arc into the forehead. Mirror across shared midline IDs. Check that the nose-side run actually reaches the muzzle on mesh edges.

Read `flow_review.nearby_frames` on the outer lid and mouth loops. Mesh follows complete quad bands on both sides to the first suspect row, stopping at ambiguous, incomplete or repeated rows. Review the returned path in wireframe. For a boxed organic transition, redirect the corners or replace the transition before continuing. An empty list cannot certify a good layout.

Start with the paths that make the expression readable. Adapt them to the actual anatomy, including stylised characters, extra eyes, beaks and long muzzles. A rigid mask or an explicitly specified layout may call for different flow.

## Lay out the face before filling the skull

1. Mark the silhouette, symmetry line, lid corners, nasal wings, mouth corners and chin. Use form_guide_set for primary arcs and crossing paths. Work from a shared set of landmark vertices. Keep an ordered list of IDs for each path you build.
2. Wrap each eyelid with closed loops expanding into an orbital oval. Sweep the top into the brow, the inner arc down the nasal bridge and the lower arc across the cheekbone. Extend a longitudinal bridge into the nose tip. Wrap each nostril and take its outer wing down the nasolabial fold.
3. Run lip loops out to a wider curved muzzle. Continue its upper sides towards the nasal wings and its lower arc under the chin. Match upper and lower corner landmarks to prevent a twist. Leave several rows to turn between the rim and the cheek.
4. Construct the intervening cheek as a fan of curved quad rows. Share a segment of the lower orbit along its top and a segment of the muzzle along its inner side. Run a diagonal from the side of the nose past the mouth corner toward the jaw. Carry the remaining rows into the temple and neck. Place isolated valence-three and valence-five turns on broad quiet surfaces away from lid and lip margins. Avoid four poles framing each feature like a window.
5. Fill the remaining skull. Let an ear grow from a curved shared root. Keep the front flush, turn the rear helix back with thickness, route a separate antihelix into the bowl and taper the lobule into the head. See help intent Shared attachment.

## Build and check a transition

On a closed path with at least eight vertices, `flow_review.box_like` flags either four turns of 65–115 degrees covering at least 75% of total turning, or a `four_pole_frame` where exactly four interior junctions turn 40–115 degrees each and at least 240 degrees combined. Turns are unsigned 3D changes in edge direction. Curvature can contribute. Check `junctions` for vertex IDs, valence and boundary status. A false result on the inner rim says nothing about the outer transition. Inspect both, including the runs that leave the poles.

Use an open band between matching portions of the orbit and muzzle. Carry the generated side paths into the nose and lateral cheek. Inspect the exposed edges before closing the jaw. For a projected cage, reuse the same layout under options.network.flow on preview_structure. Use explicit atlas charts when the reference needs separate ray directions.

Before adding detail, capture mode topology from the front and three-quarter view. Trace the outer orbit, outer muzzle and a continuous run across the cheek. Call inspect_loop with path set to ordered vertex IDs, response full and closed true for a ring or false for an open run. Omit the repeated closing ID. A path proves connectivity only. Check flow_review and follow the actual edges through each junction. For a guide use inspect_edge_flow with object, guide and radius. Inspect spacing and the next two rows outside each rim.

If the outer row still describes a box, move the junctions. For two adjacent quads use inspect_patch on their face IDs. Keep its ordered boundary and try a different opposite pair in the six-corner outline with retopologize action patch, curved_quads true and polygons indexing that boundary from zero. Check both quads are convex in projection. For a wider turn rebuild a larger disk. Redistribute with bounded move_vertices while holding the rim and comparing the silhouette. Recheck the same paths, a shaded grazing view, inspect_defects and a subdivision copy. A deliberate sharp turn is valid. Mesh integrity alone cannot judge anatomy.
