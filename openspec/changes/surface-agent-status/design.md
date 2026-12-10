## Context
See `proposal.md` "Why" for the defects. This section lists only the facts that shape the approach.
- Two Herdr products, two protocols. `herdr` 0.9.5 (TUI, `HERDR_ENV=1`, `HERDR_PANE_ID`) takes state through `herdr pane report-agent --state idle|working|blocked|unknown` (`scratch/herdr-plan/report-agent.help`, upstream `add-herdr-support.mdx:30,46`). Reported state is authoritative over screen detection (`agents.mdx:64-66`). herdr derives `done` as idle and not yet seen (`socket-api.mdx:421-422`). It is not reportable.
- herdr-app and herdr-core (`hc`) take status only from OSC 7501 (`hc` status doc). States `idle|working|done|blocked|error`, kinds `permission|question|auth`. A herdr-app terminal exports `HC_SCOPE`, `HC_TERMINAL_ID`, `HC_TERMINAL_SOCKET`, and no `HERDR_*` (OSC 7501 probe below, and `improve-session-name-projection/design.md` "herdr-app probe").
- Jcode already treats `HC_TERMINAL_ID` as a herdr-core signal for the clipboard (`crates/jcode-tui/src/tui/app/helpers.rs:457-466`).
- TUI sinks run from `App::sync_herdr_agent_state` (`crates/jcode-tui/src/tui/app/terminal_title.rs:240-270`). It is called each frame (`crates/jcode-tui/src/tui/app/run_shell.rs:576`), each remote tick (`crates/jcode-tui/src/tui/app/remote.rs:113`) and on permission events (`crates/jcode-tui/src/tui/app/remote/server_events.rs:3466-3474`). It returns early for a local (non-remote) client (`terminal_title.rs:241`).
- The herdr reporter is one background thread. It keeps only the latest pending report, drops an unchanged report, and ignores failures (`crates/jcode-tui/src/tui/herdr.rs:10-13,182-200`). The tab rename uses `StateReport.label` (`herdr.rs:268-302`).
- Server-side status: the safety hook calls `permission_status_event` (`src/cli/startup.rs:109-111`, `crates/jcode-app-core/src/server.rs:53-69`). It feeds `live_status::observe` and the JSON sink. `client_lifecycle.rs:743-760` forwards the bus `PermissionStatus` to the client as `PermissionWait` / `PermissionResolved`.
- While the client is disconnected, the reconnect loop draws with `crate::tui::ui::draw` (`crates/jcode-tui/src/tui/app/remote/reconnect.rs:649-654`), not the frame path. So no sink runs during an outage today.
- `[status]` config: `herdr_cli`, `osc7501` (default true), `json_hook`, `bell`, `osc777` (`crates/jcode-base/src/config.rs:566-592`). No key is added.

## OSC 7501 probe (2026-12-10, herdr-core, from `scratch/herdr-plan/osc7501-probe.md`)
- Separator is `:`. `state=<s>:app=jcode` gives a status record for `working`, `idle`, `done`, `error`, `blocked`. `;` separators give no status.
- `state=blocked:kind=permission:msg=probe approval:app=jcode` records `{app, kind: permission, state: blocked}`. `kind` is confirmed.
- Field order does not matter. Read back with `hc get --json` (`status` field) on 2026-12-10 15:52 by the coordinator:
  - `state=blocked:app=jcode:kind=permission` → `{app: jcode, kind: permission, state: blocked}`
  - `state=blocked:kind=permission:app=jcode` → same record
  - `state=working:app=jcode:msg=oops` → `status` null (suppressed)
  - `state=working:app=jcode:msg=two words` → `{app: jcode, state: working}`, `msg` not recorded
  - `state=error:app=jcode` → `{app: jcode, state: error}`
