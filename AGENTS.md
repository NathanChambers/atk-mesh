# ATK Mesh

Keep the atk-mesh skill a lightweight entry point for tool and help
discovery. Put modelling instructions, examples, troubleshooting and
workflow advice in the native help topics. Link them from the relevant
intent or task and test discovery through the public interface.

Keep this repository focused on the Mesh tool and viewer, their build
files, skills, user documentation, maintenance tools and automated tests.

Keep project data and examples out of this repository. Do not create an
`examples/` directory or check in saved projects, sample meshes, replay
batches, captures, or exports.

Use the OS temporary directory for trials, examples, and generated assets.
For regression tests, construct minimal inputs in the test or keep small,
purpose-built fixtures under `tests/fixtures/`. Tests must run without
saved project data or example files.

Keep local state such as `.mesh/`, `.team/`, `.workspace/`, sessions,
browser logs and crash dumps outside the checkout. Run trials from an
external working directory with explicit paths to the release binaries.
Keep operator projects, manual benchmark inputs, screenshots, audit
reports and planning notes in a separate workspace.

Before committing, check tracked, untracked and ignored paths. Verify
that tests and documentation do not depend on local working files.
