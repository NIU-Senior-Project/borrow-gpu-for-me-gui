# BGFM Desktop

A native desktop client for the [borrow-gpu-for-me](https://github.com/NIU-Senior-Project/borrow-gpu-for-me) private GPU-sharing system. Built with **Rust**, [GPUI](https://gpui.rs/), and `gpui-kit` **1.2.0**.

This repository contains the desktop client only. The Manager, Node Agent, scheduler, and CLI remain in the core repository; no Python/Tkinter prototype or GUI code is mixed into them.

## Features

- Dark desktop dashboard for registered GPU nodes and visible jobs.
- Explicit GPU scheduling filters, including a specific node, vendor, model, and minimum VRAM.
- Local UTF-8 job-script selection and validation before dispatch.
- One explicit job submission per action, with a stable idempotency key after an uncertain outcome.
- Confirmation before cancelling a dispatchable or running job.
- Incremental log retrieval with monotonic byte cursors.
- Artifact selection and streaming downloads with size and SHA-256 verification.
- A managed, masked login flow compatible with the existing CLI configuration.
- Background HTTP, file-selection dialogs, and artifact I/O; the UI is not blocked by network requests.
- Dedicated dev-shell creation, local-terminal open/reconnect, remaining-lease control, and confirmed early termination.
- Read-only live estimates and terminal ledgers with local integer recomputation of every displayed charge.

Device enumeration in the desktop is informational. It is **not** presented as a GPU-kernel or ROCm benchmark. Use a real workload on a real Node Agent for hardware validation.

## Interactive dev shells

Choose **Create dev shell** on the workload page. It uses the image, scheduling filters, price ceiling, and **Runtime timeout** as the initial authorization period; the Manager replaces any submitted script with its own keepalive. Only nodes advertising dev-shell support and a sufficient absolute session limit are eligible.

After the job reaches **RUNNING**, select it under **Jobs** and choose **Open / reconnect**. The desktop starts the core `bgfm dev-shell JOB_ID` command in a real local terminal. The core CLI—not the GUI—generates a fresh private Ed25519 key, obtains a one-time grant, pins the advertised SSH host key, and enters the existing container. Closing SSH does not end the container; reconnecting creates a fresh grant for the same job.

The desktop searches common terminal emulators. Set `BGFM_CLI` to the core CLI executable (default `bgfm`) and, if needed, `BGFM_TERMINAL` to one terminal executable. These values are executable paths or names, not shell command strings.

The lease control sets the **remaining seconds from the server's acknowledgement**, rather than incrementing a client timestamp. The Node Agent enforces both the dynamic deadline and the absolute session limit. A disconnected lease PATCH is never automatically retried; read-only refreshes reconcile an unknown result. **End shell** requires confirmation and persists cancellation before stopping the container, revoking its grants, and releasing the allocation. Once a job reports cancellation intent, Open / reconnect and lease changes are unavailable even if the terminal node response is still pending; a retryable cancellation error is reconciled by a read-only refresh.

Billing is read-only. The panel displays billable RUNNING milliseconds, the integer dispatch-price snapshot, currency, record type, and recent lease history, and rejects inconsistent values before display:

```text
cost_micros = ceil(billable_runtime_ms * unit_price_micros_per_hour / 3600000)
```

A `live_estimate` is superseded by the immutable `terminal_ledger`. If a started terminal job's ledger commit was interrupted, `terminal_provisional` displays a clearly labeled, locally rechecked provisional value and read-only refresh continues until reconciliation completes; it is never treated as final. A terminal job canceled before it started legitimately has a zero-valued `not_started` record. Neither the HTTP controls nor the terminal launcher provides a way to edit price, elapsed time, or ledger contents.

## Requirements

- Rust **1.92** or newer.
- A running BGFM Manager compatible with its [`v1` API](https://github.com/NIU-Senior-Project/borrow-gpu-for-me/blob/main/api/openapi.yaml).
- An existing **user bearer token** issued through the core system's supported login process.
- For dev shells only: the compatible core `bgfm` CLI, OpenSSH client tools, and a supported local terminal emulator.
- On Linux, the native libraries required by GPUI. CI installs ALSA, Fontconfig, Wayland, X11/XCB, XKB, and Mesa Vulkan development/runtime packages; see [`.github/workflows/ci.yml`](.github/workflows/ci.yml) for the exact list.

The desktop does not create Manager or Node credentials, bootstrap a cluster, edit server configuration, or manage deployment. Logging omits only the exact, deliberately nonexistent family used by `gpui-kit` 1.2.0's startup font comparison. Genuine font-load warnings—including an application accidentally requesting generic `monospace`—remain enabled.

## Build and run

```sh
cargo build --release
./target/release/bgfm-desktop
```

For development:

```sh
cargo run --bin bgfm-desktop
```

Open **Settings → Connection & identity**, enter the Manager origin and user token, then choose **Save & connect**. The application verifies the connection through authenticated read requests before displaying cluster state.

Only an HTTP(S) origin is accepted: embedded URL credentials, paths, query strings, and fragments are rejected. Prefer HTTPS. Plain HTTP is reserved for a trusted private network or an explicitly protected overlay such as Tailscale; the GUI does not add encryption to an ordinary HTTP connection.

## Managed configuration

The client reads and writes:

```text
${XDG_CONFIG_HOME:-$HOME/.config}/bgfm/config.json
```

It is the same `version: 1` configuration used by the BGFM CLI, so an existing CLI login is reused without copying tokens into the GUI. On Unix, the containing directory is restricted to `0700` and the file to `0600`. The configuration is ordinary JSON, **not an encrypted secret store**.

- The saved token is masked and is never populated into an editable input on startup.
- Leave the token field empty when saving to retain the existing identity.
- The token is not shown in the overview, status, application log, or submitted job content.
- **Sign out** removes the managed local configuration after confirmation. It does not revoke server-side credentials or delete jobs.
- Configuration writes and verified artifact publication use sibling temporary files followed by an atomic rename.

No user has to hand-author this file. The CLI remains a supported way to obtain and manage the initial token.

## Submission safety

A job submission is deliberately different from read-only polling:

- Node and job snapshots and log/artifact reads may be refreshed automatically.
- The submit action sends **one** POST. No automatic retry follows a disconnect, timeout, malformed response, or other uncertain result.
- The unchanged form retains one idempotency key after a failed request. Inspect the job list first. A further submission is sent only after another explicit user action.
- The HTTP transport itself is not used as a transparent job-retry mechanism.
- Cancellation requires a confirmation dialog; ordinary polling never cancels or redispatches work.

An uncertain submission ultimately depends on the Manager's idempotency-key implementation for deduplication. The desktop must not infer that a timed-out job was definitely created or definitely absent.

## Logs and artifacts

Select a job under **Jobs** to fetch its output from byte cursor zero. Later reads advance the cursor rather than replacing all accumulated output. Responses are tied to the selected job and selection generation, preventing an older request from populating a newly selected job even during A → B → A changes.

Artifacts can be downloaded once the selected job is terminal and the Manager reports its metadata. The client:

1. Validates the artifact name and recorded SHA-256 metadata.
2. Streams the response into a private temporary file rather than buffering it all in memory.
3. Checks both received length and SHA-256.
4. Renames the verified temporary file to the selected destination.

A failed, truncated, or corrupted transfer does not replace an existing destination. A successful verified download may replace the selected destination, so choose its path carefully.

## Verification

```sh
cargo fmt --all -- --check
cargo clippy --all-targets --all-features --locked -- -D warnings
cargo test --all-targets --all-features --locked
cargo build --release --locked
```

The suite covers private configuration round trips, model bounds, dev-shell routes and terminal argument safety, billing integer/lifecycle verification, transport errors, the single-POST disconnect rule, SHA-256 failure handling, real GPUI navigation and dev-shell controls, and complete-window offscreen rendering.

The Linux rendering test uses GPUI's actual WGPU offscreen renderer. To save the current Jobs-view PNG for inspection:

```sh
BGFM_RENDER_DIR=/tmp/opencode/bgfm-gui-render \
  cargo test --test render_desktop --locked
# /tmp/opencode/bgfm-gui-render/jobs.png
```

The PNG uses synthetic display-only records and never dispatches a job. Successful rendering is not evidence that a real GPU kernel ran.

### Opt-in existing-Manager acceptance

The ignored live test performs only authenticated **GET** operations and verified artifact downloads. It cannot submit, cancel, or redispatch a GPU workload.

```sh
BGFM_LIVE_JOB_ID=job_replace_with_an_existing_terminal_job \
BGFM_LIVE_ARTIFACT_DIR=/tmp/opencode/bgfm-gui-acceptance/artifacts \
  cargo test --test live_manager --locked -- --ignored --nocapture
```

It loads the normal CLI-compatible configuration, locates an existing terminal job, reads and recomputes its billing record, drains its incremental logs, and verifies every listed artifact. It deliberately prints sizes and counts rather than secrets or full job output. Run actual GPU acceptance through a separately reviewed real workload; do not repeatedly submit a previously validated ROCm job merely to refresh the GUI.

## Project layout

```text
src/main.rs       Asset registration, dark theme, and native window startup
src/appearance.rs Shared dark theme and installed Linux font selection
src/app.rs        UI state, background work, polling, and explicit mutations
src/ui.rs         Dashboard, node/job views, settings, logs, and artifacts
src/api.rs        One-request Manager transport and verified transfer I/O
src/terminal.rs   Direct-argument local terminal launch through the core CLI
src/config.rs     CLI-compatible XDG configuration and private atomic writes
src/diagnostics.rs Env-controlled logging with one exact upstream-probe filter
src/model.rs      Shared API models and pre-dispatch validation
tests/            GPUI interactions, real offscreen rendering, and opt-in live GETs
```

## License

Apache-2.0. See [LICENSE](LICENSE).
