## Decisions
- New capability, not a modification of `jcode-herdr-session-binding`: that spec pins identity semantics; a label is separate metadata.
- Label degrades by dropping itself on usage error, mirroring the resume fallback in `herdr.rs` (`is_usage_error`, exit code 2).
- Coalescing stays "latest report wins"; rename adds a trigger, not a queue.

## Findings (2026-12-07, planning)
- herdr CLI: `pane report-agent` has `--message`, `--agent-session-id`; `pane rename <PANE_ID> [LABEL]...` exists. Semantics of `--message` unverified (task 3.1).
- herdr-app: separate desktop app; commands `pane.rename`, `terminal.open --name`, `agent.*` focus/select; no state-report command seen. Terminals run in `hc`; `HC_TERMINAL_SOCKET` is set in this shell. Env inherited by jcode inside the app is unverified (task 4.1).
- `openspec/` is untracked in this checkout (`git status` shows `?? openspec/`; only `changes/archive/` is ignored). Nothing under it is committed yet, so tracking this change in git needs a decision to add `openspec/` (default: do not commit it unprompted).

## Probe result: herdr label (task 3.1, 2026-12-08)
- Planning-time probe from a shell outside a herdr pane (`HERDR_PANE_ID` and `HERDR_TAB_ID` empty), so it used CLI help only. The readback below superseded it.
- Binary: `~/.local/bin/herdr`, version 0.9.5. Design below comes from CLI help only.
- Chosen label transport: `herdr pane report-agent --message <label>` sent with the existing state report, then `--seq`. `--message` is passed before `--seq`. A usage error (exit 2) drops the label and retries once, keeping state and session id.
- Chosen tab projection: resolve the owning tab id, then `herdr tab rename <tab> <label>` under the overwrite policy below. This runs only for our own pane. A failed rename is not cached, so it is retried (see "Retry").
- `herdr pane report-agent` also has `--title` and `--display-agent`. Not used: `--title` is not verified to show as a tab label, so it is left out of this change.
- Observed 2026-12-08 (read-only `herdr pane get wAN:p2Q`, a pane we do not own): envelope is `{"id","result":{"pane":{...,"tab_id":"wAN:t1A",...}},"type":"pane_info"}`. `tab_id` sits at `result.pane.tab_id`, matching the recursive lookup. No `tab rename` or `report-agent` was run against any pane we do not own.


## Probe result (2026-12-08, own scratch tab wAN:t1N, closed after)
- `herdr pane report-agent --source jcode-probe --agent jcode --state idle --message "otter notes" --seq 1 --agent-session-id <id> <pane> -- jcode --resume <id>` exits 0. `herdr pane get` afterwards shows `tokens.name` unchanged and no message field, so `--message` is accepted but is not a visible pane or tab label.
- `herdr pane get <pane>` returns `result.pane.tab_id`. `herdr tab rename <tab_id> Gate cron Neon wakes` exits 0 and `herdr tab list` then shows `label: "Gate cron Neon wakes"`. The tab rename is the projection that fixes numbered tabs.
- Probe ran from a shell outside a herdr pane (no `HERDR_PANE_ID`), against a tab created for the probe only. End-to-end check of a running jcode in a herdr pane is task 6.2.

## herdr-app probe, task 4.1 (2026-12-08)
- From a herdr-app terminal: `HC_SCOPE`, `HC_TERMINAL_ID=t2v`, `HC_TERMINAL_SOCKET=/run/user/1000/herdr-core/default.sock` are set. No `HERDR_ENV` or `HERDR_PANE_ID`, so the herdr projection is correctly a no-op in that terminal.
- `herdr-app status` works and reports the focused tab and pane. `herdr-app commands` lists `tab.rename`, `pane.rename`, `space.rename`.
- The same shell can run `herdr tab list` and `herdr tab rename` against the server, so the herdr CLI path already covers it.
- Decision: no-go for `herdr-app do pane.rename`. A herdr-app terminal has no `HERDR_ENV` or `HERDR_PANE_ID`, so jcode never calls the herdr CLI there and the tab rename does not cover it. The no-go stands because no verified mapping from `HC_TERMINAL_ID` to a tab id exists. Revisit only if a herdr-app-only user needs it.