- `msg` never appears in the record. A one-word `msg` value (`msg=oops`, `msg=building`, `msg=disconnected`) suppresses the whole report. A value with a space does not. The cause is not known.
- `progress` is kept for `working` and `blocked` only. `title` never appears.
- Query `ESC ]7501;? ESC \` replies `states=idle,working,done,blocked,error:kinds=permission,question,auth`.
- The `herdr` 0.9.5 TUI binary has no OSC 7501 sequence strings (`]7501` or `7501;`). Its 8 raw `7501` matches are symbol-hash collisions (e.g. `17h307501029f5b5875E`). herdr-app (`~/.local/share/herdr-app/herdr-app`) has 74 raw `7501` matches, including 2 copies of the `]7501;?` query string. Upstream herdr docs name `herdr pane report-agent` as the integration path, so the herdr CLI is the herdr path. Whether a 7501 write changes herdr agent state is untested (task 7.2 plain-shell probe).
- Not confirmed: herdr-app UI reaction (only the core record was read), and the herdr TUI runtime reaction (the isolated pane test stalled).
- herdr TUI: a raw `report-agent --state blocked` from a pane with no registered agent left `agent_status` at `unknown`. Readback needs a real reporting agent that sends `--agent-session-id`.

## Goals / Non-Goals
**Goals:**
- One TUI function computes the agent status. Each sink only maps it.
- Each host gets a state it accepts and that is true.
- Every sink stays off the hot path and ignores its own failures.

**Non-Goals:**
- A state machine or debounce shared by all sinks. Only OSC 7501 gets the disconnect grace, because only herdr-app shows `error`.
- Server-originated `unknown` or `error`. The server knows its own state. Only the client can lose the connection.

## Decisions
### D1 Transport
- herdr TUI: keep `herdr pane report-agent` through `$HERDR_BIN_PATH`. Upstream calls the CLI the portable path (`add-herdr-support.mdx:99`).
- herdr-app and herdr-core: keep OSC 7501. It is the only status input `hc` documents.
- Rejected: a herdr socket client. It adds a protocol dependency for no new state, and the CLI already works.

### D2 One derivation
- `App::agent_status(&self) -> AgentStatus` in `terminal_title.rs` is pure: it reads app fields and returns a value. It performs no I/O. `AgentStatus { state: StatusSinkState, kind: Option<BlockKind>, message: Option<String> }`. `BlockKind` has one variant, `Permission`.
- `StatusSinkState` is app-core's enum (`status_sinks.rs:19-24`, re-exported at `server.rs:48`). It gets `Unknown` and `Error` (`as_str` `unknown`, `error`) and keeps `Clear`. The TUI-private `SinkState` and `to_sink_kind` (`terminal_title.rs:72-88,178-185`) are removed. jcode-tui already depends on jcode-app-core.
- Precedence, first match wins:
  1. Reconnect stopped: `Error`, message = reason.
  2. Disconnected: `Unknown`, message `reconnecting`.
  3. `permission_waiting`: `Blocked`, kind `Permission`, message = action when known.
  4. `is_processing()`: `Working`.
  5. Queued rate-limit auto-retry (`rate_limit_reset.is_some()` and the pending message has `auto_retry`, same predicate as `server_events.rs:832`): `Working`, message `rate limited, retry in Ns`. N is fixed when the retry is queued, so the message does not change each second and does not cause a report each second.
  6. Else `Idle`. When other swarm members of this session have status `running`, message `1 worker running` or `N workers running`.
- Connection state is a new `App` field set by `handle_disconnect`, cleared on a successful connect, and set to stopped on the protocol-error path (`remote.rs:1137-1150`). It holds the disconnect `Instant` for the OSC grace. `RemoteRunState.disconnect_start` stays as is; it is not visible to `App` methods.
- `handle_disconnect` also clears `permission_waiting`. A wait still pending after reconnect must be sent again by the server. Replay of a pending wait on reconnect is not verified (`gaps.md` (b)), so a lost wait shows `working` or `idle`, never a stale `blocked`.
- Sinks must run while disconnected. `handle_disconnect` calls `sync_herdr_agent_state` once, and the disconnected redraw tick in `reconnect.rs` (the `redraw.tick()` arms) calls it too, so the OSC grace can expire. The call is cheap when nothing changes (`terminal_title.rs:237-239`).
- Server side: one function `status_for_event(&ServerEvent) -> Option<StatusSinkState>` in `status_sinks.rs` replaces `state_for_permission_event`. `live_status.rs:161-168` calls it and maps `Blocked` to phase `blocked` and `Working` to phase `streaming`. Rejected: moving the server mapping into the TUI. The server has no TUI state, and the JSON hook must work headless.

### D3 Per-sink mapping
| AgentStatus | herdr CLI `--state` | herdr CLI `--message` | OSC 7501 payload |
|---|---|---|---|
| Idle | idle | session label, or worker hint | `state=idle:app=jcode` |
| Working | working | session label | `state=working:app=jcode` |
| Working, rate-limit retry | working | `rate limited, retry in Ns` | `state=working:app=jcode` |
| Blocked, permission | blocked | permission action, else session label | `state=blocked:app=jcode:kind=permission` |
| Unknown (disconnected) | unknown | `reconnecting` | nothing for the first 5 s, then `state=error:app=jcode` |
| Error (reconnect stopped) | unknown | reason | `state=error:app=jcode` |
- Jcode never emits `done` on either sink. herdr derives it. Whether herdr-core derives `done` from `idle` is not verified, but `idle` is the true state, so jcode reports `idle`.
- `msg` is never in any OSC payload. The probe shows herdr-core never records `msg`, and a one-word `msg` value suppresses the whole report. So jcode MUST NOT emit it. The suppression is an upstream herdr-core bug, recorded under "Upstream notes". Revisit only if a later herdr-core records `msg`.
- No `progress`. No `question` or `auth` kind: jcode has no question tool, and OAuth blocking is not verified.
- BEL and OSC 777 keep their behavior: idle and blocked only. Unknown and Error write neither.
- TUI JSON hook: emits `state.as_str()`, so it may now emit `unknown` and `error`. The server-owned guard for `blocked` stays (`terminal_title.rs:133-138`).
- The 5 s grace is a constant, not a config key. A reconnect inside the grace writes nothing to OSC 7501 when the restored payload equals the last one written. That keeps herdr-app from flashing `error` on a server reload.

### D4 OSC 7501 gate
- Written when `HC_TERMINAL_ID` is non-empty and `[status] osc7501` is true and stdout is a TTY.
- `HERDR_ENV=1` alone no longer writes OSC 7501. The herdr 0.9.5 TUI binary has no OSC 7501 sequence strings (`]7501` or `7501;`), so no string evidence shows a consumer there. A parser could match the number as an integer and leave no string. Its 8 raw `7501` matches are symbol-hash collisions. The herdr TUI gets its state from the CLI (D1).
- Rejected: keeping `HERDR_ENV` in the gate. It writes bytes no host reads.
- Payload grammar: `state=<s>:app=jcode[:kind=<k>]`, colon separator, `kind` only for a permission block. The order `app` then `kind` is confirmed. `kind` before `app` records the same status (OSC 7501 probe above).
- The writer dedupes on the full payload, not on the state, so `kind` changes are written.

### D5 Messages
- `StateReport` gets a `message` field separate from `label`. `--message` sends `message`, else `label`. The tab rename keeps using `label` only, so a blocked action never renames the tab. Dedup in `submit` compares `message` too.
- Message text uses `label_for_herdr` (control characters dropped, whitespace collapsed, cut to 40 display cells by `truncate_to_cells`, `herdr.rs:414-434`).
- `--message` is not visible in herdr 0.9.5 (probe 2026-12-08). Visible text through `herdr pane report-metadata --state-label <state>=<text>` (`socket-api.mdx:727-753`) is probe-gated: task 5.2 probes it in a scratch pane and records go or no-go below. No code for it before a go.

### D6 Protocol
- `PermissionWait` gets `action: Option<String>` with `#[serde(default, skip_serializing_if = "Option::is_none")]`. Bus `PermissionStatus` gets the same field. `report_permission_status` passes `request.action` on wait and `None` on resolve. The status hook type `fn(&str, &str, bool)` (`safety.rs:18`) gains `Option<&str>`.
- An old client ignores the unknown field. An old server sends no field, and the client then shows the session label.

