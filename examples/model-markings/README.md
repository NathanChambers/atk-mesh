# Model marking examples

| Model | Project | Replay batch | Captures |
| --- | --- | --- | --- |
| Eye socket, 48 quads | [Project](eye-socket-project.json) | [Batch](eye-socket.json) | [Plain](eye-socket-plain.png), [marked](eye-socket-marked.png) |
| Mounting collar, 64 quads | [Project](mounting-collar-project.json) | [Batch](mounting-collar.json) | [Plain](mounting-collar-plain.png), [marked](mounting-collar-marked.png) |

Load either saved project or replay its batch with `atk-mesh-cli --port PORT --batch --input FILE` in an empty editor.

The eye highlights the lid margin and three continuation paths. The collar distinguishes the crisp rim from the blended root. Its footprint and axis indicate the mounting seat and insertion direction. These independent world-space guides require separate edits if the seat moves.

In the controlled revision, each model was built with and without marks. The marked runs selected 16 vertices by the lid-margin or seat-footprint guide. The controls selected the same vertices by height. Moving them +0.04 along Z produced identical geometry and preserved every face. The examples demonstrate review clarity and selection by intent. Human authoring time was not measured.