## Acceptance run, task 6.2 (2026-12-08)
- Built `--profile selfdev` from this branch and ran it in a scratch herdr tab (created with label `e2e-scratch`) using an isolated `JCODE_HOME`, `TMPDIR` and socket. `herdr tab list` then showed the tab label `mushroom`, the session name, so the numbered-tab problem is fixed.
- Typing `/rename Otter notes` while idle changed the tab label to `Otter notes` with no turn transition.
- The scratch tab was closed afterwards. No existing tab was renamed.

## Review rework (2026-12-08)
### Tab overwrite policy (owner decision, review S3)
- `herdr tab get <tab>` is read first. Shape (probed on our own scratch tab, closed after): `{"id":"cli:tab:get","result":{"tab":{"agent_status","focused","label","number","pane_count","tab_id","workspace_id"},"type":"tab_info"}}`. The label is `result.tab.label`.
- The tab is renamed only when its current label is herdr's default numeric label (all digits) or equals the label this process applied last to that same tab. The last applied label is remembered with its tab id, so a label written to tab A is never treated as ours on tab B. A label set by hand or by another tool is never overwritten. A tab that already shows the wanted label is recorded as applied without a rename.
- If `tab get` fails or cannot be parsed, the rename is skipped and retried later. No config key is added: `[status] herdr_cli` stays the only switch.
- `release()` does not restore the previous tab label, so a tab keeps the last name jcode gave it after the session quits.
- Two jcode panes in one tab: each process only overwrites a numeric label or its own last label, so the first one to name the tab keeps it until it renames itself. The other pane never takes it over.

### Tab id source (review S8)
- The owning tab comes from `herdr pane get` first, because it follows `herdr pane move`: `result.pane.tab_id`, and when that object names a pane id it must be ours. A recursive search for `tab_id` is used only when `result.pane` is absent. `HERDR_TAB_ID` is fixed when the pane starts, so it is only the fallback when `pane get` fails or names no tab for this pane.

### Retry (review N6)
- A failed rename (or failed `tab get` / `pane get`) is not remembered, but reports are deduplicated, so the retry happens on the next state transition (the end of the current turn or the next one), not while idle.

### Label cell width (review S4, N4)
- Truncation counts display cells per grapheme cluster, ellipsis included, so a cut never splits an emoji sequence or a combining mark. Control and invisible format characters are dropped, and a name with no visible grapheme gives no label.

### Local/remote fallback for legacy ids (review S5, S9)
- One rule for both paths: resolved name, else the raw session id. The resolver still returns no name for a numeric legacy id, so callers show the id and never present the timestamp as a name. The herdr label differs on purpose: a legacy id with no name yields no label, so herdr keeps its default. The header `client:` row is cut by display cells and never wraps.
- `update_terminal_title` now uses the resolver. Remaining callers of `extract_session_name` that still show the numeric segment are follow-up, not part of this change.

### Follow-up (out of scope here)
- `turn_notify.rs`, `remote_notifications.rs`, `remote/reconnect.rs` and `session_picker/loading.rs` still call `extract_session_name` directly and can show the numeric segment of a legacy id. Route them through `resolve_session_name` in a separate change.

### Accepted limitations
- N2: a herdr older than 0.9.2 that accepts `--message` costs three spawns on the first report and sends that report without the label. The result is correct, the order is wasteful.
- N3: `--message` has no visible effect in herdr 0.9.5 (probe above). It is kept as a harmless projection of the label for herdr versions that render it. The tab rename is what is visible today.
- N5: after `/rename --clear` on a legacy id there is no label, so the tab keeps the last custom name. The rename cache is also not keyed to the tab, so a pane moved to another tab is not renamed again until the label changes.

## Acceptance run after review fixes (2026-12-08)
- Rebuilt `--profile selfdev` at the review-fix commit and ran it in two scratch herdr tabs it created and closed, with isolated home and socket.
- Tab labelled `77` became the session name. A tab labelled `hand-set-name` kept its label. An idle `/rename Otter notes` then moved the first tab to `Otter notes`.
