## 1. Single derivation
Behavior-preserving refactor. No output changes in this group.
- [ ] 1.1 Write a golden table test in `terminal_title.rs` `sink_tests` over today's inputs (idle, working, blocked, each with and without a previous state). It records the herdr `report_args`, the `write_transition` bytes for OSC 7501 on and off, BEL, OSC 777 and the TUI JSON line. Verify: `justrust test -p jcode-tui --lib terminal_title` passes on the unchanged code.
- [ ] 1.2 Add `Unknown` and `Error` to app-core `SinkState` (`status_sinks.rs`, `as_str` `unknown` / `error`), keep `Clear`. Add `status_for_event(&ServerEvent)` and route `state_for_permission_event` callers (`server.rs:66`) and `live_status.rs:161-168` through it. Verify: `justrust test -p jcode-app-core status_sinks` and `justrust test -p jcode-app-core live_status` pass, with a new test that one wait and one resolve give the same state through both paths.
- [ ] 1.3 Add `AgentStatus { state, kind, message }`, `BlockKind::Permission` and pure `App::agent_status()` in `terminal_title.rs`. Remove the TUI-private `SinkState` and `to_sink_kind`. `sync_herdr_agent_state` maps herdr state, OSC, BEL, OSC 777 and the JSON hook from one `agent_status()` call. Map new states in `herdr::AgentState` (add `Unknown`, `as_str` `unknown`). Verify: the 1.1 golden table passes unchanged; `justrust test -p jcode-tui --lib herdr` passes; `justrust check -p jcode` passes.

## 2. Disconnect, unknown and error
Depends on 1.
- [ ] 2.1 Failing test first: an app with `permission_waiting = true` goes through `handle_disconnect`, then `agent_status()` must not be `Blocked`. Also: after `handle_disconnect` the status is `Unknown` with message `reconnecting`. Both fail on the code from group 1. Name the tests `agent_status_*`. Verify: `justrust test -p jcode-tui --lib agent_status` shows the two new tests failing for the stated reason.
- [ ] 2.2 Add the connection field on `App` (connected, disconnected since `Instant`, stopped with reason). `handle_disconnect` (`remote.rs:1264`) clears `permission_waiting`, sets disconnected, and calls `sync_herdr_agent_state`. A successful connect sets connected. The protocol-error path (`remote.rs:1137-1150`) sets stopped with the reason and syncs before it returns `Quit`. Verify: `justrust test -p jcode-tui --lib agent_status` passes, including a new test that stopped gives `Error` with the reason.
- [ ] 2.3 Call `sync_herdr_agent_state` from the disconnected redraw ticks in `reconnect.rs` (`redraw.tick()` arms). Verify: fake-herdr test (pattern of `herdr_cli_run_child` with `TEST_REPORTER_OPT_IN`) shows one `--state unknown` report after a disconnect and one `--state idle` report after reconnect, with the same `--agent-session-id`.
- [ ] 2.4 OSC grace in the writer: for `Unknown`, write nothing until 5 s after the disconnect, then `state=error:app=jcode`. `Error` writes `state=error:app=jcode` at once. A reconnect inside the grace writes nothing when the payload equals the last one written. BEL and OSC 777 write nothing for both. Use an injected clock, not sleeps. Verify: `justrust test -p jcode-tui --lib terminal_title` covers before grace, after grace, reconnect inside grace, and stopped.

## 3. Rate-limit retry
Depends on 1.
- [ ] 3.1 Failing test first: after the queued auto-retry branch (`server_events.rs:1159-1186`), `agent_status()` is `Idle`. It must be `Working`. Verify: `justrust test -p jcode-tui --lib agent_status` shows the new test failing for that reason.
- [ ] 3.2 Add the retry step to `agent_status()` (predicate as `server_events.rs:832`) with message `rate limited, retry in Ns`, N fixed when the retry is queued. Do not change `is_processing` or `ProcessingStatus`. Verify: 3.1 passes; a test with retries exhausted gives `Idle`; a fake-herdr test shows `--state working --message "rate limited, retry in Ns"` sent once while time passes.

## 4. Blocked action and protocol field
Depends on 1.
- [ ] 4.1 Add `action: Option<String>` with `#[serde(default, skip_serializing_if = "Option::is_none")]` to `ServerEvent::PermissionWait` (`jcode-protocol/src/wire/events.rs:1112`) and to bus `PermissionStatus` (`jcode-base/src/bus.rs:437`). Verify: protocol round-trip tests for an event without `action` (decodes, serializes without the field) and with `action`; `justrust test -p jcode-protocol permission` passes.
- [ ] 4.2 Pass `request.action` from `report_permission_status` on wait and `None` on resolve (`safety.rs:38-56`, callers at 251, 311, 457). Extend the status hook signature and `permission_status_event` (`server.rs:53`, `src/cli/startup.rs:109`). Forward it in `client_lifecycle.rs:743-760`. Verify: `justrust test -p jcode-base safety` asserts the action reaches the bus; `justrust test -p jcode-app-core status_sinks` passes.
- [ ] 4.3 Store the action on the client (`server_events.rs:3466`) and clear it on resolve and on disconnect. `agent_status()` gives `Blocked`, kind `Permission`, message = action. Add `message` to `herdr::StateReport`, sent as `--message` in place of `label` when set, and compared in `submit` dedup. The tab rename keeps `label`. Message text goes through `label_for_herdr`. Verify: fake-herdr tests for `--message push` while blocked, the tab not renamed to `push`, label message when no action, and a 41-cell action cut to 40 cells.

