## Decisions
- New capability, not a modification of `jcode-herdr-session-binding`: that spec pins identity semantics; a label is separate metadata.
- Label degrades by dropping itself on usage error, mirroring the resume fallback in `herdr.rs` (`is_usage_error`, exit code 2).
- Coalescing stays "latest report wins"; rename adds a trigger, not a queue.

## Findings (2026-12-07, planning)
- herdr CLI: `pane report-agent` has `--message`, `--agent-session-id`; `pane rename <PANE_ID> [LABEL]...` exists. Semantics of `--message` unverified (task 3.1).
- herdr-app: separate desktop app; commands `pane.rename`, `terminal.open --name`, `agent.*` focus/select; no state-report command seen. Terminals run in `hc`; `HC_TERMINAL_SOCKET` is set in this shell. Env inherited by jcode inside the app is unverified (task 4.1).
- `openspec/` is untracked in this checkout (`git status` shows `?? openspec/`; only `changes/archive/` is ignored). Nothing under it is committed yet, so tracking this change in git needs a decision to add `openspec/` (default: do not commit it unprompted).
