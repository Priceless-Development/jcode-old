## ADDED Requirements
### Requirement: Host-aware viewer
After a successful `side_panel` or `panel` action that writes, loads or focuses a text page, the tool SHALL show that page in the user's terminal host when `[side_panel] external_viewer` is `auto` and the host is detected from the client terminal environment. Tern SHALL use `tern open --preview <page file>`. herdr SHALL use a split pane beside the pane named by the client's `HERDR_PANE_ID`. With no host, or `off`, nothing external SHALL open.

#### Scenario: Tern
- **WHEN** the client env says Tern and the model runs `panel` spawn with Markdown content
- **THEN** `tern open --preview <page file>` runs once and the TUI side panel also shows the page
#### Scenario: herdr first write
- **WHEN** the client env says herdr and a page `plan` is written the first time
- **THEN** one pane is split with `--pane $HERDR_PANE_ID --direction right --no-focus` and runs the viewer script on the page file
#### Scenario: herdr second write
- **WHEN** page `plan` is written again and its pane is alive
- **THEN** no new pane opens and the page file changes
#### Scenario: Closed pane
- **WHEN** page `plan` is written and `herdr pane get` reports its pane gone
- **THEN** a new pane opens
#### Scenario: Delete
- **WHEN** the model deletes page `plan` and its pane is alive
- **THEN** that pane is closed
#### Scenario: Off
- **WHEN** `external_viewer = "off"` and the host is Tern or herdr
- **THEN** no `tern` or `herdr` command runs
#### Scenario: PDF page in herdr
- **WHEN** the page format is PDF and the host is herdr
- **THEN** no pane opens, and the output says the PDF is available in the TUI panel
- **WHEN** the host CLI is missing or exits non-zero
- **THEN** the tool returns its normal success text plus one line naming the host and error, and the page is intact
### Requirement: Viewer is additive and non-fatal
The TUI side panel SHALL behave as before in every case. A viewer failure SHALL NOT change the tool's success or its page state, and SHALL add one line to the tool output.
#### Scenario: Host unreachable
- **WHEN** the host CLI is missing or exits non-zero
- **THEN** the tool returns its normal success text plus one line naming the host and error, and the page is intact
### Requirement: Hot-reloading bat viewer
The herdr viewer command SHALL show the page file with `bat` and SHALL redraw within 2 seconds of the file being rewritten, replaced atomically, or appended to. It SHALL fall back to a 1 second checksum poll when `inotifywait` is missing and to `cat` when `bat` is missing. It SHALL exit when its pane closes.
#### Scenario: Atomic replace
- **WHEN** the page file is replaced by write-to-temp then rename
- **THEN** the screen shows the new content
#### Scenario: Append
- **WHEN** text is appended to the file
- **THEN** the screen shows the appended text
#### Scenario: No inotifywait
- **WHEN** `inotifywait` is not on `PATH`
- **THEN** a change is shown within 2 seconds by polling
#### Scenario: Unrelated file in the same directory
- **WHEN** another file in the directory changes
- **THEN** no redraw happens