## 5. Swarm hint and visible label probe
Depends on 1.
- [ ] 5.1 Failing test first: a turn ends while two other members are `running`, and `agent_status()` has no worker message. Then, in `agent_status()`, when idle and other members of `remote_swarm_members` have status `running`, set message `1 worker running` or `N workers running`. The state stays `Idle`. Verify: `justrust test -p jcode-tui --lib agent_status` covers 0, 1 and 2 running members, self excluded; fake-herdr test shows `--state idle --message "2 workers running"`.
- [ ] 5.2 Probe in a scratch herdr pane created for the probe (closed after): `herdr pane report-metadata <pane> --source jcode --state-label blocked=<text>`, then `herdr pane get` and a look at the pane. Record go or no-go, the command and the readback in `design.md` "Probe result: herdr visible state label". Code for it is a separate change if go. Verify: `design.md` has the dated result.

## 6. OSC 7501 gate, grammar and docs
Depends on 1 and 2.
- [ ] 6.1 Failing test first: with `HC_TERMINAL_ID=t1`, no `HERDR_ENV` and default config, `sink_policy` gives `osc7501 = false`. Then change the gate to `HC_TERMINAL_ID` non-empty and `[status] osc7501` and TTY. `HERDR_ENV=1` alone no longer enables it. Verify: `justrust test -p jcode-tui --lib terminal_title` covers herdr-app on, `HERDR_ENV=1` only off, empty `HC_TERMINAL_ID` off, config off.
- Note (no task): payload order is confirmed in `design.md` (OSC 7501 probe): `app` then `kind`, and either order records the same status. No readback needed. Task 6.2 is removed; 6.3 and later keep their numbers.
- [ ] 6.3 Payload writer: `state=<s>:app=jcode`, plus `:kind=permission` for a permission block, in the order confirmed in `design.md`. No `msg`, `progress` or `title`. Dedup on the full payload. Verify: byte tests for idle, working, blocked, error, rate limited and reconnecting; a test asserts no payload contains `msg=`.
- [ ] 6.4 Rewrite the `docs/HERDR.md` "OSC 7501 status sequences" and `[status]` sections to the two-host table and gate in `design.md` D3 and D4. Remove the 0.9.5 parser claim and the "unconfirmed" text at lines 23-26 and 33. Update the `osc7501` doc comment in `config.rs:569`. Verify: `grep -n "HERDR_ENV=1" docs/HERDR.md` shows no OSC 7501 gate claim; `grep -n "unconfirmed" docs/HERDR.md` is empty in the OSC section.

## 7. Acceptance
Depends on 1 to 6. Integration checks only.
- [ ] 7.1 `justrust check -p jcode`, then `justrust test -p jcode-tui --lib herdr`, `justrust test -p jcode-tui --lib terminal_title`, `justrust test -p jcode-app-core status_sinks`, `justrust test -p jcode-app-core live_status`, `justrust test -p jcode-protocol`, `justrust test -p jcode-base safety`. All pass.
- [ ] 7.2 Build `--profile selfdev`. In a herdr tab created for the test, run the build as the reporting agent (it sends `--agent-session-id`) with its own `JCODE_HOME`, `TMPDIR`, `JCODE_TEST_SESSION=1` and `--socket` (AGENTS.md "Verifying a change at runtime"). Read `herdr pane get <pane>` and `herdr agent get <pane>` for idle, working, blocked (a permission request) and unknown (stop the isolated server). Do not use raw `report-agent` calls as evidence. Also, in the same scratch herdr pane with no agent registered, run `printf '\033]7501;state=blocked:app=jcode\033\\'` from a plain shell and read `herdr pane get <pane>`. Record in `design.md` whether `agent_status` changes. Close the tab. Verify: each readback is recorded in `design.md`. If `unknown` is rejected or not shown, apply the fallback in `design.md` Risks and record it.
- [ ] 7.3 In an `hc` terminal created for the test, run the same isolated build. Read `hc ls --json` for idle, working, blocked with `kind: permission`, and error (stop the isolated server, wait past 5 s). Kill the terminal. Verify: each status is recorded in `design.md`.
- [ ] 7.4 `openspec validate surface-agent-status --strict` passes.

## Workflow follow-up
- Independent review of the diff against `specs/agent-status-projection/spec.md`.
- Commit with the configured Git identity and push to the current branch.
- Report the herdr-core one-word `msg` bug upstream (`design.md` "Upstream notes").
- Archive the change after review.
