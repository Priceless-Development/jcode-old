## Decisions
- New capability, not a modification of `jcode-herdr-session-binding`: that spec pins identity semantics; a label is separate metadata.
- Label degrades by dropping itself on usage error, mirroring the resume fallback in `herdr.rs` (`is_usage_error`, exit code 2).
- Coalescing stays "latest report wins"; rename adds a trigger, not a queue.

## Findings (2026-12-07, planning)
- herdr CLI: `pane report-agent` has `--message`, `--agent-session-id`; `pane rename <PANE_ID> [LABEL]...` exists. Semantics of `--message` unverified (task 3.1).
- herdr-app: separate desktop app; commands `pane.rename`, `terminal.open --name`, `agent.*` focus/select; no state-report command seen. Terminals run in `hc`; `HC_TERMINAL_SOCKET` is set in this shell. Env inherited by jcode inside the app is unverified (task 4.1).
- `openspec/` is untracked in this checkout (`git status` shows `?? openspec/`; only `changes/archive/` is ignored). Nothing under it is committed yet, so tracking this change in git needs a decision to add `openspec/` (default: do not commit it unprompted).

## Probe result: herdr label (task 3.1, 2026-12-08)
- Status: BLOCKED for live readback. `HERDR_PANE_ID` and `HERDR_TAB_ID` are empty, so this shell is not inside a herdr pane. No live herdr state was mutated.
- Binary: `~/.local/bin/herdr`, version 0.9.5. Design below comes from CLI help only.
- Chosen label transport: `herdr pane report-agent --message <label>` sent with the existing state report, then `--seq`. `--message` is passed before `--seq`. A usage error (exit 2) drops the label and retries once, keeping state and session id.
- Chosen tab projection: `herdr pane get <pane>` resolves the owning tab id from JSON (searched recursively for `tab_id`), then `herdr tab rename <tab> <label>`. This runs only for our own pane. A failed rename is not cached, so it retries on the next report.
- `herdr pane report-agent` also has `--title` and `--display-agent`. Not used: `--title` is not verified to show as a tab label, so it is left out of this change.
- Readback still needed (task 6.2): run inside a real herdr pane, confirm the tab label shows and updates on `/rename`, using `herdr pane get` readback.
- Observed 2026-12-08 (read-only `herdr pane get wAN:p2Q`, a pane we do not own): envelope is `{"id","result":{"pane":{...,"tab_id":"wAN:t1A",...}},"type":"pane_info"}`. `tab_id` sits at `result.pane.tab_id`, matching the recursive lookup. No `tab rename` or `report-agent` was run against any pane we do not own.
- Still blocked: the write-side readback (label visible on the tab, updates on `/rename`) needs our own herdr pane. Not inside one, so it stays open under 6.2.


## Probe result (2026-12-08, own scratch tab wAN:t1N, closed after)
- `herdr pane report-agent --source jcode-probe --agent jcode --state idle --message "otter notes" --seq 1 --agent-session-id <id> <pane> -- jcode --resume <id>` exits 0. `herdr pane get` afterwards shows `tokens.name` unchanged and no message field, so `--message` is accepted but is not a visible pane or tab label.
- `herdr pane get <pane>` returns `result.pane.tab_id`. `herdr tab rename <tab_id> Gate cron Neon wakes` exits 0 and `herdr tab list` then shows `label: "Gate cron Neon wakes"`. The tab rename is the projection that fixes numbered tabs.
- Probe ran from a shell outside a herdr pane (no `HERDR_PANE_ID`), against a tab created for the probe only. End-to-end check of a running jcode in a herdr pane is task 6.2.

## herdr-app probe, task 4.1 (2026-12-08)
- From a herdr-app terminal: `HC_SCOPE`, `HC_TERMINAL_ID=t2v`, `HC_TERMINAL_SOCKET=/run/user/1000/herdr-core/default.sock` are set. No `HERDR_ENV` or `HERDR_PANE_ID`, so the herdr projection is correctly a no-op in that terminal.
- `herdr-app status` works and reports the focused tab and pane. `herdr-app commands` lists `tab.rename`, `pane.rename`, `space.rename`.
- The same shell can run `herdr tab list` and `herdr tab rename` against the server, so the herdr CLI path already covers it.
- Decision: no-go for `herdr-app do pane.rename`. Reason: no jcode-visible mapping from `HC_TERMINAL_ID` to a tab id was verified, and the herdr CLI path reaches the same tabs. Revisit only if a herdr-app-only user needs it.

## Acceptance run, task 6.2 (2026-12-08)
- Built `--profile selfdev` from this branch and ran it in a scratch herdr tab (created with label `e2e-scratch`) using an isolated `JCODE_HOME`, `TMPDIR` and socket. `herdr tab list` then showed the tab label `mushroom`, the session name, so the numbered-tab problem is fixed.
- Typing `/rename Otter notes` while idle changed the tab label to `Otter notes` with no turn transition.
- The scratch tab was closed afterwards. No existing tab was renamed.
