## ADDED Requirements

### Requirement: Single agent status derivation
The TUI SHALL compute its agent status in one pure function that returns a state, an optional block kind and an optional message. The herdr CLI report, the OSC 7501 sequence, BEL, OSC 777 and the TUI JSON hook SHALL all map from that one value. The state type SHALL be the app-core status state shared with the server sinks. Server-side event mapping SHALL be one function used by both the JSON sink and the live status projection.

#### Scenario: Sinks agree
- **WHEN** the TUI app state is any combination of processing, permission wait, rate-limit retry and connection state
- **THEN** the herdr CLI state and the OSC 7501 state both derive from the same `agent_status()` value

#### Scenario: Refactor keeps current outputs
- **WHEN** the derivation is introduced before any behavior change
- **THEN** a table test over idle, working and blocked inputs gives the same herdr arguments, OSC bytes, BEL, OSC 777 and JSON lines as before

#### Scenario: Server mapping shared
- **WHEN** the server observes a permission wait or resolution
- **THEN** the JSON sink and the live status phase come from one shared event-to-state function

### Requirement: herdr CLI state mapping
Inside a herdr pane, Jcode SHALL report through `herdr pane report-agent` the state `idle`, `working`, `blocked` or `unknown` that matches its agent status. Disconnected and reconnect-stopped statuses SHALL both report `unknown`. Session id, ownership, sequence and resume behavior SHALL stay unchanged.

#### Scenario: Turn states
- **WHEN** the status is idle, working or blocked
- **THEN** the report has `--state idle`, `--state working` or `--state blocked`

#### Scenario: Not connected
- **WHEN** the status is disconnected or reconnect stopped
- **THEN** the report has `--state unknown` and the same session id and resume command as before

### Requirement: Jcode never reports done
Jcode SHALL NOT emit the state `done` on the herdr CLI or in OSC 7501. Both hosts derive `done` themselves.

#### Scenario: Turn ends
- **WHEN** a turn ends and the status becomes idle
- **THEN** the herdr CLI reports `idle` and OSC 7501 writes `state=idle`, and no sink writes `done`

### Requirement: Disconnect reports unknown and recovers
When the remote connection is lost, Jcode SHALL clear any pending permission wait and report the disconnected status. Sinks SHALL keep running while disconnected. When the connection is restored, Jcode SHALL report the real status again.

#### Scenario: Disconnect while working
- **WHEN** the connection drops during a turn
- **THEN** the herdr CLI reports `unknown` and BEL and OSC 777 write nothing

#### Scenario: Disconnect during a permission wait
- **WHEN** the connection drops while a permission wait is shown
- **THEN** the blocked state is cleared, and after reconnect the state is not `blocked` unless the server sends a new permission wait

#### Scenario: Reconnect
- **WHEN** the connection is restored
- **THEN** the next report carries the real state, for example `idle`

#### Scenario: OSC grace
- **WHEN** the connection drops in a herdr-app terminal
- **THEN** OSC 7501 writes nothing for 5 seconds, then writes `state=error:app=jcode` if still disconnected
- **AND** a reconnect inside 5 seconds writes nothing when the restored payload equals the last one written

### Requirement: Reconnect stopped reports error
When Jcode stops reconnecting, for example after a remote protocol error, it SHALL report `unknown` to the herdr CLI and `error` in OSC 7501 before it quits, with no grace delay.

#### Scenario: Protocol error
- **WHEN** a remote protocol error stops the reconnect loop
- **THEN** the herdr CLI reports `unknown` with the reason as message, and OSC 7501 writes `state=error:app=jcode`

### Requirement: Rate-limit retry is not idle
While an automatic retry is queued after a rate limit, Jcode SHALL report `working` with the message `rate limited, retry in Ns`, where N is fixed when the retry is queued. It SHALL NOT report `idle` during that wait.

#### Scenario: Retry queued
- **WHEN** a rate limit queues an automatic retry
- **THEN** the herdr CLI reports `--state working --message "rate limited, retry in Ns"` and OSC 7501 writes `state=working:app=jcode`

#### Scenario: Retries exhausted
- **WHEN** the retry budget is used up and no retry is queued
- **THEN** the status is idle

