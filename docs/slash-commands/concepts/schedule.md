# Scheduling in jcode

This page explains how scheduling works. It does not list command syntax. Each claim links to the source line that shows it. Claims marked **Unconfirmed** have no source line that proves them yet.

## Meaning

Scheduling has two layers that share one queue.

1. **Agent wakeup.** An agent asks to run again later. The provider tool name `ScheduleWakeup` is mapped to the local `schedule` tool name. See [tool-types lib.rs:110](../../../crates/jcode-tool-types/src/lib.rs#L110) and [anthropic.rs:414](../../../crates/jcode-provider-core/src/anthropic.rs#L414). The same mapping is tested at [anthropic.rs:492](../../../crates/jcode-provider-core/src/anthropic.rs#L492).
2. **Ambient queue.** A persistent list of `ScheduledItem` records. Each item says what should run, when, and where the result goes. The queue file is `queue.json` under the ambient directory. See [paths.rs:21](../../../crates/jcode-app-core/src/ambient/paths.rs#L21).

The `schedule_ambient` tool and the `schedule` tool both add items to this queue. The ambient cycle also adds one item from its `next_schedule` field. See [manager.rs:54](../../../crates/jcode-app-core/src/ambient/manager.rs#L54) and [tool/ambient.rs:206](../../../crates/jcode-app-core/src/tool/ambient.rs#L206).

The adaptive interval calculator is a separate concern. It decides how often the ambient loop polls, based on rate limit headroom. It does not hold the queue. See [scheduler.rs:1](../../../crates/jcode-app-core/src/ambient/scheduler.rs#L1) and [scheduler.rs:188](../../../crates/jcode-app-core/src/ambient/scheduler.rs#L188).

## Types and states

### ScheduledItem

`ScheduledItem` is defined in the ambient module, not in `jcode-ambient-types`. See [ambient.rs:114](../../../crates/jcode-app-core/src/ambient.rs#L114).

| Field | Purpose | Source |
| --- | --- | --- |
| `id` | Unique ID, format `sched_` plus 32 hex digits | [ambient.rs:115](../../../crates/jcode-app-core/src/ambient.rs#L115), [manager.rs:81](../../../crates/jcode-app-core/src/ambient/manager.rs#L81) |
| `scheduled_for` | Due time, UTC | [ambient.rs:116](../../../crates/jcode-app-core/src/ambient.rs#L116) |
| `context` | Text the agent stored for itself | [ambient.rs:117](../../../crates/jcode-app-core/src/ambient.rs#L117) |
| `priority` | `Low`, `Normal` or `High` | [ambient.rs:118](../../../crates/jcode-app-core/src/ambient.rs#L118) |
| `target` | Where the task is delivered | [ambient.rs:120](../../../crates/jcode-app-core/src/ambient.rs#L120) |
| `created_by_session` | Session that created the item | [ambient.rs:121](../../../crates/jcode-app-core/src/ambient.rs#L121) |
| `created_at` | Creation time, UTC | [ambient.rs:122](../../../crates/jcode-app-core/src/ambient.rs#L122) |
| `working_dir`, `task_description`, `relevant_files`, `git_branch`, `additional_context` | Optional context shown when the task runs | [ambient.rs:124](../../../crates/jcode-app-core/src/ambient.rs#L124) to [ambient.rs:132](../../../crates/jcode-app-core/src/ambient.rs#L132) |

Priority levels are defined at [ambient.rs:87](../../../crates/jcode-app-core/src/ambient.rs#L87). `High` is at [ambient.rs:90](../../../crates/jcode-app-core/src/ambient.rs#L90).

### ScheduleTarget

The target decides who receives the task. See [ambient.rs:96](../../../crates/jcode-app-core/src/ambient.rs#L96).

- `Ambient` is the default variant, at [ambient.rs:99](../../../crates/jcode-app-core/src/ambient.rs#L99), marked `#[default]` at [ambient.rs:98](../../../crates/jcode-app-core/src/ambient.rs#L98). The cycle prompt lists every queued item, including these, at [prompt.rs:332](../../../crates/jcode-app-core/src/ambient/prompt.rs#L332). Nothing removes them automatically. The claim call the loop makes takes direct items only, at [runner.rs:648](../../../crates/jcode-app-core/src/ambient/runner.rs#L648). **Unconfirmed:** whether the agent cancels a handled item through the `schedule` tool. The prompt does not say to.
- `Session { session_id }` resumes a specific session, at [ambient.rs:101](../../../crates/jcode-app-core/src/ambient.rs#L101).
- `Spawn { parent_session_id }` creates one child session from the parent, at [ambient.rs:103](../../../crates/jcode-app-core/src/ambient.rs#L103).

`Session` and `Spawn` are "direct delivery" targets. See [ambient.rs:107](../../../crates/jcode-app-core/src/ambient.rs#L107).

### ScheduleRequest

A request is the input to the queue before an ID and timestamp are assigned. It holds `wake_in_minutes` or `wake_at`, the context, priority, target and creator. See [ambient.rs:170](../../../crates/jcode-app-core/src/ambient.rs#L170) to [ambient.rs:176](../../../crates/jcode-app-core/src/ambient.rs#L176).

### Ambient status

The ambient loop has these states. See [ambient.rs:70](../../../crates/jcode-app-core/src/ambient.rs#L70).

- `Idle` at [ambient.rs:72](../../../crates/jcode-app-core/src/ambient.rs#L72): the loop may run.
- `Scheduled { next_wake }` at [ambient.rs:76](../../../crates/jcode-app-core/src/ambient.rs#L76): the loop runs once `next_wake` has passed. See [manager.rs:45](../../../crates/jcode-app-core/src/ambient/manager.rs#L45).
- `Paused { reason }` at [ambient.rs:79](../../../crates/jcode-app-core/src/ambient.rs#L79): set while a user session is active. See [runner.rs:608](../../../crates/jcode-app-core/src/ambient/runner.rs#L608).
- `Disabled` at [ambient.rs:82](../../../crates/jcode-app-core/src/ambient.rs#L82).

`Running` is at [ambient.rs:73](../../../crates/jcode-app-core/src/ambient.rs#L73). The manager refuses to start a cycle while `Running`. See [manager.rs:43](../../../crates/jcode-app-core/src/ambient/manager.rs#L43).

An item has no status field. An item is either in the queue or it is not. There is no "done" or "failed" state stored on the item.

## Lifecycle

1. **Create.** A tool or cycle result builds a `ScheduleRequest`. The manager turns it into a `ScheduledItem` and appends it. See [manager.rs:73](../../../crates/jcode-app-core/src/ambient/manager.rs#L73) and [manager.rs:80](../../../crates/jcode-app-core/src/ambient/manager.rs#L80). The append runs inside a locked transaction. See [persistence.rs:128](../../../crates/jcode-app-core/src/ambient/persistence.rs#L128).
2. **Wake the runner.** After a create, the schedule tool nudges the runner so it re-checks the queue sooner. See [tool/ambient.rs:900](../../../crates/jcode-app-core/src/tool/ambient.rs#L900) and [tool/ambient.rs:1014](../../../crates/jcode-app-core/src/tool/ambient.rs#L1014).
3. **Wait.** When ambient work is allowed, the runner sleeps for the smaller of the adaptive interval and the time to the next direct-delivery item, at [runner.rs:684](../../../crates/jcode-app-core/src/ambient/runner.rs#L684) to [runner.rs:692](../../../crates/jcode-app-core/src/ambient/runner.rs#L692). When ambient work is not allowed, it sleeps at most 30 seconds, and only until the next direct item is due, at [runner.rs:694](../../../crates/jcode-app-core/src/ambient/runner.rs#L694) to [runner.rs:698](../../../crates/jcode-app-core/src/ambient/runner.rs#L698). The sleep ends early when a nudge arrives. See [runner.rs:705](../../../crates/jcode-app-core/src/ambient/runner.rs#L705).
4. **Claim due direct items.** Each loop pass removes due `Session` and `Spawn` items from the queue. A due item is one with `scheduled_for <= now`. See [runner.rs:648](../../../crates/jcode-app-core/src/ambient/runner.rs#L648), [persistence.rs:155](../../../crates/jcode-app-core/src/ambient/persistence.rs#L155) and [persistence.rs:174](../../../crates/jcode-app-core/src/ambient/persistence.rs#L174).
5. **Deliver direct items.** A `Session` item is sent to the live session as a reminder. If that fails, the runner resumes the dead session with the reminder. See [runner.rs:504](../../../crates/jcode-app-core/src/ambient/runner.rs#L504) to [runner.rs:521](../../../crates/jcode-app-core/src/ambient/runner.rs#L521). A `Spawn` item creates a child session. See [runner.rs:526](../../../crates/jcode-app-core/src/ambient/runner.rs#L526).
6. **Ambient items.** Items with target `Ambient` are not delivered by the runner. The direct-delivery match returns `Ok(())` for them. See [runner.rs:505](../../../crates/jcode-app-core/src/ambient/runner.rs#L505). The cycle reads the full queue when it builds the prompt, at [runner.rs:846](../../../crates/jcode-app-core/src/ambient/runner.rs#L846). The prompt lists each item and tells the agent to run queue items first, at [prompt.rs:482](../../../crates/jcode-app-core/src/ambient/prompt.rs#L482). Nothing in production code removes these items after the cycle.
7. **Cancel.** A cancel removes the item by ID. See [manager.rs:103](../../../crates/jcode-app-core/src/ambient/manager.rs#L103) and [tool/ambient.rs:950](../../../crates/jcode-app-core/src/tool/ambient.rs#L950).

**Removal of `Ambient` items.** `take_ready_items` claims all due items at [manager.rs:62](../../../crates/jcode-app-core/src/ambient/manager.rs#L62), but no production caller uses it. Only the direct-item claim runs in the loop, at [runner.rs:648](../../../crates/jcode-app-core/src/ambient/runner.rs#L648). Cancel by ID is the only other removal path, at [manager.rs:103](../../../crates/jcode-app-core/src/ambient/manager.rs#L103).

## How an agent schedules work

An agent has three entry points.

- **`schedule` tool, action `create`.** It needs `wake_in_minutes` or `wake_at`, or the call fails. See [tool/ambient.rs:833](../../../crates/jcode-app-core/src/tool/ambient.rs#L833). The target is parsed at [tool/ambient.rs:871](../../../crates/jcode-app-core/src/tool/ambient.rs#L871). Parsing defaults to resuming the originating session. See [tool/ambient.rs:983](../../../crates/jcode-app-core/src/tool/ambient.rs#L983). Accepted values are `resume`, `spawn` and `ambient`. See [tool/ambient.rs:977](../../../crates/jcode-app-core/src/tool/ambient.rs#L977).
- **`schedule` tool, actions `list` and `cancel`.** See [tool/ambient.rs:810](../../../crates/jcode-app-core/src/tool/ambient.rs#L810).
- **`schedule_ambient` tool.** It sets `wake_at` or `wake_in_minutes`, and it is used by the ambient agent. See [tool/ambient.rs:337](../../../crates/jcode-app-core/src/tool/ambient.rs#L337) and [tool/ambient.rs:350](../../../crates/jcode-app-core/src/tool/ambient.rs#L350).
- **End of cycle.** The `next_schedule` field of the cycle result is enqueued. See [manager.rs:54](../../../crates/jcode-app-core/src/ambient/manager.rs#L54).

The `schedule` tool records useful context on the item. It adds the working directory, the git branch, and background and success text. See [tool/ambient.rs:849](../../../crates/jcode-app-core/src/tool/ambient.rs#L849) and [tool/ambient.rs:885](../../../crates/jcode-app-core/src/tool/ambient.rs#L885).

When a due task runs, the reminder text lists the task, working directory, relevant files and branch. See [prompt.rs:523](../../../crates/jcode-app-core/src/ambient/prompt.rs#L523) to [prompt.rs:545](../../../crates/jcode-app-core/src/ambient/prompt.rs#L545).

The `schedule` tool is registered at [tool/mod.rs:552](../../../crates/jcode-app-core/src/tool/mod.rs#L552). `schedule_ambient` is registered at [tool/mod.rs:1689](../../../crates/jcode-app-core/src/tool/mod.rs#L1689). The `schedule` tool is listed as rarely used at [load_tools.rs:34](../../../crates/jcode-app-core/src/tool/load_tools.rs#L34).

## Limits

- **Default wait.** If no wake time is given, the manager uses 30 minutes. See [manager.rs:83](../../../crates/jcode-app-core/src/ambient/manager.rs#L83). The end-of-cycle path also falls back to 30 minutes for display. See [tool/ambient.rs:240](../../../crates/jcode-app-core/src/tool/ambient.rs#L240).
- **Idle poll ceiling.** When ambient work is not allowed, the runner sleeps at most 30 seconds. See [runner.rs:29](../../../crates/jcode-app-core/src/ambient/runner.rs#L29) and [runner.rs:696](../../../crates/jcode-app-core/src/ambient/runner.rs#L696).
- **Pause window.** While a user session is active, the loop sleeps up to 60 seconds before checking again. See [runner.rs:616](../../../crates/jcode-app-core/src/ambient/runner.rs#L616).
- **Adaptive interval.** Without rate limit data, the interval falls back to the configured maximum, with backoff. See [scheduler.rs:195](../../../crates/jcode-app-core/src/ambient/scheduler.rs#L195).
- **Queue size.** I found no maximum item count or maximum wait time in the paths read. **Unconfirmed.**
- **Target validation.** Unknown targets are rejected with the list of accepted values. See [tool/ambient.rs:986](../../../crates/jcode-app-core/src/tool/ambient.rs#L986).

## Failure and persistence

- **Writes.** Each change takes a lock file, reloads the queue, applies the change, then writes the whole file. See [persistence.rs:100](../../../crates/jcode-app-core/src/ambient/persistence.rs#L100), [persistence.rs:112](../../../crates/jcode-app-core/src/ambient/persistence.rs#L112) and [persistence.rs:122](../../../crates/jcode-app-core/src/ambient/persistence.rs#L122). This is why stale in-memory copies do not overwrite newer items.
- **Crash safety.** The queue is on disk, so it survives a restart. The ambient docs say the same. See [AMBIENT_MODE.md:854](../../AMBIENT_MODE.md#L854).
- **Missed cycles.** The docs say the system does not replay every missed wake. It runs one cycle that checks current state. See [AMBIENT_MODE.md:861](../../AMBIENT_MODE.md#L861).
- **Overdue items.** Items past their due time still run, because the claim uses `<=`. See [AMBIENT_MODE.md:863](../../AMBIENT_MODE.md#L863) and [persistence.rs:155](../../../crates/jcode-app-core/src/ambient/persistence.rs#L155).
- **Failed direct delivery.** The item is removed from the queue before delivery. If live delivery fails, the runner falls back to a headless resume. If that resume also fails, the error is logged and the item is lost. The fallback's own error path returns the error to the same logger, at [runner.rs:521](../../../crates/jcode-app-core/src/ambient/runner.rs#L521) and [runner.rs:545](../../../crates/jcode-app-core/src/ambient/runner.rs#L545). No enqueue path re-adds a failed item.
- **Failed queue claim.** If the transaction fails, the claim returns an empty list and logs a warning. See [persistence.rs:174](../../../crates/jcode-app-core/src/ambient/persistence.rs#L174) to [persistence.rs:180](../../../crates/jcode-app-core/src/ambient/persistence.rs#L180).
- **Failed cycle schedule.** If `record_cycle_result` fails, the runner ignores the error. A failed `state.save()` returns before the enqueue, so the cycle's `next_schedule` is not enqueued, with no log line. See [manager.rs:51](../../../crates/jcode-app-core/src/ambient/manager.rs#L51), [manager.rs:55](../../../crates/jcode-app-core/src/ambient/manager.rs#L55) and [runner.rs:750](../../../crates/jcode-app-core/src/ambient/runner.rs#L750).

## How a user sees or cancels

- **List.** The `schedule` tool with action `list` prints the queue sorted by due time. See [tool/ambient.rs:927](../../../crates/jcode-app-core/src/tool/ambient.rs#L927) and [tool/ambient.rs:1003](../../../crates/jcode-app-core/src/tool/ambient.rs#L1003).
- **Cancel.** The `schedule` tool with action `cancel` and a `schedule_id` removes one item. An unknown ID is an error. See [tool/ambient.rs:950](../../../crates/jcode-app-core/src/tool/ambient.rs#L950) and [tool/ambient.rs:951](../../../crates/jcode-app-core/src/tool/ambient.rs#L951).
- **Tool display.** The TUI shows the action with the truncated task text for `create`, or the truncated schedule ID for `cancel`. See [ui_tools.rs:1016](../../../crates/jcode-tui/src/tui/ui_tools.rs#L1016) and [ui_tools.rs:1029](../../../crates/jcode-tui/src/tui/ui_tools.rs#L1029).
- **Status line.** The runner counts queue items and previews the next one. See [runner.rs:659](../../../crates/jcode-app-core/src/ambient/runner.rs#L659) and [helpers_environment.rs:319](../../../crates/jcode-tui/src/tui/app/helpers_environment.rs#L319).
- **Countdown.** The TUI shows a countdown to the next item's due time. See [helpers_environment.rs:373](../../../crates/jcode-tui/src/tui/app/helpers_environment.rs#L373).

## Open questions

1. **Ambient item removal.** Nothing removes `Ambient` items automatically. Only cancel by ID removes them, at [manager.rs:103](../../../crates/jcode-app-core/src/ambient/manager.rs#L103). Whether the agent cancels a handled item is **Unconfirmed**, because the prompt does not tell it to.
2. **Queue limits.** Is there a cap on item count or wait time? None found.
3. **Crate location.** `ScheduledItem` is defined in `crates/jcode-app-core/src/ambient.rs`. A search of `crates/jcode-ambient-types` finds no definition of it. That crate holds usage and rate-limit types, such as [UsageRecord](../../../crates/jcode-ambient-types/src/lib.rs#L12). `scheduler.rs` is the adaptive interval calculator, not the queue.
4. **Default wake.** The post-cycle sleep is `calculate_interval(None)` with a 30-second floor, at [runner.rs:801](../../../crates/jcode-app-core/src/ambient/runner.rs#L801) and [runner.rs:802](../../../crates/jcode-app-core/src/ambient/runner.rs#L802). With no rate-limit data, `apply_backoff` returns the configured maximum, at [scheduler.rs:195](../../../crates/jcode-app-core/src/ambient/scheduler.rs#L195). That matches [AMBIENT_MODE.md:252](../../AMBIENT_MODE.md#L252), which says `max_interval_minutes`. The fixed 30 minutes applies only to queue items with no wake time, at [manager.rs:83](../../../crates/jcode-app-core/src/ambient/manager.rs#L83), and to the display text for a cycle's `next_schedule`, at [tool/ambient.rs:240](../../../crates/jcode-app-core/src/tool/ambient.rs#L240).
5. **Ambient items.** `Ambient` items never shorten the loop's sleep. The next-due calculation keeps only direct-delivery items, at [runner.rs:653](../../../crates/jcode-app-core/src/ambient/runner.rs#L653). A queued `Ambient` item therefore waits for the next adaptive cycle, not for its own due time. **Unconfirmed:** whether that is intended.
6. **Event triggers.** `AMBIENT_MODE.md` describes event triggers that wake the ambient loop early, such as a session crash, at [AMBIENT_MODE.md:602](../../AMBIENT_MODE.md#L602). The only crash hit in the code I searched is a runtime-memory log event, at [client_disconnect_cleanup.rs:318](../../../crates/jcode-app-core/src/server/client_disconnect_cleanup.rs#L318), which does not wake the runner. **Unconfirmed:** whether any other path implements the event table.
7. **Adaptive pull-forward.** `AMBIENT_MODE.md` says the system can pull a planned wake forward or back off under rate-limit pressure, at [AMBIENT_MODE.md:592](../../AMBIENT_MODE.md#L592). This doc describes the interval code only. **Unconfirmed:** whether a `next_schedule` value is adjusted before it is used.
