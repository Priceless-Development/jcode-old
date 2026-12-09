## 1. Baseline
- [ ] 1.1 Review `git diff crates/jcode-tui/src/tui/herdr.rs`, then commit that file alone, leaving `config.toml`, `.gitignore` and scratch files. Verify: `justrust test -p jcode-tui --lib herdr` = 15 passed; `git show --stat HEAD` lists one file.

## 2. Resolver
- [ ] 2.1 Add `resolve_session_name` in `jcode-base` (`session.rs` or `process_title.rs`); numeric parsed segment returns none. Verify: `justrust test -p jcode-base session_name` covers short-name-wins, id-parse, numeric legacy, no name.
- [ ] 2.2 Route `Session::display_name`, `process_title::session_name` and `tui_state.rs` `session_display_name` through it. Verify: new test asserting local and remote give the same name for one session; existing `process_title` and `terminal_title` tests pass.

## 3. herdr label
Depends on 2.
- [x] 3.1 Probe: `herdr pane report-agent --help` shows `--message`; run it in a scratch herdr pane to learn whether it shows as a label. Record the result in `design.md`. If no flag fits, use `herdr pane rename`. Verify: recorded command and observed pane readback.
- [x] 3.2 Extend `StateReport` with the display label (cell-width truncation); the label is sent via `pane rename` (+ `tab rename` for single-pane tabs) because `report-agent` has no label flag (see design.md probe results), plus usage-error fallback that drops the label and keeps session id. Verify: fake-herdr tests for label present, label dropped after usage error, session id retained.
- [x] 3.3 Call `herdr::sync` on rename, title change and late remote session id, not only turn transitions (`terminal_title.rs`). Verify: test where an idle rename emits one report with the new label.

## 4. herdr-app
- [ ] 4.1 Probe from a real herdr-app terminal: `env | grep -E 'HERDR|HC_'`, `herdr-app status`. Write the findings and the go/no-go into `design.md`. Verify: the file records observed variables and date. Requires an open herdr-app window; if unavailable, mark blocked and continue 5.
- [ ] 4.2 If go: add detection plus `herdr-app do pane.rename` projection with timeout and ignore-failures. Verify: fake `herdr-app` on `PATH` tests for success, timeout, absence. If no-go: skip and mark cancelled with the reason.

## 5. id.rs edges
- [ ] 5.1 Add tests for `select_available_session_name` all-used wrap and concurrent-cursor fallback. Verify: `justrust test -p jcode-core id`.

## 6. Acceptance
- [ ] 6.1 `justrust check -p jcode`, then `justrust test -p jcode-core -p jcode-base -p jcode-tui` filtered to session, process_title, herdr, terminal_title, id. All pass.
- [ ] 6.2 `selfdev build-reload`; in a real herdr pane confirm the label shows and updates on `/rename`. Verify by `herdr pane get` readback.
- [ ] 6.3 `openspec validate improve-session-name-projection --strict` passes; commit with the configured Git identity and push to the current branch.
