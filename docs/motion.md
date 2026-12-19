# Motion authoring

Use query_rig to read the bone names and world bind pivots. Use query_animation to list existing clips. Work in mesh units, seconds and parent-local XYZ degrees. Start with a few strong poses. Keep the root still for in-place playback. Inspect the contact, passing, reach and recovery silhouettes before adding detail.

## Two-handed props, spatial poses and transitions

Animate a shared world-space prop pivot once. Use one grip per arm. Mesh evaluates both hands from that frame, then converts the prop to parent-local tracks even when it is attached to a hand. Use native controls before generating dense targets. Example motion fragment (replace names and dimensions with bind measurements):

```json
{"fps":120,"prop":{"bone":"Staff","keys":[{"phase":0,"position":[0,1,0.3],"rotation":[-45,0,0]}],"grips":{"front":{"chain":["Arm","Forearm","Hand"],"palm":[0,-0.06,0],"anchor":[0,0,0.05],"pole":[-1,0,0]},"rear":{"chain":["Arm2","Forearm2","Hand2"],"palm":[0,-0.06,0],"anchor":[0,0,-0.05],"pole":[1,0,0]}}}}
```

Each key has phase, position and XYZ degrees, optional mix 0..1 to release both arms. Anchor is prop-local and palm is hand-local. Pole is a world point. Grip mix scales contact. Default orientation follows the prop with free swing to align the hand along its forearm. Set grip rotation in prop space and slack in degrees for partial freedom (rotation alone locks orientation). Use a rig preference bend of 10â€“20 degrees for some give. Inspect finger closure separately. A high max_error means check reach, limits and pelvis placement. Keep the prop path within both arms' reach. For action clips use identical start and end grips and body poses as the guard. Omit keys to follow an existing mixed prop track. Optional prop.relative_to uses a torso or other independent frame.

Use rig_rotation_limits_set with optional limits and preferences. Preferences replaces the map keyed by tip bone, e.g. {"Hand":{"pole":[-1,0,0],"rest":[0,0,0],"stiffness":0.1,"twist_share":0.85,"bend":15}}. Rest is local XYZ, stiffness blends toward rest, twist_share moves axial roll into the forearm (default 1). Bend is the preferred residual angle for free swing. Existing bone limits remain hard bounds. Ordinary IK can also inherit the tip pole, rest, bend and stiffness. Its twist_share defaults to zero for compatibility. Query rig to inspect. For spatial posing, combine poses.translations on the pelvis and chest rotations with planted motion.ik targets. Set relative_to on a moving IK constraint for a bone-local target and orientation.

Motion mixes are ordered, sampled over normalized output phase before IK and props. For a transition use "mixes":[{"clip":"Walk"},{"clip":"Run","phase":0.1,"rate":1,"transition":0.25,"inertial":true}]. Phase offsets align contacts, rate counts source cycles, transition is seconds. Inertial decay uses initial local displacement and velocity. Optional weight and mask (bone name to 0..1, unlisted bones excluded) layer an upper pose over legs. Use planted IK or prop grips after mixing to retain contact. Bake to a new clip and capture a sheet or animation. Native clip edits recompile dependent mixes. Detach a mix before removing its source. Live game blends can still require a post-mixer correction.

Query_animation kind quality samples at fps (default 240). Filter bones by name array. Reports worst values and times, including grip gap in mesh units, bend and signed twist in degrees, speed, acceleration, turn, angular speed, limit corrections and loop seams. Gaps include released frames. Optional prop overrides grip definitions for comparisons. Low-foot slide uses height above each foot minimum and optional world velocity per second. Pelvis distance to the horizontal support segment is a balance proxy. Review strain separately with kind strain.

## Character studies and retargeting

Use `{"command":"animation_set","name":"Run","transfer":{"path":"Reference.json","clip":"Run","contacts":true}}` for a faithful walk or run. FBX transfers default to the source sampling density up to 240 intervals, with linear interpolation between samples. Keep the original phase and duration. Omitting contacts gives direct FK.

For looping locomotion, contacts:true retains the pelvis, asymmetric leg poses and swing trajectories. Each ankle's low samples determine support independently. Vertical two-bone IK aligns the lowest target foot or toe weighted vertex with the floor, fading to zero over 7% of source leg height above minimum ankle height. The displacement is bounded to 7% of target leg height and available extension. The knee supplies the pole and the foot keeps its orientation. Unweighted rigs use bind ankle height. Use contacts:{"floor":0} to specify the plane. Corrections become editable pose keys. No horizontal locking or inferred controller speed. Inspect the actual sole at playback speed.

Use motion.gait for procedural locomotion. For compatibility, supplying speed or stance inside contacts explicitly requests procedural leg and pelvis replacement with the original upper body aligned to left touchdown. Avoid those overrides for faithful transfer.

