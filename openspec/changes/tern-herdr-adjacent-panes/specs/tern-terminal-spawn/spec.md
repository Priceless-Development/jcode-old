## ADDED Requirements
### Requirement: Tern host detection
The terminal launcher SHALL detect a Tern host when the client terminal environment has `TERM_PROGRAM` equal to `tern`, `tern` resolves on `PATH`, and `tern ls` exits 0 within 2 seconds. Detection SHALL use the client environment snapshot when one exists, and the process environment otherwise. When `TERM_PROGRAM` is `tern`, stale `HERDR_*` variables SHALL NOT select herdr.
#### Scenario: Tern block
- **WHEN** the client env has `TERM_PROGRAM=tern` and a live Tern
- **THEN** `resume_terminal_candidates` returns `tern` before any desktop emulator
#### Scenario: Tern env, Tern not running
- **WHEN** `TERM_PROGRAM=tern` and `tern ls` fails
- **THEN** `tern` is not a candidate and the next candidate is tried
#### Scenario: Herdr inside Tern
- **WHEN** `TERM_PROGRAM=herdr`, `HERDR_ENV=1`, `HERDR_PANE_ID` is set, and a Tern daemon is live
- **THEN** the first candidate is `herdr`
#### Scenario: Stale herdr variables under Tern
- **WHEN** `TERM_PROGRAM=tern` and `HERDR_ENV=1` with `HERDR_PANE_ID` are also set
- **THEN** the first candidate is `tern`
### Requirement: Tern split spawn
For the `tern` candidate the launcher SHALL run `tern split <target> right --cwd <dir> -- <command...>`, where the command is the same argv the other adapters run and `<target>` is the calling block id when known, else `@focused`. It SHALL NOT take focus and SHALL NOT wrap the command in a shell.
#### Scenario: /btw in Tern
- **WHEN** the user runs `/btw why is the build slow` in a Tern block
- **THEN** a new block opens to the right running `jcode --resume <forked id>`, and no desktop emulator window opens
#### Scenario: Argument quoting
- **WHEN** the working directory is `/work/a b` and the session id contains a space
- **THEN** the fake `tern` records `--cwd /work/a b` and the session id as single arguments
#### Scenario: Tern split fails
- **WHEN** `tern split` exits non-zero
- **THEN** the launcher tries the next candidate, and if none succeed, `/btw` reports that no terminal opened and prints the manual `jcode --resume <id>` line
