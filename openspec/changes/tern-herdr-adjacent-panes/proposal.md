---
execution:
  version: 1
  depends_on: []
---
## Why
`/btw` and every other "open a session beside me" path (`/fork`-style spawns, review, autoreview, swarm windows) go through `spawn_in_new_terminal`. That path knows herdr, tmux, zellij and screen. It does not know Tern. In a Tern block it falls through to a desktop emulator window, not a block beside the session.
- `resume_terminal_candidates_with_client_env` (`crates/jcode-terminal-launch/src/lib.rs:390`) has no `tern` candidate. `TERM_PROGRAM` is already snapshotted to the server (`CLIENT_TERMINAL_ENV_VARS`, `lib.rs:116`), but `TERN_*` variables are not.
- `build_spawn_command` (`lib_spawn_command.rs:3`) has no `tern` arm. The herdr arm there is the model: split beside the calling pane, run the command.
- The `side_panel` and `panel` tools only write to jcode's own TUI side panel (`crates/jcode-base/src/side_panel.rs`). Page state is a file on disk (`PersistedSidePanelPage.file_path`) and the TUI hydrates it. Nothing opens the page in the host terminal, so in Tern or herdr the user must toggle `alt+m` inside the TUI to read it.
- `bat` has no watch mode. Upstream tracks it in open issue sharkdp/bat#3896 (2026-08-28) and open PR #3645 (`--watch`, not merged). A herdr pane running plain `bat FILE` would go stale after the first `write`.
## What Changes
1. **Tern spawn.** Add a host detection result for Tern (`TERM_PROGRAM=tern`, `tern` on `PATH`, daemon socket live). `resume_terminal_candidates` puts `tern` first when detected. `build_spawn_command` gets a `tern` arm: `tern split <block> right --cwd <dir> -- <command>`. This fixes `/btw` and all other callers of `spawn_in_new_terminal` in one place.
2. **Host-aware side panel viewer.** After a `side_panel` or `panel` action that changes or focuses a file-backed page, the tool also shows that page in the host terminal:
   - Tern: `tern open --preview <page file>`.
   - herdr: split a pane beside the calling pane and run a hot-reloading `bat` view of the page file. One viewer pane per session and page. `delete` closes it.
   - Neither: unchanged. The TUI side panel stays the only view.
   The TUI side panel keeps working in all cases. The external viewer is an addition, not a replacement.
3. **Hot reload for bat.** A small embedded POSIX `sh` script redraws `bat` when the file changes. It uses `inotifywait` (watching the parent directory, so atomic replace is caught) and falls back to a 1 s `cksum` poll. This is the answer to "can bat hot reload": not natively, so wrap it. Research is in `design.md`.
4. **Client-env plumbing.** Add `TERN_PANE`, `TERN_PANE_SOCKET` and `TERN_WINDOW_KEY` to `CLIENT_TERMINAL_ENV_VARS`. Expose the task-local client env to tools so the side-panel tool targets the user's terminal, not the server's stale one.
5. **Config.** `[side_panel] external_viewer = "auto" | "off"`, default `auto`.
## Capabilities
### New Capabilities
- `tern-terminal-spawn`: Tern detection and split-beside spawn for every session launched through `spawn_in_new_terminal`, including `/btw`.
- `side-panel-external-viewer`: host-aware mirror of side panel pages into Tern or herdr, with a hot-reloading bat viewer.
## Impact
- `crates/jcode-terminal-launch/src/lib.rs`, `lib_spawn_command.rs`: detection, candidate order, `tern` arm, env allowlist.
- `crates/jcode-base/src/hooks.rs`: read accessor for the client terminal env.
- `crates/jcode-app-core/src/tool/side_panel.rs` (and `panel.rs`, which delegates to it): call the viewer after a successful action.
- New module for the viewer in `crates/jcode-app-core/src/` (host detection reuse, tern/herdr commands, embedded script).
- `crates/jcode-config-types/src/lib.rs`: one config field.
- New doc `docs/TERMINAL_HOSTS.md`. `docs/HERDR.md` is not touched, because change `surface-agent-status` edits it (task 6.4 there).
## Non-scope
- No change to the TUI side panel rendering or its toggle.
- No change to `surface-agent-status`. No dependency on it.
- No new dependency crate. No Rust `notify` watcher.
- No bat patch upstream. The upstream issue is noted only.
- No markdown rendering in herdr panes. `bat` shows syntax-highlighted source.
- No PDF viewing in herdr panes. PDF pages fall back to the TUI panel there.
- No spawning of Tern or herdr from outside. If the host is not reachable, skip and report.
## Verified facts and unverified prerequisites
- Verified 2026-12-10: `tern` and `herdr` are at `~/.local/bin`, `bat 0.27.0` at `/usr/bin/bat`, `inotifywait` present, `watchexec`, `entr`, `viddy`, `glow` absent. Daemon socket `/run/user/$UID/tern/daemon.sock` exists. `tern ls` succeeds from this herdr pane.
- Verified: prototype `scratch/tern-herdr/watchview.sh` (inotifywait plus bat) redrew on atomic replace and on append.
- UNVERIFIED (this session runs in herdr, not Tern): that `TERM_PROGRAM=tern` and `TERN_PANE` reach `jcode` in a Tern block (carried from the `tern-handoff` skill), the format of `TERN_PANE`, and whether a `tern open` file block reloads when the file changes on disk. Tasks 1.1 and 4.1 probe these inside a real Tern block before the design commits to them.