Orthographic clip captures automatically fit visible posed vertices. Sheets and animated comparisons share one camera across every sampled panel. Supply yaw and pitch for direction. Explicit center or zoom keeps manual framing. Use fit:true to refit, fit:false to disable. Perspective uses the supplied camera.

When a reference is available, begin with a pose study. Keep the original editable clip and work on a copy. Use query_rig kind roles to see recognized Y-up, +Z-forward humanoid roles. rig_set roles updates the map on an existing skeleton and takes role-to-bone names, for instance {"Pelvis":"Waist","Foot.L":"Ankle_L"}. A rig definition may also store roles. Map both sides and check leg_height (pelvis to left ankle). Roles match across skeletons. Unknown helper and prop channels stay at rest unless authored.

animation_set name with transfer instead of clip snapshots a source clip into editable FK keys. For external transfer, path is a Mesh project JSON inside the editor session workspace directory. Omit path for a local clip. Use phase to reconstruct a single normalized instant, phases for chosen beats, or samples for a cycle. step preserves holds at the chosen sampling cadence. in_place removes horizontal net hip travel. Use optional source_roles and target_roles for custom mappings. Use phase_offset to rotate a loop to the desired starting beat, travel_scale as XYZ multipliers on hip displacement, and omit as role names to leave free for constraints. Pelvis RMS uses displacement from frame zero. Limb directions are aligned across bind poses and pelvis delta is scaled by leg height. Check ankle clearance, reach and proportions after transfer. Use body-relative coordinates for comparisons. The source is only read on transfer.

```json
{"command":"animation_set","name":"Study","transfer":{"path":"Reference.json","clip":"Run","samples":16,"step":true}}
{"command":"query_animation","kind":"analysis","clip":"Study","compare":"Run","path":"Reference.json","samples":48,"bones":["Head","Foot.L","Hand.L"]}
{"command":"animation_update","name":"Study","pose":{"label":"key2","shift":[0,-2,0],"pins":["Foot.L"],"balance":0.15,"rotate":{"Chest":[3,0,0]}}}
{"command":"capture","clip":"Study","sheet":{"animated":true,"frames":24,"support":true,"speed":0.6}}
```

Analysis reports normalized XYZ travel, peak speed phases, beats at local maxima of summed displacement, holds, estimated low ankle and flight intervals, and optional paths. Compare reports RMS error of pelvis-relative positions in leg heights at equal normalized phases. bones takes role names here. Low means within 3.5% of leg height above each ankle's minimum. This estimate cannot establish sole contact.

Use animation_update block with an array of increasing phases to replace any clip (including procedural gait) with independent editable keys named key0, key1 etc. Omit 1 on loops. This flattens layers and constraints. To keep the original, transfer to a new clip first. Edit FK keys with animation_update pose. Supply label, or a new label with phase to insert a sampled breakdown. rotate adds local XYZ angles, world sets absolute joint orientation, shift translates pelvis in world space, targets maps tip names to world positions, poles maps tips to pole points. pins retains pre-edit tip positions and orientation via two-bone IK. balance moves hips horizontally toward pin centroid by a 0..1 fraction, an approximation to support. Inspect targets for clamp error. Pins apply at the edited key. Use motion.ik for sustained plants. patch merges raw fields into that key. Separate pose, retime, block and motion_patch requests.

motion.layers is an ordered array of named additive layers, each with poses containing phase and explicit rotations or translations, optional rates, ease and hold. Use weight (0..1), muted or delay in cycle fractions. Layers evaluate before IK. Use motion_patch to replace the layer array. For corrective volume, weight a child helper to the compressing region and drive its local translation with motion.correctives, keyed by helper name. Each record takes driver, axis, range in signed degrees and translation at full activation. This joint-based corrective exports through ordinary GLB tracks. skin_weights_set smooth takes objects, iterations (1..20), strength (0..1) and optional locked vertex IDs. It diffuses existing weights along polygon edges, retaining four normalized influences.

For synchronized previews add sheet.compare with another local clip. Panels share camera and normalized phase. Set sheet.curve to a bone name for a vertical trajectory plot with playback cursor. sheet.animated returns inline WebP through MCP or a .webp artifact (2..96 frames). speed controls playback. support marks projected pelvis in orange and low or raised ankles/toes in green or blue. Use onion and trails with either view.

## Editable curves

Send animation_set with name and clip containing duration, looping and motion. The source stays with the clip. Native Mesh builds ordinary tracks for viewer, capture and GLB. FBX export is static. Each motion.poses item has phase (fraction of duration), optional label, rotations and translations keyed by bone. Omitted channels interpolate between their own keys. One value holds. Phases increase from 0 to 1. Omit 1 for loops, as Mesh wraps and closes them. Rotation keys are offsets from bind, applied X then Y then Z. Spread turns over keys less than 180 degrees apart.

