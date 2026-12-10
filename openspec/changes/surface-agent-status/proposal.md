---
execution:
  version: 1
  depends_on: [improve-session-name-projection]
---
## Why
Jcode shows the wrong agent status in herdr and does not show it at all in herdr-app. The status is derived in several places that can disagree, and some states are wrong.
- herdr-app (herdr-core, `hc`) reads status only from OSC 7501 (`hc` status doc: "Status comes from the program's OSC 7501 reports: `idle`, `working`, `done`, `blocked`, `error`"). Jcode writes OSC 7501 only when `HERDR_ENV=1` (`crates/jcode-tui/src/tui/app/terminal_title.rs:100-110`). A herdr-app terminal sets `HC_TERMINAL_ID` and not `HERDR_ENV` (`openspec/changes/improve-session-name-projection/design.md`, "herdr-app probe"). So the only consumer of OSC 7501 never gets it. Commit 7b6e134c4 added OSC 7501 "so herdr-app shows jcode as an agent". Commit 35be0fb22 then gated it on `HERDR_ENV`.
- The OSC payload is `state=<s>:app=jcode` only (`terminal_title.rs:117`). It has no block kind and no message.
- The TUI state is derived twice in one function: herdr at `terminal_title.rs:245-251`, the other sinks at `terminal_title.rs:260-268`. The TUI has a private `SinkState` (`terminal_title.rs:72-78`). app-core has its own `SinkState` with `Clear` (`crates/jcode-app-core/src/server/status_sinks.rs:19-24`), exported as `StatusSinkState` (`crates/jcode-app-core/src/server.rs:48`). The server maps events in `status_sinks.rs:39-46` and again in `live_status.rs:161-168`.
- Disconnect: `handle_disconnect` clears `is_processing` (`crates/jcode-tui/src/tui/app/remote.rs:1355`) but never clears `permission_waiting`. While disconnected, nothing is reported: the reconnect loop draws through `crate::tui::ui::draw` (`crates/jcode-tui/src/tui/app/remote/reconnect.rs:653`), not the frame path that calls `sync_herdr_agent_state` (`crates/jcode-tui/src/tui/app/run_shell.rs:576`). So herdr keeps the last state, often `working` or `blocked`, for the whole outage. After reconnect a lost permission wait still shows `blocked`. A protocol error that stops reconnect (`remote.rs:1137-1150`) sets idle and quits with no status that says why.
- Rate-limit retry: the queued auto-retry sets `is_processing = false` and `ProcessingStatus::Idle` (`crates/jcode-tui/src/tui/app/remote/server_events.rs:1177-1178`) while a retry is pending. herdr shows `idle` (and herdr derives `done`) during the wait.
- Blocked has no reason. `PermissionWait` carries only `request_id` and `session_id` (`crates/jcode-protocol/src/wire/events.rs:1112-1117`). `PermissionRequest` has `action` (`crates/jcode-base/src/safety.rs:107-117`), but the bus `PermissionStatus` drops it (`safety.rs:50-54`, `crates/jcode-base/src/bus.rs:437-441`).
- Swarm workers: a turn end sets idle while workers still run (`remote_swarm_members`, `server_events.rs:2418`). The user cannot see that work continues.

## What Changes
- One pure derivation `App::agent_status()` in jcode-tui. Every TUI sink maps from it: herdr CLI, OSC 7501, BEL, OSC 777, TUI JSON hook. The TUI-private `SinkState` is removed. app-core `StatusSinkState` gets `Unknown` and `Error` variants and keeps `Clear`. One app-core function maps a server event to a state for both `status_sinks` and `live_status`.
- Disconnect clears `permission_waiting` and reports herdr `unknown`. Reconnect restores the real state. A stopped reconnect reports herdr `unknown` and OSC `error`.
- A queued rate-limit retry reports `working` with a message, not `idle`.
- Blocked carries the permission action. `PermissionWait` and bus `PermissionStatus` get an optional `action` field. Old clients and servers ignore it.
- After a turn ends with swarm workers running, the state stays `idle` with the message "N workers running".
- OSC 7501 is written inside herdr-app (`HC_TERMINAL_ID` set), not on `HERDR_ENV=1` alone: no OSC 7501 sequence strings appear in the herdr 0.9.5 binary, and upstream herdr docs name `herdr pane report-agent` as the integration path. The payload adds `kind=permission` for a permission block. It never carries `msg`: herdr-core does not record it, and a one-word `msg` drops the whole report (probe 2026-12-10).
- `docs/HERDR.md` status section is rewritten for the two hosts. The claim that OSC 7501 is unverified for herdr-app is removed.

## Capabilities
### New Capabilities
- `agent-status-projection`: one agent status derivation and its projection to the herdr CLI and to OSC 7501 for herdr-app.
### Modified Capabilities
None. `jcode-herdr-session-binding` (identity, ownership, sequence, resume) is unchanged. `session-name-projection` (in `improve-session-name-projection`, not yet archived) keeps its label rules. This change only replaces the label in `--message` while blocked or rate limited, as that spec allows display-only text there.

## Impact
- Code: `crates/jcode-tui/src/tui/app/terminal_title.rs`, `crates/jcode-tui/src/tui/herdr.rs`, `crates/jcode-tui/src/tui/app/remote.rs`, `crates/jcode-tui/src/tui/app/remote/server_events.rs`, `crates/jcode-app-core/src/server/status_sinks.rs`, `crates/jcode-app-core/src/server/live_status.rs`, `crates/jcode-app-core/src/server.rs`, `crates/jcode-app-core/src/server/client_lifecycle.rs`, `crates/jcode-protocol/src/wire/events.rs`, `crates/jcode-base/src/safety.rs`, `crates/jcode-base/src/bus.rs`, `crates/jcode-base/src/config.rs` (doc comment for `osc7501`), `docs/HERDR.md`. Tests beside each.
- Wire protocol: one optional field on `permission_wait`. Backward and forward compatible.
- JSON hook: may emit `unknown` and `error` lines. Consumers that match only known states ignore them.
- No new config key, no new service, no data migration.
- Depends on `improve-session-name-projection`. Its "Name projected to herdr" requirement put the session label in `--message`. D5 here changes that message while blocked, rate limited or idle with workers. Task 4.3 builds on its `StateReport.label`.

## Non-scope
- Changing herdr or herdr-core.
- A herdr socket API client.
- OSC 7501 `progress`. The `question` and `auth` kinds: jcode has no question tool, and OAuth blocking is unverified.
- Redesign of the server JSON hook beyond sharing the event mapping.
- The local (non-remote) runtime path. `sync_herdr_agent_state` returns early when `!is_remote_client()` (`terminal_title.rs:241`). Recorded as a gap.
- Splitting crates.
- The herdr-core bug where a one-word OSC 7501 `msg` value drops the whole report. Recorded in `design.md` "Upstream notes" for an upstream report.
