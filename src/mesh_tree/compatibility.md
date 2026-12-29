## Snapshot compatibility

`tree edit` is deprecated for independent edits. It remains supported for
checked snapshot exchanges. When you need a separate result without
snapshot validation or a refreshed snapshot, replace
`tree edit SOURCE SNAPSHOT NEW OP PATH ARGS` with `tree revise SOURCE NEW OP PATH ARGS`.
Revise reads SOURCE directly. It skips the snapshot fingerprint check and
does not create NEW/tree. Keep tree edit if either behavior is required.
Use `tree update` only when you intend to modify a native workspace in place.

For pending file edits, run `tree apply SOURCE SNAPSHOT NEW` first. If the
source changed, export again and reapply the intended changes to the new
snapshot. Do not overwrite the original. For checked file exchange use
`tree export SOURCE SNAPSHOT` (schema 3). The older writers `tree export-json`
(schema 1) and `tree export-pages` (schema 2) are deprecated for new workflows.
Keep them for readers tied to those layouts. All three remain readable by
tree apply. No removal is scheduled.

To carry pending schema 1 or 2 file edits forward, use fresh destinations.

    tree apply ORIGINAL OLD_SNAPSHOT EDITED
    tree export EDITED NEW_SNAPSHOT

Use EDITED as the source for NEW_SNAPSHOT. If the original fingerprint
has changed, recover the matching original before applying old edits.
Keep the original and old snapshot until the new reader is verified.
Use the previous writer on EDITED if the consumer still needs its layout.

## Portable copies

- `tree legacy SOURCE NEW` makes a JSON copy for older consumers. Keep the
  original for recordings, notes and unrelated files.