```json
{"command":"animation_set","name":"Idle","clip":{"duration":4,"looping":true,"motion":{"poses":[{"phase":0,"label":"release","rotations":{"Chest":[0,0,0],"Head":[0,0,0]}},{"phase":0.43,"label":"inhale","rotations":{"Chest":[-1,0.6,0],"Head":[0.7,-0.4,0]}}],"lag":{"Head":0.05}}}}
```

Automatic slopes carry velocity through passing poses and ease at reversals. Set rotation_rates or translation_rates on a pose with the same bone keys to override tangents in degrees or units per full cycle. A zero vector settles the pose. Use lag in fractions of a cycle to delay channels. Non-looping tracks hold at ends. Bake fps defaults to 60. Raw interpolation cubic uses a separate per-segment ease and pauses at each key.

## Arms from A-pose or T-pose

Use pose field `"arms":{"L":[18,14,11],"R":[-12,25,9]}` for a hanging-arm reference without converting bind angles. Each triple gives shoulder swing (positive back), elbow bend (positive forward) and outward spread, in degrees. Mesh measures the shoulder-to-elbow direction in the XY plane, swings around X and spreads around Z. Zeroes lower the arm. Keep wrist and finger rotations in rotations. The default names are UpperArm.L and Forearm.L and the .R equivalents. For another skeleton supply motion.arm_chains such as `{"L":["leftShoulder","leftElbow"]}`. Choose either arms or direct rotations for each pair throughout a clip. Apply lag by actual bone name.

## Walk and run

For Y-up bipeds facing +Z, motion.gait supplies moving ankle targets, heel roll, toe-off, swing and hip travel. Supply stride as distance per complete two-step cycle and stance as the planted fraction per leg. Use speed times duration for stride. For game-driven phase use the game's actual stride length. Default pelvis is Pelvis and left/right are [Thigh.L,Shin.L,Foot.L] and the .R equivalents. Override pelvis, left and right with your rig names. Left contacts at phase 0, right at 0.5. A stance below 0.5 gives flight. Try 0.55 for walking and 0.28 for running.

Optional gait fields use absolute mesh units. floor defaults to Y=0. width is the separation between ankle centers, positive X on the left. heel and toe are positive distances aft and forward from the ankle. roll is the toe-off angle in degrees. lift is swing clearance, sink lowers the pelvis, bounce is peak-to-peak travel, sway is lateral amplitude. Increase sink or shorten stride for reach errors. Check constraints in the edit result for clamped_samples and max_target_error. Hip movement adds to any authored pelvis offsets. Leg rotations seed the IK solver. It owns the final leg tracks.

Author the upper body yourself. Read the bind stance first. On a diagonal A-pose lower the arms around local Z before judging the silhouette. Swing the arms opposite the stepping legs. Offset the rib cage, hands and gaze. Avoid matching every extremum. Use extra breakdowns for a strong push, relaxed passing pose or a leading guard. Compare front, profile and game camera.

```json
{"command":"animation_set","name":"Walk","clip":{"duration":1,"looping":true,"motion":{"gait":{"stride":120,"stance":0.55},"poses":[{"phase":0,"rotations":{"Pelvis":[0,-4,0],"Chest":[0,8,0]}},{"phase":0.5,"rotations":{"Pelvis":[0,4,0],"Chest":[0,-8,0]}}],"lag":{"Chest":0.04}}}}
```

## Other constraints

motion.ik accepts a list of chains in solve order. Each has chain (three directly parented bone names), pole (world point) and targets. Each target needs phase and position in mesh world space. Optional rotation is absolute world XYZ. For a stationary interval put plant:true at its beginning and repeat position and rotation at the end. Omit rotations throughout to preserve FK tip orientation. Each bone may participate in one constraint. Use the raw animation_ik_bake command for a one-time fixed target on ordinary tracks.

## Review and revise

The stance_pelvis_x fields give the signed lateral pelvis offset from each supporting ankle. Use this as a weight-transfer cue. It does not estimate body mass.

Set sheet.onion to true to overlay the preceding cell at quarter opacity for a spacing check. For silhouette comparisons keep the same camera, cell size and framing.

Use batch for numeric commands and capture for inline images. Width and height apply per cell. sheet accepts 2ÃƒÂ¢Ã¢â€šÂ¬Ã¢â‚¬Å“24 frames, columns, optional start/end seconds and trails (bone names). Sheet cells are review-only. Use time for a single frame. The returned times follow row order.

