# Long-running editor sessions

Give the editor ownership of long-running commands. The agent, CLI, and MCP client should be able to disconnect, reconnect, and retrieve the outcome. A client timeout means the reply was lost or delayed. The edit may still be running or may already have reached disk.

In the atk-mesh respirator trial, a cartridge transaction exceeded the CLI's 180-second wait and completed after 236 seconds. Its workspace edit survived, but the agent had to recover it from the debug trace. A job receipt makes that recovery part of the ordinary command interface.

## Ownership and lifetime

| Owner | Responsibility |
| --- | --- |
| Workspace | Stores the authoritative model revision, accepted job requests, command receipts, and artifacts. |
| Editor process | Holds the workspace lock, executes jobs through the existing command engine, and controls when the editor exits. |
| Client | Supplies a stable job ID, polls status, reads receipts, and decides what work to submit next. |

Keep a single writer per workspace. Run jobs through the same validation, transaction, undo, persistence, and artifact paths already used by synchronous commands. An ordered batch stops at its first failed command and retains prior successful commands. Use a transaction when several changes must commit or roll back together.

## Submission and recovery

1. **Assign an ID before sending.** Let callers provide a stable ID and use it again if they lose the acknowledgement. Persist the accepted request before acknowledging it. The same ID and request should return the existing job. The same ID with a different request should fail.
2. **Keep status responsive while work runs.** Serve status from job metadata that can be read independently of the model lock. Return the job state, the current command index, the number of recorded attempts, and the last confirmed saved revision. Store individual replies so a client can retrieve a specific result and its artifact paths.
3. **Default expensive entry points to jobs.** Put the background path behind the normal CLI and MCP commands agents already use. Keep an explicit blocking option for scripts that need the result in the same call. A short request deadline should cover acknowledgement or polling. The editor owns the execution lifetime.
4. **Recover conservatively after an editor exit.** A client disconnect leaves execution running. If the process exits mid-job, reopen the workspace and report the job as interrupted. A crash between saving the model and writing the command receipt can leave the last command's outcome uncertain. Compare the saved revision and receipts before deciding what to submit next. Automatic replay requires a durable commit record that ties the operation ID to the saved model revision.

## Idle shutdown

Give each editor an idle deadline and a way to renew or pin it. Start a fresh interval after a job finishes. Keep the editor alive while work is active, even if all clients have disconnected. Status requests and viewer polling should leave the deadline alone.

Offer a close-when-idle operation that takes priority over a pin. Once requested, stop accepting new jobs, finish the current job and persist its results, then release the workspace lock and exit. Another editor can reopen the saved workspace and return its previous job receipts.

## Migration checks

- Drop the connection before receiving the submission reply. Repeat the same request ID, fetch the original receipt, and verify that each edit applied once.
- Poll an active job while a deliberately expensive command holds the model lock. Verify that status responds within the client deadline and reports the correct saved revision.
- Introduce a command failure partway through a batch. Verify the command index, prior successful edits, and that subsequent commands were never attempted.
- Stop the editor between saving a model edit and recording its receipt. Verify that the next editor reports an interruption and preserves the information needed to diagnose the uncertain command.
- Keep a viewer polling an idle editor and verify that the editor exits. Repeat with a pinned editor, then unpin it and verify that the countdown starts again.
- Request close during a batch. Verify that the job finishes, the editor exits, and a fresh editor can acquire the workspace lock and retrieve the receipt.

## atk-mesh reference

Standalone CLI and MCP `transaction` calls use the same persisted job path as `batch_submit`. A client can supply `job_id`, poll `batch_status`, and request `reply:1` for the transaction result. CLI `--wait` and MCP `wait:true` request a synchronous reply. The editor defaults to a 30-minute idle timeout and exposes renewal, pinning, and shutdown through `editor_lease`. [Command reference](command-reference.md#editor-lifecycle)

The implementation keeps transport defaults, job storage, and editor shutdown separate. The CLI and MCP adapters submit jobs. The job runner owns execution status and receipts. The server owns the idle lease and retains the existing workspace lock until it exits. [Transaction submission](../src/transaction_jobs.rs) · [Batch jobs](../src/batch_jobs.rs) · [Editor lease](../src/editor_lease.rs) · [CLI integration tests](../tests/cli.rs)

## Sibling tools

ATK-CAD, ATK-Audio, ATK-UI, ATK-Vector, and ATK-Agents expose the same `batch_submit`, `batch_status`, and `editor_lease` commands through their CLI and stdio MCP. Use `batch_submit` for operations that may exceed the client's deadline. Direct commands retain their synchronous reply format.

The sibling CLIs start a detached editor for the selected session. The editor accepts local requests through the session's job directory and runs one job at a time through the tool's native command dispatcher. The dispatcher keeps its existing write locks, batch semantics, and save paths. Job status and receipts use separate files, so clients can poll while a command is running. Report `saved_revision` when the native dispatcher supplies a confirmed persisted revision.

The five independently buildable tool repositories carry identical copies of `src/editor_jobs.rs`. Keep those copies in sync when changing the job protocol, storage, lease, or detached launcher. Mesh continues to expose the contract through its workspace editor.