### D7 Swarm and background work
- After a turn ends while workers run, the state stays `idle`. herdr shows other agents idle with background jobs the same way. Jcode never reports `working` for work it is not doing.
- The hint counts `remote_swarm_members` (`server_events.rs:2418`) whose `status` is `running`, excluding this session. It appears only in idle.

### D8 Docs
- `docs/HERDR.md` "OSC 7501 status sequences" and `[status]` sections are rewritten to the two-host table in D3 and the gate in D4.
- Removed: "The Herdr 0.9.5 binary contains an OSC 7501 parser" and "Agent-pane behavior and the accepted state set grammar are unconfirmed" (`docs/HERDR.md:23`), and "Written only inside a Herdr pane (`HERDR_ENV=1`)" (`docs/HERDR.md:33`). The probe found no OSC 7501 sequence strings (`]7501` or `7501;`) in herdr 0.9.5. Its 8 raw `7501` matches are symbol-hash collisions. The grammar is confirmed on herdr-core.
- `config.rs:569` doc comment for `osc7501` is updated to name the new gate.

## Risks / Trade-offs
- [herdr `unknown` is undocumented on report (`upstream.md` gaps)] → Acceptance 7.2 reads it back with `herdr pane get` and `herdr agent get`. If herdr rejects or ignores it, report `idle` with message `reconnecting` instead and record that in this file.
- [A raw `report-agent --state blocked` with no registered agent left `agent_status` at `unknown` in the probe] → Acceptance runs a real jcode build as the reporting agent, with `--agent-session-id`, and reads back. It does not use raw `report-agent` calls as evidence.
- [Users with only `HERDR_ENV=1` stop getting OSC 7501 bytes] → No host reads them. BEL and OSC 777 are unchanged.
- [herdr may read OSC 7501 from a plain shell, which the gate would hide] → Only if the task 7.2 plain-shell probe changes `agent_status`. Then keep D4 for this change and open a follow-up change that re-admits `HERDR_ENV` to the gate. Not this change.
- [Blocked action is visible nowhere today: `--message` is hidden in herdr 0.9.5, and OSC `msg` is dropped] → Task 5.2 probes `report-metadata --state-label`. The protocol field is still useful for the JSON hook later and is cheap.
- [Error after a protocol error lasts only until the process quits. herdr releases the pane, and `hc` clears status when the shell returns] → Accepted. The disconnect grace path is the durable `error` and is what acceptance checks.
- [A swarm member list can be stale after reconnect] → The hint is display only and never changes the state.
- [OSC payload dedupe across a reconnect may skip a write that herdr-app needs after its own restart] → herdr-app restart also restarts the terminal program state. Accepted.
- [Removing the TUI `SinkState` touches tests that build it] → Task 1.1 writes a golden table of today's outputs first. Task 1.2 must keep it green.

## Migration Plan
- No data migration. The protocol field is optional both ways.
- Rollback: revert the change's commits. Old clients and servers stay compatible in both directions.

## Open Questions
- Does herdr-core derive `done` from a reported `idle`? It does not change what jcode sends.

## Gaps recorded (not in scope)
- Local (non-remote) runtime reports nothing (`terminal_title.rs:241`).
- Inline picker or modal waits are not reported as blocked (`gaps.md` (a)).
- OAuth or login waits are not reported as blocked.

## Upstream notes (non-scope)
- herdr-core bug: an OSC 7501 report whose `msg` value is one token with no space (`msg=oops`, `msg=oops-two`) is dropped completely. A value with a space is accepted but `msg` is not recorded. Deterministic over 4 repeats (`osc7501-probe.md`). Report upstream. Jcode avoids it by not sending `msg`.

## Probe result: herdr visible state label (task 5.2)
Not yet run.