```json
{"command":"capture","clip":"Walk","mode":"material","sheet":{"frames":8,"columns":4,"trails":["Foot.L"]},"center":[0,92,0],"zoom":5,"width":240,"height":350,"yaw":75}
{"command":"query_animation","kind":"motion","clip":"Walk","bones":["Pelvis","Foot.L"],"samples":60,"paths":true}
{"command":"query_animation","kind":"source","clip":"Walk"}
{"command":"animation_update","name":"Walk","motion_patch":{"gait":{"lift":5}}}
```

Review vertical ranges, velocity changes, acceleration, endpoint vertex mismatch, min_y and contact errors. Use paths for equally spaced joint positions. Stance drift measures ankle error relative to the moving, rolling target. It cannot certify shoe clearance or weight distribution. Use inspect_fit for inter-object collisions. Sample again after export changes.

motion_patch merges objects recursively. Null removes a field and arrays replace as a whole. Changing duration or looping regenerates motion. Use animation_update with detach:true alone to discard the source and edit baked tracks directly. Save the source before detaching. Replace clips by name only when intended.

## Pose-first character work

Block contact, compression, passing and extension as labeled poses. Compare the side silhouettes before adding lag. For an expressive run vary the torso and shoulder line through compression, drive and flight. Use a planted or rolling foot to support the pose. Keep the root still for a distance-driven controller.

A motion.library object maps names to reusable plain pose records. A pose can also reference an earlier label in the same clip. Use from to copy, mirror:true to reflect through X (names .L and .R, arm keys L and R), only for destination names or arm sides, base for another pose underneath, mix from 0 to 1 for the copied channels, and offsets for additive rotations. Direct channels override the result. Rates and timing belong to each destination pose. Copy library definitions between clips to share a vocabulary. The library is stored with each clip.

```json
{"poses":[{"phase":0,"label":"reach","rotations":{"Chest":[8,12,2]}},{"phase":0.22,"label":"pass","from":"reach","mix":0.3,"offsets":{"Chest":[3,0,0]}},{"phase":0.5,"from":"reach","mirror":true},{"phase":0.72,"from":"pass","mirror":true}]}
```

Pose ease selects smooth, linear or step on the outgoing segment. hold delays departure in fractions of the cycle. For stepped channels motion.cadence maps bone names to positive sample intervals, such as {"Spine":3,"Hand.L":2} at 60 fps. Stepping uses the clip sample grid. Use animation_update retime with a map of labels to new phases for a group edit. Keep labels unique and in order. Lag and tangent controls remain available.

Use motion.twists to drive separate weighted twist helpers. Map an undriven helper name to {"driver":"Hand.L","axis":[1,-1,0],"fraction":0.5}. The helper inherits its parent motion and receives that fraction of the driver local twist about the specified rest-space axis. Use a negative fraction for counter-rotation. Parent the helper alongside the hand under the forearm to distribute wrist roll without moving the hand.

For rolling feet, gait.toes is an optional pair of toe joint names, each parented to its foot. Weight the forefoot to that joint. The solver flexes the toes against toe-off and releases in swing. gait.strike sets signed landing pitch, gait.poles overrides both knee pole positions. For direct motion.ik targets use anchor as a tip-local XYZ offset (heel, ball or toe) with world rotation. Position places that point at the key. A repeated plant holds a fixed contact and orientation. Per-target mix fades between authored FK (0) and IK (1). Reach error includes intentional blending.

skin_weights_set auto accepts objects and bones arrays, radius in model units and optional influences (1-4). It weights nearby bone segments using the explicit tail, sole child or joint pivot. Scope by anatomical region to prevent opposite-limb leakage. Use ramps for joint refinement and rigid weights for hard plates. query_animation kind strain with clip and samples reports the 20 worst edge length ratios and times. Review these in posed topology captures. Check clavicles, forearm twist, fingers, toes and garment overlaps.

## Native FBX character import

Use import_fbx with workspace-local path and mode inspect to list takes, fps and mesh names. Static remains the default in meters. Mode character uses centimeters and a fresh rig. Select skinned meshes by exact node names with meshes. Include clips as an array of records with name, take (optional for one stack), inclusive frames [start,end] and looping. Mode animation attaches clips from a compatible companion file to that imported rig by joint name and saved bind transform. Keep clip names unique. Works with original stacks and explicit frame slices. Maximum 10000 intervals per clip and 250000 joint samples per request.

query_animation kind fbx requires clip and bone. It reports source layer:property:axis channels with [absolute frame,value,interpolation,left dx,left dy,right dx,right dy] keys and column-major bind. These retain original in-range values even after raw track edits. Playback samples transforms at file fps, flattened to XYZ rotation and translation. Animated scale, special inheritance, materials, normals and UVs are outside this path. Use one linear skin per mesh. Playback normalizes the four strongest weights. Original influences stay in rig.source_weights. Use animation_sample kind vertices for weights and fbx_weights at individual vertex IDs. Compare displayed poses before relying on a new skeleton. Save the original FBX for exact authoring data.