### Requirement: Blocked carries the permission action
A permission wait SHALL carry the requested action from the safety request to the client in an optional protocol field that older peers ignore. While blocked, the herdr CLI message SHALL be that action, cleaned and cut by display cells, and OSC 7501 SHALL include `kind=permission`. The tab label SHALL NOT change.

#### Scenario: Action known
- **WHEN** a permission wait with action `push` arrives
- **THEN** the herdr CLI reports `--state blocked --message push` and OSC 7501 writes `state=blocked:app=jcode:kind=permission`
- **AND** the herdr tab label is not renamed to `push`

#### Scenario: Old server
- **WHEN** a permission wait arrives without an action
- **THEN** the herdr CLI reports `blocked` with the session label as message

#### Scenario: Wire compatibility
- **WHEN** a `permission_wait` event without `action` is decoded, or one with `action` is decoded by a peer that does not know the field
- **THEN** decoding succeeds, and an event with no action serializes without the field

### Requirement: Swarm work keeps idle with a hint
When a turn has ended and other swarm members of the session are running, Jcode SHALL report `idle` with the message `N workers running` (`1 worker running` for one). It SHALL NOT report `working` for work it is not doing.

#### Scenario: Workers running after turn end
- **WHEN** a turn ends and two other swarm members have status `running`
- **THEN** the herdr CLI reports `--state idle --message "2 workers running"`

#### Scenario: No workers running
- **WHEN** a turn ends and no other swarm member is running
- **THEN** the herdr CLI message is the session label

### Requirement: OSC 7501 gate includes herdr-app
Jcode SHALL write OSC 7501 only when `HC_TERMINAL_ID` is non-empty, `[status] osc7501` is true, and stdout is a TTY. `HERDR_ENV=1` alone SHALL NOT enable it, because herdr takes agent state from `herdr pane report-agent`. Otherwise Jcode SHALL write no OSC 7501 bytes.

#### Scenario: herdr-app terminal
- **WHEN** `HC_TERMINAL_ID` is set, `HERDR_ENV` is unset and `[status] osc7501` is true
- **THEN** OSC 7501 is written on each status change

#### Scenario: herdr TUI pane only
- **WHEN** `HERDR_ENV=1` is set and `HC_TERMINAL_ID` is unset
- **THEN** no OSC 7501 bytes are written, and the herdr CLI report still runs

#### Scenario: Plain terminal
- **WHEN** `HC_TERMINAL_ID` is unset or empty
- **THEN** no OSC 7501 bytes are written

#### Scenario: Config off
- **WHEN** `[status] osc7501` is false
- **THEN** no OSC 7501 bytes are written inside herdr-app

### Requirement: OSC 7501 payload grammar
The OSC 7501 payload SHALL be `state=<state>:app=jcode`, followed by `:kind=permission` only when blocked on a permission, with `:` as the only separator. The state SHALL be one of `idle`, `working`, `blocked`, `error`. The payload SHALL NOT contain `msg`, `progress` or `title`. A change in any part of the payload SHALL be written once.

#### Scenario: Exact bytes
- **WHEN** the status is blocked on a permission
- **THEN** the bytes are `ESC ]7501;state=blocked:app=jcode:kind=permission ESC \`

#### Scenario: Payload never contains msg
- **WHEN** any status is written, including blocked with an action, rate limited, reconnecting and reconnect stopped
- **THEN** the payload has no `msg` field

#### Scenario: No other unconfirmed fields
- **WHEN** any status is written
- **THEN** the payload has no `progress` or `title` field

#### Scenario: Deduplicated by payload
- **WHEN** the same payload would be written twice in a row
- **THEN** it is written once

### Requirement: Sink failure never blocks the TUI
A failing, slow or missing status sink SHALL NOT block, slow or break the TUI. Herdr CLI reports SHALL stay on the background reporter with its timeout and latest-wins queue. Terminal write errors SHALL be ignored.

#### Scenario: herdr command fails
- **WHEN** the herdr binary exits non-zero or times out on a report
- **THEN** the TUI keeps running and the next status change is reported again

#### Scenario: Status bursts
- **WHEN** many status changes happen before the reporter runs
- **THEN** only the latest pending report is sent
