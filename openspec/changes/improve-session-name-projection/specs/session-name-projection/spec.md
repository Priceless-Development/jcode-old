## ADDED Requirements

### Requirement: Single session name resolution
Jcode SHALL derive a session's display name from one shared resolver with the precedence short name, then name parsed from the id, then none. The local and remote TUI paths, the terminal title and the process title SHALL use it. A purely numeric parsed segment SHALL NOT be treated as a name.

#### Scenario: Local and remote agree
- **WHEN** the same session is shown through the local path and the remote path
- **THEN** both yield the same display name

#### Scenario: Legacy numeric id
- **WHEN** the id is `session_1234567890_9876543210` and no short name is set
- **THEN** the resolver returns no name and callers fall back to the id without presenting the timestamp as a name
- **AND** the local and remote paths both show the id, and the `client:` header row is cut to the terminal width by display cells
- **AND** no herdr label is sent for it unless the session has a rename title

#### Scenario: Short name wins
- **WHEN** a short name is set and the id embeds a different name
- **THEN** the short name is used

### Requirement: Name projected to herdr
Inside a herdr pane, Jcode SHALL include the session display label in its agent report, truncated to fit by Unicode display cells, counted per grapheme cluster with the ellipsis included, and control or invisible characters SHALL be dropped. A name with no visible character SHALL give no label. Name projection SHALL NOT change the reported session id, ownership, sequence or resume command.

#### Scenario: Label reaches the pane
- **WHEN** a turn changes state in a herdr pane for a named session
- **THEN** the report contains the label and the unchanged session id

#### Scenario: Herdr rejects the label argument
- **WHEN** herdr exits with a usage error on a report carrying the label
- **THEN** Jcode retries once without the label, retaining state and session id
- **AND** other failures keep existing retry behavior

#### Scenario: Outside herdr
- **WHEN** `HERDR_ENV` is not `1` or required variables are missing
- **THEN** no herdr command is run

#### Scenario: Tab label follows the session name
- **WHEN** a labelled report is sent from a herdr pane
- **THEN** Jcode resolves the owning tab (`herdr pane get`, else `HERDR_TAB_ID` when `pane get` fails) and reads its current label with `herdr tab get`
- **AND** Jcode renames the tab with `herdr tab rename` only when that label is herdr's default numeric label (all digits) or the label Jcode last applied
- **AND** the tab is renamed again only when the label changes, and keeps working after herdr rejected the pane `--message` label

#### Scenario: Other labels are never overwritten
- **WHEN** the tab label was set by hand or by another tool
- **THEN** the tab is not renamed, and the pane report still carries the label

#### Scenario: Tab label unreadable
- **WHEN** `herdr tab get` fails or returns no label
- **THEN** the rename is skipped and the next report retries

#### Scenario: Failed tab rename retries
- **WHEN** `herdr tab rename` fails
- **THEN** the failure is ignored, the label is not remembered, and the next report sent after a state transition retries the rename

### Requirement: Name changes are re-projected
A session rename, a title change, or late availability of the remote session id SHALL trigger a herdr report within the existing coalescing rules, even when no turn transition occurs.

#### Scenario: Rename while idle
- **WHEN** the session is idle and the user renames it
- **THEN** a report with the new label is sent and only the latest pending report is retained

### Requirement: herdr-app projection is probe-gated
Jcode SHALL integrate with herdr-app only through a mechanism verified in a real herdr-app terminal. Failures and timeouts SHALL be ignored, and the integration SHALL be a no-op when the mechanism is absent.

#### Scenario: Probe finds no signal
- **WHEN** a jcode process in a herdr-app terminal has no env or socket signal for the app
- **THEN** no herdr-app code is added and the gap is recorded in `design.md`

#### Scenario: Probe finds a signal
- **WHEN** a signal exists
- **THEN** the label is applied via the app's pane rename command with a short timeout, and a fake `herdr-app` on `PATH` test covers success, timeout and absence

### Requirement: Name allocation edge behavior
Name allocation SHALL return a name when every portable name is in use, and SHALL return a name under concurrent cursor advancement.

#### Scenario: All names used
- **WHEN** the used set contains every session name
- **THEN** allocation wraps and returns a valid name

#### Scenario: Concurrent cursor advancement
- **WHEN** the shared cursor advances between candidate checks
- **THEN** allocation still returns a name without panicking
