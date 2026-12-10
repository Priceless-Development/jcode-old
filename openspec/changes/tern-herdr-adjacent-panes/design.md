## Context
Two existing mechanisms matter. (1) Session spawn: `spawn_in_new_terminal` builds a candidate list from `JCODE_TERMINAL`, configured spawn hooks, then detected hosts, and tries each. The herdr adapter splits the calling pane and runs the command. (2) Side panel: pages are files; `hydrate_snapshot` reads `file_path` for `LinkedFile` and managed pages; the `SidePanelUpdated` bus event refreshes the TUI.
`/btw` is `fork_session_with_prompt_local` then `launch_forked_session_local` then `spawn_in_new_terminal` (`commands.rs:1212`, `commands_review.rs:752`). So a spawn fix needs no change in `/btw` itself.
## Decisions
### D1 Detection order and nesting
Innermost host wins. `TERM_PROGRAM` is set by the innermost host, so: `TERM_PROGRAM=tern` gives Tern, even when a stale `HERDR_*` is inherited. `TERM_PROGRAM=herdr` or the existing `HERDR_ENV` plus `HERDR_PANE_ID` check gives herdr. Herdr inside Tern therefore uses herdr; Tern inside herdr uses Tern. Tern also requires `tern` on `PATH` and a successful `tern ls` within 2 s. If the probe fails the candidate is skipped and the next candidate runs, which is the existing fallback loop.
### D2 Tern split target
`tern split @focused right --cwd DIR -- COMMAND...`. `@focused` is the block the user last typed in. If the probe in task 1.1 shows `TERN_PANE` names this session's block, use that id instead, because the server is shared and focus can move between the keystroke and the spawn. Direction is `right`, as for herdr. The split does not take focus (matches herdr `--focus` being explicit; Tern's default is no focus change). No `&& exit` wrapper: Tern closes a block whose program succeeds and keeps it on failure, which is the wanted behavior.
### D3 Side panel viewer is a mirror, not a replacement
The TUI panel and the persisted page state stay the source of truth. The viewer only reads the page file. Reason: the TUI panel works over SSH, in other terminals, and in the desktop client. Removing it would break those. Config `external_viewer = "off"` disables the mirror.
### D4 Tern viewer
`tern open --preview PATH`. It keeps focus, reuses the tab's preview block, and starts nothing if Tern is not running (we skip when the daemon probe fails; we never start Tern for the user). Whether a Tern file block reloads on disk change is unverified. If it does not, task 4.1 records the gap and the viewer calls `tern open --preview` again after each write (cheap; "a file already open is focused, not duplicated").
### D5 herdr viewer
`herdr pane split --pane $HERDR_PANE_ID --direction right --cwd DIR --no-focus` (pane id from the client env, not the server's), then `herdr pane run <new> <command>`. The command is `sh -c <embedded script> jcode-sidepanel-view FILE`. One pane per session and page id, tracked in server memory with a liveness check (`herdr pane get`). A later write to the same page changes only the file. `focus` on a page whose pane exists focuses that pane. `delete` closes it. A new page splits `down` from the previous viewer pane so viewers stack in one column. Pane ids are not persisted: after a server restart a viewer pane may be orphaned, and the next action opens a new one (known limit, no cleanup of orphans).
### D6 Hot reload for bat: wrap, do not wait
Findings (2026-12-10): bat 0.27.0 has no watch or follow flag. Upstream issue #3896 "Reload current file via keybinding and optional auto-reload" is open (2026-08-28). PR #3645 "feat: add --watch flag for live file reload" is open and unmerged. Alternatives considered:
- `less +F`: follows appended lines only, shows no bat styling, breaks on replace.
- `watchexec`, `entr`, `viddy`, `glow`: not installed. Adding a tool dependency for a viewer is worse than a 10-line script.
- Rust `notify` crate: not in `Cargo.lock`. New dependency for a mirror feature. Rejected.
- Script (chosen): `inotifywait -m -e close_write,moved_to` on the parent directory, filter by file name, then clear and redraw with `bat --paging=never --color=always --style=header,numbers`. The prototype redrew on atomic replace and on append. Fallback when `inotifywait` is missing: poll `cksum` every second. Fallback when `bat` is missing: `cat`.
Limits recorded, not fixed: a redraw jumps to the top of the file; Markdown is shown as highlighted source, not rendered; the script is POSIX sh, so no Windows. When upstream ships `--watch`, replace the script with it.
### D7 Where the tool gets the terminal identity
Tool code runs in the server. The server env is stale (issue #405 in `lib.rs:101`). The agent turn runs inside `with_client_terminal_env` (`client_processing.rs:414`), so a task-local holds the client env. Add a `pub fn client_terminal_env() -> Vec<(String,String)>` in `hooks.rs`. If a tool is ever run outside that scope, the list is empty and detection falls back to the process env, as `terminal_env_value` already does.
## Risks / Trade-offs
- Shared spawn path: the Tern arm also changes review, autoreview and swarm window spawns in Tern. This is the intended effect, and the tests cover candidate order only.
- `@focused` race (D2). Mitigated if `TERN_PANE` is usable.
- Mirror noise: every `write` on a streaming page would call `tern open`/split. The viewer acts on the first write, on `load`, and on `focus`. Later `write` and `append` only touch the file.
- Viewer failure must never fail the tool. Errors are logged and appended to the tool output as one line, the action result is unchanged.
## Migration Plan
No data migration. Rollback: revert the merge commit. Config default `auto` means existing herdr users get a new pane on first panel use; setting `external_viewer = "off"` restores old behavior without a rebuild.
## Open Questions (non-blocking, resolved by probe tasks)
- Does `TERN_PANE` name the calling block, and what is its format? (task 1.1)
- Does a Tern file block reload on disk change? (task 4.1)
## Probe results
(to be filled by tasks 1.1 and 4.1, dated)
