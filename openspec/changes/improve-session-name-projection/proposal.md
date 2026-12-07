## Why
Session names are derived in three places that disagree, and the name never reaches the terminal multiplexer pane.
- `Session::display_name` (`crates/jcode-base/src/session.rs:1057`) uses `short_name`, then the id-parsed name, then the raw id.
- The TUI remote path `session_display_name` (`crates/jcode-tui/src/tui/app/tui_state.rs:993`) uses only the id-parsed name.
- `process_title::session_name` (`crates/jcode-base/src/process_title.rs:16`) has its own fallback.
- `extract_session_name` (`crates/jcode-core/src/id.rs:305`) returns `1234567890` for legacy `session_<ts>_<rand>` ids, so a number is shown as the name.
- `herdr::sync` (`crates/jcode-tui/src/tui/herdr.rs`) reports state, resume argv and session id, but not the name. It also runs only on processing transitions (`terminal_title.rs:181-185`), so a rename while idle is not projected.
- `herdr-app` (desktop app, `~/.local/bin/herdr-app`, home `~/.config/herdr-app`) has no jcode integration. It exposes `pane.rename`, but whether a jcode inside it inherits `HERDR_ENV` is unverified.
Verified 2026-12-07: `justrust test -p jcode-tui --lib herdr` = 15 passed, including ~220 uncommitted test lines in `herdr.rs`.

## What Changes
- Commit the pending `herdr.rs` tests as the baseline.
- One resolver `resolve_session_name(id, short_name, custom_title)` in `jcode-base`; the three call sites use it. Numeric legacy ids resolve to no name.
- herdr reports carry a display label; re-reported when the name or title changes, not only on turn transitions. Unsupported-flag rejection degrades like the resume fallback.
- herdr-app: probe first, then project the label through `herdr-app do pane.rename` only if the probe shows a usable binding.
- Edge tests for name allocation in `id.rs`.

## Capabilities
### New Capabilities
- `session-name-projection`: single name resolution and its projection to herdr and herdr-app.
### Modified Capabilities
None. `jcode-herdr-session-binding` (identity as metadata) is unchanged; this change adds a label and must not alter ID, ownership, sequence or resume semantics.

## Impact
- Code: `crates/jcode-base/src/session.rs`, `process_title.rs`, `crates/jcode-core/src/id.rs`, `crates/jcode-tui/src/tui/herdr.rs`, `app/terminal_title.rs`, `app/tui_state.rs`, tests beside each.
- No config schema change, no new service, no data migration.

## Non-scope
- Splitting `jcode-tui` or reducing `jcode-base::config` rebuild fan-out (30s per edit). Suggestion only.
- Changing herdr itself, its protocol or resume behavior.
- Automatic resume, prompt delivery or any control authority from a name.
- Renaming sessions on disk or changing session id format.

## Open decision (default recorded)
herdr-app: whether to integrate at all depends on task 4.1. Default: if the probe shows no env/socket signal reachable from a jcode process, record the gap and ship herdr only.
