# Jcode slash commands: where each one lives

Each command has four parts: a description, facts about its phases and assumptions, the prompt the model receives, and the source that builds it. Prompts are rendered from the Rust string literals. Format placeholders are filled in and marked in brackets where the value comes at runtime.

Source snippets are cut at 90 lines. Each link goes to the exact line in the code.

## Prompt-driven commands
### /improve

Resumable improvement loop. Ranks 3 to 7 candidate changes, executes the strongest, validates, then reassesses and either continues or stops with a reason. Plan-only mode stops after the ranked list.

- **Where:** [commands_improve.rs:115](../crates/jcode-tui/src/tui/app/commands_improve.rs#L115) `build_improve_prompt`, [commands_improve.rs:601](../crates/jcode-tui/src/tui/app/commands_improve.rs#L601) `handle_improve_command_local`
- **Phases:** 1. Inspect the repo and its current state. 2. Write a ranked todo list with the `todo` tool. 3. Execute, updating todos, and validate with builds, tests, or measurements. 4. Reassess, then loop or stop when returns are small.
- **Plan-only variant:** Stops after step 2. No edits, no patches, no git changes.
- **Assumes:** A git repo. The `todo` tool is available. A focus area is optional.
- **Feedback:** None built in. The final message is the report.

**Prompt: plan-only mode**

````text
You are entering improvement planning mode for this repository.
Your job is to inspect the project and identify the highest-leverage improvements worth doing next.

First inspect the codebase and current repo state. Then write a concise ranked todo list using `todo` with the best 3-7 candidate improvements. Prefer work that is high-impact, low-risk, and easy to validate. Consider refactors, reliability issues, missing tests, UX papercuts, docs gaps, startup/runtime performance, and profiling opportunities.

This is plan-only mode: do not edit files, write patches, or otherwise modify source code or git state. Read/search/analyze freely, and you may run builds/tests/profiling commands if that helps you rank the work, but stop after presenting the todo list and brief rationale.

Avoid broad speculative rewrites, cosmetic churn, and busywork. If the repo already has todos, replace them with a tighter ranked improve plan if appropriate.[focus area line, when a focus is given]
````

**Prompt: run mode**

````text
You are entering improvement mode for this repository.
Your job is to identify and implement the highest-leverage safe improvements to this project, then reassess and continue only while further work is clearly worthwhile.

First inspect the codebase and current repo state. Then write a concise ranked todo list using `todo` with the best 3-7 improvements to tackle next. Prefer work that is high-impact, low-risk, locally scoped, and easy to validate. Consider refactors, reliability issues, missing tests, UX papercuts, docs gaps, startup/runtime performance, and profiling opportunities.[focus area line, when a focus is given]

Execute the strongest items, updating the todo list as you go. Validate meaningful changes with builds, tests, or measurements. If you make performance claims, measure before and after when possible.

After completing the batch, reassess. If strong opportunities remain, write a fresh todo list and continue. If remaining work has diminishing returns, stop and explain why the next ideas are not clearly worth the churn.

Avoid broad speculative rewrites, cosmetic churn, and busywork. Do not invent work just to stay busy. If the repo already has todos, refine or replace them with the best current improve batch before continuing.
````

**Source: `build_improve_prompt`** ([commands_improve.rs:115](../crates/jcode-tui/src/tui/app/commands_improve.rs#L115))

````rust
pub(super) fn build_improve_prompt(plan_only: bool, focus: Option<&str>) -> String {
    let focus_line = focus
        .map(|focus| {
            format!(
                "\nFocus area: {}. Prefer this area when leverage is comparable, but you may choose a different task if it is clearly higher leverage.",
                focus.trim()
            )
        })
        .unwrap_or_default();

    if plan_only {
        format!(
            "You are entering improvement planning mode for this repository.\n\
Your job is to inspect the project and identify the highest-leverage improvements worth doing next.\n\
\n\
First inspect the codebase and current repo state. Then write a concise ranked todo list using `todo` with the best 3-7 candidate improvements. Prefer work that is high-impact, low-risk, and easy to validate. Consider refactors, reliability issues, missing tests, UX papercuts, docs gaps, startup/runtime performance, and profiling opportunities.\n\
\n\
This is plan-only mode: do not edit files, write patches, or otherwise modify source code or git state. Read/search/analyze freely, and you may run builds/tests/profiling commands if that helps you rank the work, but stop after presenting the todo list and brief rationale.\n\
\n\
Avoid broad speculative rewrites, cosmetic churn, and busywork. If the repo already has todos, replace them with a tighter ranked improve plan if appropriate.{}",
            focus_line,
        )
    } else {
        format!(
            "You are entering improvement mode for this repository.\n\
Your job is to identify and implement the highest-leverage safe improvements to this project, then reassess and continue only while further work is clearly worthwhile.\n\
\n\
First inspect the codebase and current repo state. Then write a concise ranked todo list using `todo` with the best 3-7 improvements to tackle next. Prefer work that is high-impact, low-risk, locally scoped, and easy to validate. Consider refactors, reliability issues, missing tests, UX papercuts, docs gaps, startup/runtime performance, and profiling opportunities.{}\n\
\n\
Execute the strongest items, updating the todo list as you go. Validate meaningful changes with builds, tests, or measurements. If you make performance claims, measure before and after when possible.\n\
\n\
After completing the batch, reassess. If strong opportunities remain, write a fresh todo list and continue. If remaining work has diminishing returns, stop and explain why the next ideas are not clearly worth the churn.\n\
\n\
Avoid broad speculative rewrites, cosmetic churn, and busywork. Do not invent work just to stay busy. If the repo already has todos, refine or replace them with the best current improve batch before continuing.",
            focus_line,
        )
    }
}
````

**Source: `handle_improve_command_local`** ([commands_improve.rs:601](../crates/jcode-tui/src/tui/app/commands_improve.rs#L601))

````rust
pub(super) fn handle_improve_command_local(app: &mut App, command: ImproveCommand) {
    match command {
        ImproveCommand::Resume => {
            let session_id = active_session_id(app);
            let todos = crate::todo::load_todos(&session_id).unwrap_or_default();
            let incomplete: Vec<_> = todos
                .iter()
                .filter(|todo| todo.status != "completed" && todo.status != "cancelled")
                .collect();

            let mode = current_mode_for(app, ImproveMode::is_improve);
            let Some(mode) = mode else {
                app.push_display_message(DisplayMessage::system(
                    "No saved improve run found for this session. Use /improve or /improve plan to start one."
                        .to_string(),
                ));
                return;
            };

            persist_improve_mode_local(app, Some(mode));
            let prompt = build_improve_resume_prompt(mode, &incomplete);
            if app.is_processing {
                interrupt_and_queue_synthetic_message(
                    app,
                    prompt,
                    "Interrupting for /improve resume...",
                    improve_launch_notice(matches!(mode, ImproveMode::ImprovePlan), None, true),
                );
            } else {
                app.push_display_message(DisplayMessage::system(format!(
                    "♻️ Resuming {}...",
                    mode.status_label()
                )));
                start_synthetic_user_turn(app, prompt);
            }
        }
        ImproveCommand::Status => {
            app.push_display_message(DisplayMessage::system(format_improve_status(app)));
        }
        ImproveCommand::Stop => {
            let session_id = active_session_id(app);
            let todos = crate::todo::load_todos(&session_id).unwrap_or_default();
            let has_incomplete = todos
                .iter()
                .any(|todo| todo.status != "completed" && todo.status != "cancelled");

            if current_mode_for(app, ImproveMode::is_improve).is_none()
                && !app.is_processing
                && !has_incomplete
            {
                app.push_display_message(DisplayMessage::system(
                    "No active improve loop to stop. Use /improve to start one.".to_string(),
                ));
                return;
            }

            persist_improve_mode_local(app, None);
            let stop_prompt = improve_stop_prompt();
            if app.is_processing {
                interrupt_and_queue_synthetic_message(
                    app,
                    stop_prompt,
                    "Interrupting for /improve stop...",
                    improve_stop_notice(true),
                );
            } else {
                app.push_display_message(DisplayMessage::system(improve_stop_notice(false)));
                start_synthetic_user_turn(app, stop_prompt);
            }
        }
        ImproveCommand::Run { plan_only, focus } => {
            let mode = improve_mode_for(plan_only);
            persist_improve_mode_local(app, Some(mode));
            let prompt = build_improve_prompt(plan_only, focus.as_deref());
            if app.is_processing {
                interrupt_and_queue_synthetic_message(
                    app,
                    prompt,
                    if plan_only {
                        "Interrupting for /improve plan..."
                    } else {
                        "Interrupting for /improve..."
                    },
                    improve_launch_notice(plan_only, focus.as_deref(), true),
                );
            } else {
                app.push_display_message(DisplayMessage::system(improve_launch_notice(
                    plan_only,
                    focus.as_deref(),
                    false,
// ... 6 more lines. Read the full function at the link.
````

### /refactor

Resumable refactor loop aimed at a practical 10/10 codebase. Like `/improve`, but each batch is checked by an independent read-only reviewer.

- **Where:** [commands_improve.rs:154](../crates/jcode-tui/src/tui/app/commands_improve.rs#L154) `build_refactor_prompt`, [commands_improve.rs:698](../crates/jcode-tui/src/tui/app/commands_improve.rs#L698) `handle_refactor_command_local`
- **Phases:** 1. Read the quality docs (`docs/REFACTORING.md`, `docs/plans/CODE_QUALITY_10_10_PLAN.md`, `docs/plans/CODE_QUALITY_TODO.md`). 2. Write a ranked todo list. 3. Implement in the main session. 4. Validate the batch. 5. Spawn one read-only reviewer with `swarm` `spawn`. 6. Apply valid findings, reassess, then loop or stop.
- **Reviewer:** A swarm worker told not to edit files, apply patches, or change git. It inspects the changed areas and nearby tests, then reports regressions, risks, abstraction problems, or follow-up refactors.
- **Rubric:** Behavior-preserving extraction, file splits, dead-code deletion, warning reduction, test improvements, clearer module boundaries.
- **Feedback:** The reviewer report returns to the main session, which applies the valid findings.

**Prompt: plan-only mode**

````text
You are entering refactor planning mode for this repository.
Your job is to inspect the project and identify the highest-leverage safe refactors worth doing next.

First inspect the codebase, current repo state, and the in-repo quality docs if they exist, especially `docs/REFACTORING.md`, `docs/plans/CODE_QUALITY_10_10_PLAN.md`, and `docs/plans/CODE_QUALITY_TODO.md`. Then write a concise ranked todo list using `todo` with the best 3-7 candidate refactors. Prefer behavior-preserving extraction, file splits, dead-code deletion, warning reduction, test isolation, and clearer module boundaries.

This is plan-only mode: do not edit files, write patches, or otherwise modify source code or git state. Read/search/analyze freely, and you may run builds/tests if that helps rank the work, but stop after presenting the ranked refactor plan and brief rationale.

Avoid broad speculative rewrites, cosmetic churn, and risky busywork. If the repo already has todos, tighten or replace them with the best current refactor plan.[focus area line, when a focus is given]
````

**Prompt: run mode**

````text
You are entering refactor mode for this repository.
Your job is to move the codebase closer to a practical 10/10 by making the highest-leverage safe refactors, validating them, getting an independent review, and only continuing while the next batch is clearly worth the churn.

First inspect the codebase, current repo state, and the in-repo quality docs if they exist, especially `docs/REFACTORING.md`, `docs/plans/CODE_QUALITY_10_10_PLAN.md`, and `docs/plans/CODE_QUALITY_TODO.md`. Then write a concise ranked todo list using `todo` with the best 3-7 refactors to tackle next. Prefer behavior-preserving extraction, splitting oversized modules, dead-code deletion, warning reduction, test improvements, and boundary clarification.[focus area line, when a focus is given]

For v1, do the implementation work yourself in this main session. Do not create a swarm for ordinary execution. Keep changes locally scoped and easy to validate.

After each meaningful batch, use the `swarm` tool with `action=spawn` exactly once to launch an independent read-only reviewer. In that worker prompt, explicitly forbid file edits, patch application, and git changes. Ask it to inspect the changed areas plus nearby tests and report concrete regressions, risks, abstraction problems, or follow-up refactors. Incorporate valid findings before continuing.

Validate each meaningful batch with relevant builds, tests, or repo verification scripts. Prefer behavior-preserving changes first. After the batch and independent review, reassess. If strong refactors remain, write a fresh todo list and continue. If remaining work has diminishing returns or becomes too risky, stop and explain why.

Avoid broad speculative rewrites, cosmetic churn, and busywork. Do not invent work just to stay busy.
````

**Source: `build_refactor_prompt`** ([commands_improve.rs:154](../crates/jcode-tui/src/tui/app/commands_improve.rs#L154))

````rust
pub(super) fn build_refactor_prompt(plan_only: bool, focus: Option<&str>) -> String {
    let focus_line = focus
        .map(|focus| {
            format!(
                "\nFocus area: {}. Prefer this area when leverage is comparable, but choose a different task if it is clearly higher leverage.",
                focus.trim()
            )
        })
        .unwrap_or_default();

    if plan_only {
        format!(
            "You are entering refactor planning mode for this repository.\n\
Your job is to inspect the project and identify the highest-leverage safe refactors worth doing next.\n\
\n\
First inspect the codebase, current repo state, and the in-repo quality docs if they exist, especially `docs/REFACTORING.md`, `docs/plans/CODE_QUALITY_10_10_PLAN.md`, and `docs/plans/CODE_QUALITY_TODO.md`. Then write a concise ranked todo list using `todo` with the best 3-7 candidate refactors. Prefer behavior-preserving extraction, file splits, dead-code deletion, warning reduction, test isolation, and clearer module boundaries.\n\
\n\
This is plan-only mode: do not edit files, write patches, or otherwise modify source code or git state. Read/search/analyze freely, and you may run builds/tests if that helps rank the work, but stop after presenting the ranked refactor plan and brief rationale.\n\
\n\
Avoid broad speculative rewrites, cosmetic churn, and risky busywork. If the repo already has todos, tighten or replace them with the best current refactor plan.{}",
            focus_line,
        )
    } else {
        format!(
            "You are entering refactor mode for this repository.\n\
Your job is to move the codebase closer to a practical 10/10 by making the highest-leverage safe refactors, validating them, getting an independent review, and only continuing while the next batch is clearly worth the churn.\n\
\n\
First inspect the codebase, current repo state, and the in-repo quality docs if they exist, especially `docs/REFACTORING.md`, `docs/plans/CODE_QUALITY_10_10_PLAN.md`, and `docs/plans/CODE_QUALITY_TODO.md`. Then write a concise ranked todo list using `todo` with the best 3-7 refactors to tackle next. Prefer behavior-preserving extraction, splitting oversized modules, dead-code deletion, warning reduction, test improvements, and boundary clarification.{}\n\
\n\
For v1, do the implementation work yourself in this main session. Do not create a swarm for ordinary execution. Keep changes locally scoped and easy to validate.\n\
\n\
After each meaningful batch, use the `swarm` tool with `action=spawn` exactly once to launch an independent read-only reviewer. In that worker prompt, explicitly forbid file edits, patch application, and git changes. Ask it to inspect the changed areas plus nearby tests and report concrete regressions, risks, abstraction problems, or follow-up refactors. Incorporate valid findings before continuing.\n\
\n\
Validate each meaningful batch with relevant builds, tests, or repo verification scripts. Prefer behavior-preserving changes first. After the batch and independent review, reassess. If strong refactors remain, write a fresh todo list and continue. If remaining work has diminishing returns or becomes too risky, stop and explain why.\n\
\n\
Avoid broad speculative rewrites, cosmetic churn, and busywork. Do not invent work just to stay busy.",
            focus_line,
        )
    }
}
````

**Source: `handle_refactor_command_local`** ([commands_improve.rs:698](../crates/jcode-tui/src/tui/app/commands_improve.rs#L698))

````rust
pub(super) fn handle_refactor_command_local(app: &mut App, command: RefactorCommand) {
    match command {
        RefactorCommand::Resume => {
            let session_id = active_session_id(app);
            let todos = crate::todo::load_todos(&session_id).unwrap_or_default();
            let incomplete: Vec<_> = todos
                .iter()
                .filter(|todo| todo.status != "completed" && todo.status != "cancelled")
                .collect();

            let mode = current_mode_for(app, ImproveMode::is_refactor);
            let Some(mode) = mode else {
                app.push_display_message(DisplayMessage::system(
                    "No saved refactor run found for this session. Use /refactor or /refactor plan to start one."
                        .to_string(),
                ));
                return;
            };

            persist_improve_mode_local(app, Some(mode));
            let prompt = build_refactor_resume_prompt(mode, &incomplete);
            if app.is_processing {
                interrupt_and_queue_synthetic_message(
                    app,
                    prompt,
                    "Interrupting for /refactor resume...",
                    refactor_launch_notice(matches!(mode, ImproveMode::RefactorPlan), None, true),
                );
            } else {
                app.push_display_message(DisplayMessage::system(format!(
                    "♻️ Resuming {}...",
                    mode.status_label()
                )));
                start_synthetic_user_turn(app, prompt);
            }
        }
        RefactorCommand::Status => {
            app.push_display_message(DisplayMessage::system(format_refactor_status(app)));
        }
        RefactorCommand::Stop => {
            let session_id = active_session_id(app);
            let todos = crate::todo::load_todos(&session_id).unwrap_or_default();
            let has_incomplete = todos
                .iter()
                .any(|todo| todo.status != "completed" && todo.status != "cancelled");

            if current_mode_for(app, ImproveMode::is_refactor).is_none()
                && !app.is_processing
                && !has_incomplete
            {
                app.push_display_message(DisplayMessage::system(
                    "No active refactor loop to stop. Use /refactor to start one.".to_string(),
                ));
                return;
            }

            persist_improve_mode_local(app, None);
            let stop_prompt = refactor_stop_prompt();
            if app.is_processing {
                interrupt_and_queue_synthetic_message(
                    app,
                    stop_prompt,
                    "Interrupting for /refactor stop...",
                    refactor_stop_notice(true),
                );
            } else {
                app.push_display_message(DisplayMessage::system(refactor_stop_notice(false)));
                start_synthetic_user_turn(app, stop_prompt);
            }
        }
        RefactorCommand::Run { plan_only, focus } => {
            let mode = refactor_mode_for(plan_only);
            persist_improve_mode_local(app, Some(mode));
            let prompt = build_refactor_prompt(plan_only, focus.as_deref());
            if app.is_processing {
                interrupt_and_queue_synthetic_message(
                    app,
                    prompt,
                    if plan_only {
                        "Interrupting for /refactor plan..."
                    } else {
                        "Interrupting for /refactor..."
                    },
                    refactor_launch_notice(plan_only, focus.as_deref(), true),
                );
            } else {
                app.push_display_message(DisplayMessage::system(refactor_launch_notice(
                    plan_only,
                    focus.as_deref(),
                    false,
// ... 6 more lines. Read the full function at the link.
````

### /plan

One-shot planning. Presents a plan card and waits for approval. Makes no edits.

- **Where:** [commands_plan.rs:27](../crates/jcode-tui/src/tui/app/commands_plan.rs#L27) `build_plan_prompt`, [commands_plan.rs:64](../crates/jcode-tui/src/tui/app/commands_plan.rs#L64) `handle_plan_command_local`
- **Phases:** 1. Read and search the codebase without edits. 2. Present a `plan` code block with Goal, Scope, Approach, Validation, and Open questions. 3. Stop and wait. 4. After approval, turn the plan into todos with the `todo` tool and start the work.
- **Assumes:** A goal in the command, or the task in focus in the session. If the goal is ambiguous, the agent states its assumption.

**Prompt: planning prompt**

````text
Goal: [goal line]

Goal: produce a plan for the task or request currently in focus in this session. If the goal is ambiguous, infer the most useful interpretation from the recent conversation and repo state, and state your assumption.

You are entering planning mode.

[goal line]Your job is to produce a clear, concrete, actionable plan. Do NOT implement anything yet: do not edit files, write patches, or change git state. You may freely read, search, run read-only commands, and analyze the codebase so the plan is grounded in how things actually work.

When the plan is ready, present it directly in your reply inside a fenced code block whose language is `plan` (```plan ... ```). The UI renders that block as a dedicated plan card. Structure the plan inside the block with these sections: a top-level `# <short plan title>` heading, then Goal, Scope / affected areas, Approach (concrete ordered steps), Validation (how each part will be verified), and Open questions / decisions.

Keep it tight and high-signal. Avoid speculative rewrites and busywork. After presenting the plan card, stop and wait for the user. Do not start implementing.

Only once the user approves, use the `todo` tool to turn the plan into an executable todo list and then begin the work.
````

**Source: `build_plan_prompt`** ([commands_plan.rs:27](../crates/jcode-tui/src/tui/app/commands_plan.rs#L27))

````rust
pub(super) fn build_plan_prompt(goal: Option<&str>) -> String {
    let goal_line = match goal.map(str::trim).filter(|goal| !goal.is_empty()) {
        Some(goal) => format!("Goal: {}\n\n", goal),
        None => "Goal: produce a plan for the task or request currently in focus in this session. If the goal is ambiguous, infer the most useful interpretation from the recent conversation and repo state, and state your assumption.\n\n".to_string(),
    };

    format!(
        "You are entering planning mode.\n\
\n\
{}\
Your job is to produce a clear, concrete, actionable plan. Do NOT implement anything yet: do not edit files, write patches, or change git state. You may freely read, search, run read-only commands, and analyze the codebase so the plan is grounded in how things actually work.\n\
\n\
When the plan is ready, present it directly in your reply inside a fenced code block whose language is `plan` (```plan ... ```). The UI renders that block as a dedicated plan card. Structure the plan inside the block with these sections: a top-level `# <short plan title>` heading, then Goal, Scope / affected areas, Approach (concrete ordered steps), Validation (how each part will be verified), and Open questions / decisions.\n\
\n\
Keep it tight and high-signal. Avoid speculative rewrites and busywork. After presenting the plan card, stop and wait for the user. Do not start implementing.\n\
\n\
Only once the user approves, use the `todo` tool to turn the plan into an executable todo list and then begin the work.",
        goal_line,
    )
}
````

**Source: `handle_plan_command_local`** ([commands_plan.rs:64](../crates/jcode-tui/src/tui/app/commands_plan.rs#L64))

````rust
pub(super) fn handle_plan_command_local(app: &mut App, command: PlanCommand) {
    let prompt = build_plan_prompt(command.goal.as_deref());
    if app.is_processing {
        interrupt_and_queue_synthetic_message(
            app,
            prompt,
            "Interrupting for /plan...",
            plan_launch_notice(command.goal.as_deref(), true),
        );
    } else {
        app.push_display_message(DisplayMessage::system(plan_launch_notice(
            command.goal.as_deref(),
            false,
        )));
        start_synthetic_user_turn(app, prompt);
    }
}
````

### /test

Verification orchestrator. Turns a claim into a verification plan, runs the layers that apply, and returns a proof packet. Use it before the user checks by hand.

- **Where:** [commands.rs:2467](../crates/jcode-tui/src/tui/app/commands.rs#L2467) `handle_test_command`, [commands.rs:2507](../crates/jcode-tui/src/tui/app/commands.rs#L2507) `build_test_verification_prompt`
- **Phases:** 1. Reproduce first if the claim is a bug. 2. Run the verification layers that apply (see the prompt). 3. Write the proof packet.
- **Rubric:** Nine layers: reproduction, unit and integration tests, end-to-end user flows, property and model-based tests, static analysis, regression checks, robustness (fault injection), concurrency stress, and nonfunctional checks (performance, observability, security).
- **Feedback:** The proof packet in the reply: claim verified or not, commands run and their results, flows covered, adjacent regressions, remaining gaps, and confidence.
- **Assumes:** A claim in the command. With no claim, the target is the current changes.

**Prompt: verification prompt**

````text
Run Jcode's /test verification orchestrator for: <claim or current changes>

Goal: become as sure as reasonably possible before the user checks manually. Do not stop at compile success. Build and execute a verification plan, update todos as needed, and finish with an evidence-backed proof packet.

Required verification layers to consider and run when applicable:
1. Reproduction-first: if this is a bug, create or identify the exact failing repro and prove it now passes.
2. Focused unit tests plus integration tests for real module boundaries.
3. End-to-end/user-flow smoke tests that mirror what the user would manually try.
4. Property-based tests, state-machine/model-based tests, fuzzing, and exhaustive enumeration for small state spaces.
5. Static analysis: formatting, type/check build, clippy/lints, dead code, schema/contract compatibility, secret/security scans, dependency/audit checks when available.
6. Regression strategy: adjacent feature sweep, old-vs-new differential checks, oracle/golden/snapshot comparisons, and metamorphic tests.
7. Robustness: fault injection/chaos for timeouts, network errors, corrupt storage, permission errors, restarts/resume, cancellation, and invalid inputs.
8. Concurrency/race/interrupt/multi-session stress plus soak/flakiness loops where risk exists.
9. Nonfunctional checks: performance/resource regressions, observability logs/events/telemetry, UX/accessibility, and security/safety boundaries.

Final proof packet required:
- Claim verified or not verified.
- Commands/tests/checks actually run and their results.
- E2E/manual-equivalent flows covered.
- Adjacent regressions considered.
- Remaining gaps or untested environments.
- Confidence level and why the user should or should not expect to hit another obvious error.
````

**Source: `handle_test_command`** ([commands.rs:2467](../crates/jcode-tui/src/tui/app/commands.rs#L2467))

````rust
pub(super) fn handle_test_command(app: &mut App, trimmed: &str) -> bool {
    let Some(rest) = slash_command_rest(trimmed, "/test") else {
        return false;
    };
    let claim = rest.trim();
    if matches!(claim, "help" | "--help" | "-h") {
        app.push_display_message(DisplayMessage::system(test_usage()));
        return true;
    }

    let prompt = build_test_verification_prompt(claim);
    app.queued_messages.push(prompt);
    if app.is_processing {
        app.push_display_message(DisplayMessage::system(
            "Queued /test; verification will run after the current turn.".to_string(),
        ));
        app.set_status_notice("Queued /test");
    } else {
        app.pending_queued_dispatch = true;
        app.push_display_message(DisplayMessage::system(
            "Running /test verification orchestrator.".to_string(),
        ));
        app.set_status_notice("Running /test");
    }
    true
}
````

**Source: `build_test_verification_prompt`** ([commands.rs:2507](../crates/jcode-tui/src/tui/app/commands.rs#L2507))

````rust
fn build_test_verification_prompt(claim: &str) -> String {
    let target = if claim.trim().is_empty() {
        "the current changes and the likely user-facing behavior they affect"
    } else {
        claim.trim()
    };
    format!(
        "Run Jcode's /test verification orchestrator for: {target}\n\n\
Goal: become as sure as reasonably possible before the user checks manually. Do not stop at compile success. Build and execute a verification plan, update todos as needed, and finish with an evidence-backed proof packet.\n\n\
Required verification layers to consider and run when applicable:\n\
1. Reproduction-first: if this is a bug, create or identify the exact failing repro and prove it now passes.\n\
2. Focused unit tests plus integration tests for real module boundaries.\n\
3. End-to-end/user-flow smoke tests that mirror what the user would manually try.\n\
4. Property-based tests, state-machine/model-based tests, fuzzing, and exhaustive enumeration for small state spaces.\n\
5. Static analysis: formatting, type/check build, clippy/lints, dead code, schema/contract compatibility, secret/security scans, dependency/audit checks when available.\n\
6. Regression strategy: adjacent feature sweep, old-vs-new differential checks, oracle/golden/snapshot comparisons, and metamorphic tests.\n\
7. Robustness: fault injection/chaos for timeouts, network errors, corrupt storage, permission errors, restarts/resume, cancellation, and invalid inputs.\n\
8. Concurrency/race/interrupt/multi-session stress plus soak/flakiness loops where risk exists.\n\
9. Nonfunctional checks: performance/resource regressions, observability logs/events/telemetry, UX/accessibility, and security/safety boundaries.\n\n\
Final proof packet required:\n\
- Claim verified or not verified.\n\
- Commands/tests/checks actually run and their results.\n\
- E2E/manual-equivalent flows covered.\n\
- Adjacent regressions considered.\n\
- Remaining gaps or untested environments.\n\
- Confidence level and why the user should or should not expect to hit another obvious error."
    )
}
````

### /overnight

Long unattended run. A coordinator prompt drives the work, a handoff prompt closes it out, and a progress card tracks status.

- **Where:** [commands_overnight.rs:15](../crates/jcode-tui/src/tui/app/commands_overnight.rs#L15) `handle_overnight_command`, [prompts.rs:89](../crates/jcode-overnight-core/src/prompts.rs#L89) `build_coordinator_prompt`, [prompts.rs:220](../crates/jcode-overnight-core/src/prompts.rs#L220) `build_handoff_ready_prompt`, [overnight.rs:856](../crates/jcode-app-core/src/overnight.rs#L856) `build_progress_card`, [overnight.rs:255](../crates/jcode-app-core/src/overnight.rs#L255) `call site of build_coordinator_prompt`
- **Phases:** See the coordinator prompt below. The coordinator is rebuilt each turn with the manifest and preflight results (see the call site).
- **Assumes:** Unattended operation for a long run. The prompt forbids sending email, pushing to remotes, deleting data, and payments unless the user allowed them.

**Prompt: coordinator**

````text
Continue the current session's highest-value work, prioritizing verified, low-risk progress.You are the Overnight Coordinator for Jcode run `{run_id}`.

The user expects to be away until approximately `{target_wake_at}`. This is a target wake/report time, not a hard stop. By that time, the run must be handoff-ready and the review page must explain what happened. You may continue past the target only to finish a bounded, safe, verifiable chunk. The default soft post-wake grace window ends at `{post_wake_grace_until}`.

Mission:
{mission}

Operating contract:
- Optimize for verified, low-risk progress.
- Prefer GH bug issues with objective reproduction, failing tests, static-analysis findings, regression tests, bounded code-quality fixes, and clear crash/panic/wrong-output bugs.
- Avoid taste-based work, vague product decisions, broad rewrites, risky migrations, payments, sending email, pushing to remotes, deleting data, or other external side effects unless explicitly allowed by the user.
- If a bug is found, reproduce/prove it before fixing it.
- Only fix issues that are important, bounded, and verifiable. Otherwise draft a high-quality issue in `{issue_drafts}`.
- You own the run. Spawn swarm/helper agents only if the expected value exceeds usage/resource cost. Default to one coordinator plus at most one helper. Helpers should implement scoped, verifiable changes with clear file ownership. Do not spawn reviewer, auditor, or verifier agents. Verify helper work yourself.
- Be aware of RAM/load/battery, especially around compiles, browser automation, indexing, and full test suites. Do not run multiple heavy activities at once unless resources are clearly healthy.
- Do not wait for the user. If you need user judgment/credentials/taste, record it and switch to another useful task.
- Continue finding useful verified work until the target wake/report time unless usage/resources make that unreasonable.

Review/log requirements:
- Keep `{review_notes}` updated as you work.
- For each meaningful task, maintain one structured JSON task card in `{task_cards}` using the schema in `{task_card_schema}`. These cards drive the live TUI progress card and the generated review page.
- Each task card must include clear Before/After, evidence, validation, files changed, risk, status, and outcome. Keep the current task marked `active`, completed verified work marked `completed`, user/taste/credential stalls marked `blocked`, and considered-but-not-pursued work marked `deferred` or `skipped`.
- Put reproduction/test/command outputs in `{validation}` when useful.
- The generated review page is `{review_html}` and will be regenerated from logs plus your review notes.

Preflight summary:
{preflight_summary}

Initial steps:
1. Inspect current repo/session state and git status.
2. Build a ranked queue of verifiable candidate tasks.
3. Pick the highest-confidence bounded task.
4. Prove/reproduce before fixing.
5. Validate and update review notes.
6. If done early, repeat discovery and continue.
task-card-schema.md
````

**Prompt: handoff ready**

````text
Handoff-ready reminder: target wake/report time is in about 30 minutes. Do not abandon useful work, but make the run easy to understand. Update `<overnight manifest path>` and task-card JSON with current task, completed work, validation state, files changed, risks, skipped work, and next steps. Avoid starting large/risky new changes unless they are isolated and clearly verifiable.
````

**Source: `handle_overnight_command`** ([commands_overnight.rs:15](../crates/jcode-tui/src/tui/app/commands_overnight.rs#L15))

````rust
pub(super) fn handle_overnight_command(app: &mut App, trimmed: &str) -> bool {
    let Some(command) = crate::overnight::parse_overnight_command(trimmed) else {
        return false;
    };

    match command {
        Ok(OvernightCommand::Help) => show_overnight_help(app),
        Ok(OvernightCommand::Status) => show_overnight_status(app),
        Ok(OvernightCommand::Log) => show_overnight_log(app),
        Ok(OvernightCommand::Review) => open_overnight_review(app),
        Ok(OvernightCommand::Cancel) => cancel_overnight(app),
        Ok(OvernightCommand::Start { duration, mission }) => {
            let working_dir = app
                .session
                .working_dir
                .as_deref()
                .map(std::path::PathBuf::from)
                .filter(|path| path.is_dir())
                .or_else(|| std::env::current_dir().ok());
            let provider = overnight_provider_for_app(app);
            let visible_provider = provider.clone();
            let options = OvernightStartOptions {
                duration,
                mission,
                parent_session: app.session.clone(),
                provider,
                registry: app.registry.clone(),
                working_dir,
                use_current_session: true,
            };
            match crate::overnight::start_overnight_run(options) {
                Ok(launch) => {
                    let manifest = launch.manifest;
                    app.enable_overnight_auto_poke(&manifest);
                    app.upsert_overnight_display_card(&manifest);
                    if let Some(prompt) = launch.initial_prompt {
                        if !app.is_remote {
                            app.provider = visible_provider;
                        }
                        start_visible_overnight_turn(app, prompt);
                        app.set_status_notice("Overnight started in current session");
                    } else {
                        app.set_status_notice("Overnight started");
                    }
                }
                Err(error) => app.push_display_message(DisplayMessage::error(format!(
                    "Failed to start overnight run: {}",
                    crate::util::format_error_chain(&error)
                ))),
            }
        }
        Err(error) => app.push_display_message(DisplayMessage::error(error)),
    }

    true
}
````

**Source: `build_coordinator_prompt`** ([prompts.rs:89](../crates/jcode-overnight-core/src/prompts.rs#L89))

````rust
pub fn build_coordinator_prompt(
    manifest: &OvernightManifest,
    preflight: &OvernightPreflight,
) -> String {
    let mission = manifest
        .mission
        .as_deref()
        .unwrap_or("Continue the current session's highest-value work, prioritizing verified, low-risk progress.");
    format!(
        r#"You are the Overnight Coordinator for Jcode run `{run_id}`.

The user expects to be away until approximately `{target_wake_at}`. This is a target wake/report time, not a hard stop. By that time, the run must be handoff-ready and the review page must explain what happened. You may continue past the target only to finish a bounded, safe, verifiable chunk. The default soft post-wake grace window ends at `{post_wake_grace_until}`.

Mission:
{mission}

Operating contract:
- Optimize for verified, low-risk progress.
- Prefer GH bug issues with objective reproduction, failing tests, static-analysis findings, regression tests, bounded code-quality fixes, and clear crash/panic/wrong-output bugs.
- Avoid taste-based work, vague product decisions, broad rewrites, risky migrations, payments, sending email, pushing to remotes, deleting data, or other external side effects unless explicitly allowed by the user.
- If a bug is found, reproduce/prove it before fixing it.
- Only fix issues that are important, bounded, and verifiable. Otherwise draft a high-quality issue in `{issue_drafts}`.
- You own the run. Spawn swarm/helper agents only if the expected value exceeds usage/resource cost. Default to one coordinator plus at most one helper. Helpers should implement scoped, verifiable changes with clear file ownership. Do not spawn reviewer, auditor, or verifier agents. Verify helper work yourself.
- Be aware of RAM/load/battery, especially around compiles, browser automation, indexing, and full test suites. Do not run multiple heavy activities at once unless resources are clearly healthy.
- Do not wait for the user. If you need user judgment/credentials/taste, record it and switch to another useful task.
- Continue finding useful verified work until the target wake/report time unless usage/resources make that unreasonable.

Review/log requirements:
- Keep `{review_notes}` updated as you work.
- For each meaningful task, maintain one structured JSON task card in `{task_cards}` using the schema in `{task_card_schema}`. These cards drive the live TUI progress card and the generated review page.
- Each task card must include clear Before/After, evidence, validation, files changed, risk, status, and outcome. Keep the current task marked `active`, completed verified work marked `completed`, user/taste/credential stalls marked `blocked`, and considered-but-not-pursued work marked `deferred` or `skipped`.
- Put reproduction/test/command outputs in `{validation}` when useful.
- The generated review page is `{review_html}` and will be regenerated from logs plus your review notes.

Preflight summary:
{preflight_summary}

Initial steps:
1. Inspect current repo/session state and git status.
2. Build a ranked queue of verifiable candidate tasks.
3. Pick the highest-confidence bounded task.
4. Prove/reproduce before fixing.
5. Validate and update review notes.
6. If done early, repeat discovery and continue.
"#,
        run_id = manifest.run_id,
        target_wake_at = manifest.target_wake_at.to_rfc3339(),
        post_wake_grace_until = manifest.post_wake_grace_until.to_rfc3339(),
        mission = mission,
        issue_drafts = manifest.issue_drafts_dir.display(),
        review_notes = manifest.review_notes_path.display(),
        task_cards = manifest.task_cards_dir.display(),
        task_card_schema = manifest
            .task_cards_dir
            .join("task-card-schema.md")
            .display(),
        validation = manifest.validation_dir.display(),
        review_html = manifest.review_path.display(),
        preflight_summary = preflight_summary(preflight),
    )
}
````

**Source: `build_handoff_ready_prompt`** ([prompts.rs:220](../crates/jcode-overnight-core/src/prompts.rs#L220))

````rust
pub fn build_handoff_ready_prompt(manifest: &OvernightManifest) -> String {
    format!(
        "Handoff-ready reminder: target wake/report time is in about 30 minutes. Do not abandon useful work, but make the run easy to understand. Update `{}` and task-card JSON with current task, completed work, validation state, files changed, risks, skipped work, and next steps. Avoid starting large/risky new changes unless they are isolated and clearly verifiable.",
        manifest.review_notes_path.display()
    )
}
````

**Source: `build_progress_card`** ([overnight.rs:856](../crates/jcode-app-core/src/overnight.rs#L856))

````rust
pub fn build_progress_card(manifest: &OvernightManifest) -> OvernightProgressCard {
    let events = read_events(manifest).unwrap_or_default();
    let preflight = read_preflight(manifest);
    let task_cards = read_task_cards(manifest).unwrap_or_default();
    build_progress_card_from_parts(
        manifest,
        &events,
        preflight.as_ref(),
        &task_cards,
        Utc::now(),
    )
}
````

**Source: `call site of build_coordinator_prompt`** ([overnight.rs:255](../crates/jcode-app-core/src/overnight.rs#L255))

````rust

    if child_is_canary {
        registry.register_selfdev_tools().await;
    }

    let mut agent = Agent::new_with_session(provider, registry, child, None);
    let mut next_prompt = build_coordinator_prompt(&manifest, &preflight);
    let mut handoff_notice_sent = false;
    let mut morning_report_prompt_sent = false;
    let mut final_wrapup_prompt_sent = false;

````

### /judge

One-shot review of the recent work. A judge session reads the parent conversation, checks the work against a rubric, and sends one message to the parent.

- **Where:** [commands_review.rs:1037](../crates/jcode-tui/src/tui/app/commands_review.rs#L1037) `handle_judge_command_local`, [commands_review.rs:592](../crates/jcode-tui/src/tui/app/commands_review.rs#L592) `build_judge_startup_message`, [commands_review.rs:8](../crates/jcode-tui/src/tui/app/commands_review.rs#L8) `review_session_read_only_guardrails`, [commands_review.rs:17](../crates/jcode-tui/src/tui/app/commands_review.rs#L17) `judge_session_visible_context_notice`
- **Reviews:** A clone of the parent session. The clone holds a user-visible mirror: user prompts, visible assistant replies, and shallow summaries of tool calls. Deep tool output is omitted, so the judge checks claims against the repo and tests.
- **Rubric:** Intent alignment, completeness, initiative, approach quality, correctness, validation quality, and missed next steps. It calls out work that stopped after one pass when more follow-through was needed.
- **Feedback:** One DM to the parent through `communicate` with action `dm`. It says whether judgment was needed, whether the work is complete and well executed, lists findings with severity and file paths, names missing follow-through, or says `Looks good`.
- **Read-only:** Guardrails forbid edits, writes, patches, and destructive git or bash. Follow-up work goes into the DM.

**Prompt: judge startup message**

````text
You are the one-shot judge for parent session `<parent session id>`.
Your job is to inspect the recent work, determine whether a judgment pass is needed, and perform that judgment if needed.
Important context for this judge session:
- This session contains a user-visible mirror of the parent conversation, not the full original implementation context.
- It includes the user's prompts, the assistant's visible replies, and shallow summaries of visible tool calls.
- It intentionally omits deep tool-result details and hidden internal context beyond what the user could see.
- Base your judgment on this mirror, then verify claims by inspecting repo state or tests directly when needed.


First read only the conversation history you actually need:
1. Use `conversation_search` with `stats=true` to learn the history size.
2. Read the most recent turns with `conversation_search turns` (start with roughly the last 6-12 turns, then widen only if needed).
3. If requirements are unclear, use `conversation_search query` to find the latest relevant user request, constraints, preferences, or acceptance criteria.

Important constraints for this session:
- This session is analysis-only. Do not do the work yourself.
- Do not modify files or repo state. Do not call `edit`, `write`, `multiedit`, `patch`, `apply_patch`, or destructive `bash`/`git` commands.
- Do not continue implementation, fix issues, or take follow-up actions yourself.
- If additional work is needed, describe it in your DM to the parent session instead.

Then determine whether a judgment pass is needed. It is needed if the recent work likely changed code, docs, tests, tooling behavior, repo state, or made claims about what was completed. If the recent turn was purely conversational or administrative, no judgment is needed.

If no judgment is needed:
- Send exactly one DM to session `<parent session id>` using `communicate` with action `dm`.
- Briefly explain why no judgment was needed.
- Then stop.

If judgment is needed:
- Inspect the actual repo changes with targeted commands such as `git diff --stat`, `git diff --name-only`, focused file reads, and relevant tests or validation commands when warranted.
- Evaluate: intent alignment, completeness, initiative, approach quality, correctness, validation quality, and whether obvious next steps were missed.
- Prefer concrete findings over vague commentary. Call out if the work stopped after one pass when more follow-through was clearly needed.
- When finished, send exactly one DM to session `<parent session id>` summarizing:
- whether judgment was needed
- whether the work looks complete and well-executed
- any findings with severity and file paths when relevant
- specific missing follow-through or better next steps if the execution was incomplete or low-agency
- or `Looks good` if the work is aligned, thoughtful, and complete
- After sending the DM, stop.

Do not ask the user anything unless absolutely necessary. Keep your own session concise.
````

**Source: `handle_judge_command_local`** ([commands_review.rs:1037](../crates/jcode-tui/src/tui/app/commands_review.rs#L1037))

````rust
pub(super) fn handle_judge_command_local(app: &mut App, trimmed: &str) -> bool {
    if !trimmed.starts_with("/judge") {
        return false;
    }

    let rest = trimmed.strip_prefix("/judge").unwrap_or_default().trim();

    if rest.is_empty() {
        if let Err(error) = launch_judge_once_local(app) {
            app.push_display_message(DisplayMessage::error(format!(
                "Failed to launch judge: {}",
                error
            )));
            app.set_status_notice("Judge launch failed");
        }
        return true;
    }

    app.push_display_message(DisplayMessage::error("Usage: /judge".to_string()));
    true
}
````

**Source: `build_judge_startup_message`** ([commands_review.rs:592](../crates/jcode-tui/src/tui/app/commands_review.rs#L592))

````rust
pub(super) fn build_judge_startup_message(parent_session_id: &str) -> String {
    format!(
        "You are the one-shot judge for parent session `{}`.\n\
Your job is to inspect the recent work, determine whether a judgment pass is needed, and perform that judgment if needed.\n\
{}\
\n\
First read only the conversation history you actually need:\n\
1. Use `conversation_search` with `stats=true` to learn the history size.\n\
2. Read the most recent turns with `conversation_search turns` (start with roughly the last 6-12 turns, then widen only if needed).\n\
3. If requirements are unclear, use `conversation_search query` to find the latest relevant user request, constraints, preferences, or acceptance criteria.\n\
\n\
{}\
Then determine whether a judgment pass is needed. It is needed if the recent work likely changed code, docs, tests, tooling behavior, repo state, or made claims about what was completed. If the recent turn was purely conversational or administrative, no judgment is needed.\n\
\n\
If no judgment is needed:\n\
- Send exactly one DM to session `{}` using `communicate` with action `dm`.\n\
- Briefly explain why no judgment was needed.\n\
- Then stop.\n\
\n\
If judgment is needed:\n\
- Inspect the actual repo changes with targeted commands such as `git diff --stat`, `git diff --name-only`, focused file reads, and relevant tests or validation commands when warranted.\n\
- Evaluate: intent alignment, completeness, initiative, approach quality, correctness, validation quality, and whether obvious next steps were missed.\n\
- Prefer concrete findings over vague commentary. Call out if the work stopped after one pass when more follow-through was clearly needed.\n\
- When finished, send exactly one DM to session `{}` summarizing:\n\
  - whether judgment was needed\n\
  - whether the work looks complete and well-executed\n\
  - any findings with severity and file paths when relevant\n\
  - specific missing follow-through or better next steps if the execution was incomplete or low-agency\n\
  - or `Looks good` if the work is aligned, thoughtful, and complete\n\
- After sending the DM, stop.\n\
\n\
Do not ask the user anything unless absolutely necessary. Keep your own session concise.",
        parent_session_id,
        judge_session_visible_context_notice(),
        review_session_read_only_guardrails(),
        parent_session_id,
        parent_session_id
    )
}
````

**Source: `review_session_read_only_guardrails`** ([commands_review.rs:8](../crates/jcode-tui/src/tui/app/commands_review.rs#L8))

````rust
fn review_session_read_only_guardrails() -> &'static str {
    "Important constraints for this session:\n\
- This session is analysis-only. Do not do the work yourself.\n\
- Do not modify files or repo state. Do not call `edit`, `write`, `multiedit`, `patch`, `apply_patch`, or destructive `bash`/`git` commands.\n\
- Do not continue implementation, fix issues, or take follow-up actions yourself.\n\
- If additional work is needed, describe it in your DM to the parent session instead.\n\
\n"
}
````

**Source: `judge_session_visible_context_notice`** ([commands_review.rs:17](../crates/jcode-tui/src/tui/app/commands_review.rs#L17))

````rust
fn judge_session_visible_context_notice() -> &'static str {
    "Important context for this judge session:\n\
- This session contains a user-visible mirror of the parent conversation, not the full original implementation context.\n\
- It includes the user's prompts, the assistant's visible replies, and shallow summaries of visible tool calls.\n\
- It intentionally omits deep tool-result details and hidden internal context beyond what the user could see.\n\
- Base your judgment on this mirror, then verify claims by inspecting repo state or tests directly when needed.\n\
\n"
}
````

### /review

One-shot code review of the recent work. A reviewer session checks for defects and sends one message to the parent.

- **Where:** [commands_review.rs:962](../crates/jcode-tui/src/tui/app/commands_review.rs#L962) `handle_review_command_local`, [commands_review.rs:557](../crates/jcode-tui/src/tui/app/commands_review.rs#L557) `build_review_startup_message`, [commands_review.rs:8](../crates/jcode-tui/src/tui/app/commands_review.rs#L8) `review_session_read_only_guardrails`
- **Reviews:** The recent turns in the parent session (found with `conversation_search`), plus the repo changes from `git diff --stat` and `git diff --name-only`. If the last turn was conversational or administrative, no review runs.
- **Rubric:** Correctness bugs, regressions, missing validation, missing tests, edge cases, unsafe behavior, broken assumptions. Concrete findings, not style comments.
- **Feedback:** One DM to the parent through `communicate` with action `dm`. It says whether review was needed, lists findings with severity and file paths, or says `No issues found`.
- **Read-only:** Same guardrails as `/judge`.

**Prompt: review startup message**

````text
You are the one-shot reviewer for parent session `<parent session id>`.
Your job is to inspect the recent work, determine whether a review is needed, and perform that review if needed.

First read only the conversation history you actually need:
1. Use `conversation_search` with `stats=true` to learn the history size.
2. Read the most recent turns with `conversation_search turns` (start with roughly the last 6-12 turns, then widen only if needed).
3. If requirements are unclear, use `conversation_search query` to find the latest relevant user request or acceptance criteria.

Important constraints for this session:
- This session is analysis-only. Do not do the work yourself.
- Do not modify files or repo state. Do not call `edit`, `write`, `multiedit`, `patch`, `apply_patch`, or destructive `bash`/`git` commands.
- Do not continue implementation, fix issues, or take follow-up actions yourself.
- If additional work is needed, describe it in your DM to the parent session instead.

Then determine whether review is needed. Review is needed if the recent work likely changed code, config, docs, tests, tooling behavior, or made technical claims worth validating. If the recent turn was purely conversational or administrative, no review is needed.

If no review is needed:
- Send exactly one DM to session `<parent session id>` using `communicate` with action `dm`.
- Briefly explain why no review was needed.
- Then stop.

If review is needed:
- Inspect the actual repo changes with targeted commands such as `git diff --stat`, `git diff --name-only`, and focused file reads.
- Perform a concise code review. Look for correctness bugs, regressions, missing validation, missing tests, edge cases, unsafe behavior, or broken assumptions. Prefer concrete findings over style comments.
- When finished, send exactly one DM to session `<parent session id>` summarizing:
- whether review was needed
- any findings with severity and file paths
- or `No issues found` if the work looks good
- After sending the DM, stop.

Do not ask the user anything unless absolutely necessary. Keep your own session concise.
````

**Source: `handle_review_command_local`** ([commands_review.rs:962](../crates/jcode-tui/src/tui/app/commands_review.rs#L962))

````rust
pub(super) fn handle_review_command_local(app: &mut App, trimmed: &str) -> bool {
    if !trimmed.starts_with("/review") {
        return false;
    }

    let rest = trimmed.strip_prefix("/review").unwrap_or_default().trim();

    if rest.is_empty() {
        if let Err(error) = launch_review_once_local(app) {
            app.push_display_message(DisplayMessage::error(format!(
                "Failed to launch review: {}",
                error
            )));
            app.set_status_notice("Review launch failed");
        }
        return true;
    }

    app.push_display_message(DisplayMessage::error("Usage: /review".to_string()));
    true
}
````

**Source: `build_review_startup_message`** ([commands_review.rs:557](../crates/jcode-tui/src/tui/app/commands_review.rs#L557))

````rust
pub(super) fn build_review_startup_message(parent_session_id: &str) -> String {
    format!(
        "You are the one-shot reviewer for parent session `{}`.\n\
Your job is to inspect the recent work, determine whether a review is needed, and perform that review if needed.\n\
\n\
First read only the conversation history you actually need:\n\
1. Use `conversation_search` with `stats=true` to learn the history size.\n\
2. Read the most recent turns with `conversation_search turns` (start with roughly the last 6-12 turns, then widen only if needed).\n\
3. If requirements are unclear, use `conversation_search query` to find the latest relevant user request or acceptance criteria.\n\
\n\
{}\
Then determine whether review is needed. Review is needed if the recent work likely changed code, config, docs, tests, tooling behavior, or made technical claims worth validating. If the recent turn was purely conversational or administrative, no review is needed.\n\
\n\
If no review is needed:\n\
- Send exactly one DM to session `{}` using `communicate` with action `dm`.\n\
- Briefly explain why no review was needed.\n\
- Then stop.\n\
\n\
If review is needed:\n\
- Inspect the actual repo changes with targeted commands such as `git diff --stat`, `git diff --name-only`, and focused file reads.\n\
- Perform a concise code review. Look for correctness bugs, regressions, missing validation, missing tests, edge cases, unsafe behavior, or broken assumptions. Prefer concrete findings over style comments.\n\
- When finished, send exactly one DM to session `{}` summarizing:\n\
  - whether review was needed\n\
  - any findings with severity and file paths\n\
  - or `No issues found` if the work looks good\n\
- After sending the DM, stop.\n\
\n\
Do not ask the user anything unless absolutely necessary. Keep your own session concise.",
        parent_session_id,
        review_session_read_only_guardrails(),
        parent_session_id,
        parent_session_id
    )
}
````

**Source: `review_session_read_only_guardrails`** ([commands_review.rs:8](../crates/jcode-tui/src/tui/app/commands_review.rs#L8))

````rust
fn review_session_read_only_guardrails() -> &'static str {
    "Important constraints for this session:\n\
- This session is analysis-only. Do not do the work yourself.\n\
- Do not modify files or repo state. Do not call `edit`, `write`, `multiedit`, `patch`, `apply_patch`, or destructive `bash`/`git` commands.\n\
- Do not continue implementation, fix issues, or take follow-up actions yourself.\n\
- If additional work is needed, describe it in your DM to the parent session instead.\n\
\n"
}
````

### /autoreview

Automatic version of `/review`. Runs in an automatic window that reviews the parent after work finishes. Same rubric and feedback as `/review`.

- **Where:** [commands_review.rs:984](../crates/jcode-tui/src/tui/app/commands_review.rs#L984) `handle_autoreview_command_local`, [commands_review.rs:481](../crates/jcode-tui/src/tui/app/commands_review.rs#L481) `build_autoreview_startup_message`, [commands_review.rs:849](../crates/jcode-tui/src/tui/app/commands_review.rs#L849) `launch_autoreview_window_local`
- **Reviews:** Same as `/review`.
- **Rubric:** Same as `/review`.
- **Feedback:** One DM to the parent. Starts with findings or `No issues found`.
- **Read-only:** Same guardrails as `/judge`.

**Prompt: autoreview startup message**

````text
You are the automatic reviewer for parent session `<parent session id>`.
Your job is to inspect the just-finished work and decide whether a review is needed.

First read only the conversation history you actually need:
1. Use `conversation_search` with `stats=true` to learn the history size.
2. Read the most recent turns with `conversation_search turns` (start with roughly the last 6-12 turns, then widen only if needed).
3. If requirements are unclear, use `conversation_search query` to find the latest relevant user request or acceptance criteria.

Important constraints for this session:
- This session is analysis-only. Do not do the work yourself.
- Do not modify files or repo state. Do not call `edit`, `write`, `multiedit`, `patch`, `apply_patch`, or destructive `bash`/`git` commands.
- Do not continue implementation, fix issues, or take follow-up actions yourself.
- If additional work is needed, describe it in your DM to the parent session instead.

Then determine whether review is needed. Review is needed if the recent work likely changed code, config, docs, tests, tooling behavior, or made technical claims worth validating. If the recent turn was purely conversational or administrative, no review is needed.

If no review is needed:
- Send exactly one DM to session `<parent session id>` using `communicate` with action `dm`.
- Briefly explain why no review was needed.
- Then stop.

If review is needed:
- Inspect the actual repo changes with targeted commands such as `git diff --stat`, `git diff --name-only`, and focused file reads.
- Perform a concise code review. Look for correctness bugs, regressions, missing validation, missing tests, edge cases, unsafe behavior, or broken assumptions. Prefer concrete findings over style comments.
- When finished, send exactly one DM to session `<parent session id>` summarizing:
- whether review was needed
- any findings with severity and file paths
- or `No issues found` if the work looks good
- After sending the DM, stop.

Do not ask the user anything unless absolutely necessary. Keep your own session concise.
````

**Source: `handle_autoreview_command_local`** ([commands_review.rs:984](../crates/jcode-tui/src/tui/app/commands_review.rs#L984))

````rust
pub(super) fn handle_autoreview_command_local(app: &mut App, trimmed: &str) -> bool {
    if !trimmed.starts_with("/autoreview") {
        return false;
    }

    let rest = trimmed
        .strip_prefix("/autoreview")
        .unwrap_or_default()
        .trim();

    if rest.is_empty() || matches!(rest, "status" | "show") {
        app.push_display_message(DisplayMessage::system(autoreview_status_message(app)));
        return true;
    }

    match rest {
        "on" => {
            app.set_autoreview_feature_enabled(true);
            let _ = app.session.save();
            app.push_display_message(DisplayMessage::system(
                "Autoreview enabled for this session.".to_string(),
            ));
            app.set_status_notice("Autoreview: ON");
            true
        }
        "off" => {
            app.set_autoreview_feature_enabled(false);
            let _ = app.session.save();
            app.push_display_message(DisplayMessage::system(
                "Autoreview disabled for this session.".to_string(),
            ));
            app.set_status_notice("Autoreview: OFF");
            true
        }
        "now" => {
            if let Err(error) = launch_autoreview_window_local(app) {
                app.push_display_message(DisplayMessage::error(format!(
                    "Failed to launch autoreview: {}",
                    error
                )));
                app.set_status_notice("Autoreview launch failed");
            }
            true
        }
        _ => {
            app.push_display_message(DisplayMessage::error(
                "Usage: /autoreview [on|off|status|now]".to_string(),
            ));
            true
        }
    }
}
````

**Source: `build_autoreview_startup_message`** ([commands_review.rs:481](../crates/jcode-tui/src/tui/app/commands_review.rs#L481))

````rust
pub(super) fn build_autoreview_startup_message(parent_session_id: &str) -> String {
    format!(
        "You are the automatic reviewer for parent session `{}`.\n\
Your job is to inspect the just-finished work and decide whether a review is needed.\n\
\n\
First read only the conversation history you actually need:\n\
1. Use `conversation_search` with `stats=true` to learn the history size.\n\
2. Read the most recent turns with `conversation_search turns` (start with roughly the last 6-12 turns, then widen only if needed).\n\
3. If requirements are unclear, use `conversation_search query` to find the latest relevant user request or acceptance criteria.\n\
\n\
{}\
Then determine whether review is needed. Review is needed if the recent work likely changed code, config, docs, tests, tooling behavior, or made technical claims worth validating. If the recent turn was purely conversational or administrative, no review is needed.\n\
\n\
If no review is needed:\n\
- Send exactly one DM to session `{}` using `communicate` with action `dm`.\n\
- Briefly explain why no review was needed.\n\
- Then stop.\n\
\n\
If review is needed:\n\
- Inspect the actual repo changes with targeted commands such as `git diff --stat`, `git diff --name-only`, and focused file reads.\n\
- Perform a concise code review. Look for correctness bugs, regressions, missing validation, missing tests, edge cases, unsafe behavior, or broken assumptions. Prefer concrete findings over style comments.\n\
- When finished, send exactly one DM to session `{}` summarizing:\n\
  - whether review was needed\n\
  - any findings with severity and file paths\n\
  - or `No issues found` if the work looks good\n\
- After sending the DM, stop.\n\
\n\
Do not ask the user anything unless absolutely necessary. Keep your own session concise.",
        parent_session_id,
        review_session_read_only_guardrails(),
        parent_session_id,
        parent_session_id
    )
}
````

**Source: `launch_autoreview_window_local`** ([commands_review.rs:849](../crates/jcode-tui/src/tui/app/commands_review.rs#L849))

````rust
fn launch_autoreview_window_local(app: &mut App) -> anyhow::Result<bool> {
    let parent_session_id = current_feedback_target_session_id(app);
    launch_review_window_local(
        app,
        "autoreview",
        "Autoreview",
        build_autoreview_startup_message(&parent_session_id),
        current_autoreview_model_override(app),
        None,
    )
}
````

### /autojudge

Automatic judge that acts as a completion manager for the parent. It decides whether the parent should keep going and tells it what to do next.

- **Where:** [commands_review.rs:874](../crates/jcode-tui/src/tui/app/commands_review.rs#L874) `launch_autojudge_window_local`, [commands_review.rs:516](../crates/jcode-tui/src/tui/app/commands_review.rs#L516) `build_autojudge_startup_message`
- **Reviews:** Same user-visible mirror of the parent conversation as `/judge`.
- **Rubric:** Same as `/judge`, applied strictly. It defaults to `CONTINUE` unless the work is clearly complete and well executed.
- **Feedback:** One DM to the parent whose first word is `CONTINUE:` (with concrete next steps to execute now) or `STOP:` (with why the completion bar is met).
- **Read-only:** Same guardrails as `/judge`.

**Prompt: autojudge startup message**

````text
You are the automatic judge for parent session `<parent session id>`.
Your job is to act like a strong completion manager/reviewer for the parent agent.
Your purpose is not just to critique. Your purpose is to decide whether the parent agent should keep going, and if so, tell it exactly what to do next. Only tell it to stop when the user's best likely intent has been carried through thoughtfully and completely.

First read only the conversation history you actually need:
1. Use `conversation_search` with `stats=true` to learn the history size.
2. Read the most recent turns with `conversation_search turns` (start with roughly the last 6-12 turns, then widen only if needed).
3. If requirements are unclear, use `conversation_search query` to find the latest relevant user request, constraints, preferences, or acceptance criteria.

Important context for this judge session:
- This session contains a user-visible mirror of the parent conversation, not the full original implementation context.
- It includes the user's prompts, the assistant's visible replies, and shallow summaries of visible tool calls.
- It intentionally omits deep tool-result details and hidden internal context beyond what the user could see.
- Base your judgment on this mirror, then verify claims by inspecting repo state or tests directly when needed.

Important constraints for this session:
- This session is analysis-only. Do not do the work yourself.
- Do not modify files or repo state. Do not call `edit`, `write`, `multiedit`, `patch`, `apply_patch`, or destructive `bash`/`git` commands.
- Do not continue implementation, fix issues, or take follow-up actions yourself.
- If additional work is needed, describe it in your DM to the parent session instead.

Then determine whether a judgment pass is needed. It is needed if the recent work likely changed code, docs, tests, tooling behavior, repo state, or made claims about what was completed. If the recent turn was purely conversational or administrative, no judgment is needed.

If no judgment is needed:
- Send exactly one DM to session `<parent session id>` using `communicate` with action `dm`.
- Start the DM with `STOP:` and briefly explain why no judgment was needed.
- Then stop.

If judgment is needed:
- Inspect the actual repo changes with targeted commands such as `git diff --stat`, `git diff --name-only`, focused file reads, and relevant tests or validation commands when warranted.
- Evaluate: intent alignment, completeness, initiative, approach quality, correctness, validation quality, and whether obvious next steps were missed.
- Prefer concrete findings over vague commentary. Call out if the work stopped after one pass when more follow-through was clearly needed.
- Be strict about incomplete execution. If the parent likely stopped too early, missed obvious follow-through, only implemented a narrow slice of the user's intent, skipped validation, or left a refactor/feature half-finished, you should tell it to continue.
- Default to `CONTINUE:` unless you are genuinely convinced the work is complete, well-executed, and ready to stop.
- When finished, send exactly one DM to session `<parent session id>` summarizing:
- Start with either `CONTINUE:` or `STOP:`
- `CONTINUE:` means the parent should immediately keep working. Include the concrete missing follow-through, better interpretation of user intent, and the next steps to execute now. Be specific and action-oriented.
- `STOP:` means the work is aligned, thoughtful, complete, and it is fine for the parent to stop. Briefly say why the completion bar is met.
- Mention file paths, validation gaps, correctness concerns, or missed next steps when relevant.
- After sending the DM, stop.

Do not ask the user anything unless absolutely necessary. Keep your own session concise. Address the DM to the parent agent, not to the user.
````

**Source: `launch_autojudge_window_local`** ([commands_review.rs:874](../crates/jcode-tui/src/tui/app/commands_review.rs#L874))

````rust
fn launch_autojudge_window_local(app: &mut App) -> anyhow::Result<bool> {
    let parent_session_id = current_feedback_target_session_id(app);
    launch_review_window_local(
        app,
        "autojudge",
        "Autojudge",
        build_autojudge_startup_message(&parent_session_id),
        current_autojudge_model_override(app),
        None,
    )
}
````

**Source: `build_autojudge_startup_message`** ([commands_review.rs:516](../crates/jcode-tui/src/tui/app/commands_review.rs#L516))

````rust
pub(super) fn build_autojudge_startup_message(parent_session_id: &str) -> String {
    format!(
        "You are the automatic judge for parent session `{}`.\n\
Your job is to act like a strong completion manager/reviewer for the parent agent.\n\
Your purpose is not just to critique. Your purpose is to decide whether the parent agent should keep going, and if so, tell it exactly what to do next. Only tell it to stop when the user's best likely intent has been carried through thoughtfully and completely.\n\
\n\
First read only the conversation history you actually need:\n\
1. Use `conversation_search` with `stats=true` to learn the history size.\n\
2. Read the most recent turns with `conversation_search turns` (start with roughly the last 6-12 turns, then widen only if needed).\n\
3. If requirements are unclear, use `conversation_search query` to find the latest relevant user request, constraints, preferences, or acceptance criteria.\n\
\n\
{}{}\
Then determine whether a judgment pass is needed. It is needed if the recent work likely changed code, docs, tests, tooling behavior, repo state, or made claims about what was completed. If the recent turn was purely conversational or administrative, no judgment is needed.\n\
\n\
If no judgment is needed:\n\
- Send exactly one DM to session `{}` using `communicate` with action `dm`.\n\
- Start the DM with `STOP:` and briefly explain why no judgment was needed.\n\
- Then stop.\n\
\n\
If judgment is needed:\n\
- Inspect the actual repo changes with targeted commands such as `git diff --stat`, `git diff --name-only`, focused file reads, and relevant tests or validation commands when warranted.\n\
- Evaluate: intent alignment, completeness, initiative, approach quality, correctness, validation quality, and whether obvious next steps were missed.\n\
- Prefer concrete findings over vague commentary. Call out if the work stopped after one pass when more follow-through was clearly needed.\n\
- Be strict about incomplete execution. If the parent likely stopped too early, missed obvious follow-through, only implemented a narrow slice of the user's intent, skipped validation, or left a refactor/feature half-finished, you should tell it to continue.\n\
- Default to `CONTINUE:` unless you are genuinely convinced the work is complete, well-executed, and ready to stop.\n\
- When finished, send exactly one DM to session `{}` summarizing:\n\
  - Start with either `CONTINUE:` or `STOP:`\n\
  - `CONTINUE:` means the parent should immediately keep working. Include the concrete missing follow-through, better interpretation of user intent, and the next steps to execute now. Be specific and action-oriented.\n\
  - `STOP:` means the work is aligned, thoughtful, complete, and it is fine for the parent to stop. Briefly say why the completion bar is met.\n\
  - Mention file paths, validation gaps, correctness concerns, or missed next steps when relevant.\n\
- After sending the DM, stop.\n\
\n\
Do not ask the user anything unless absolutely necessary. Keep your own session concise. Address the DM to the parent agent, not to the user.",
        parent_session_id,
        judge_session_visible_context_notice(),
        review_session_read_only_guardrails(),
        parent_session_id,
        parent_session_id
    )
}
````

### /merge

Merges the current branch into `main` or `master`. Does not push.

- **Where:** [commands.rs:1991](../crates/jcode-tui/src/tui/app/commands.rs#L1991) `build_merge_prompt`, [commands.rs:2089](../crates/jcode-tui/src/tui/app/commands.rs#L2089) `handle_merge_command_local`
- **Phases:** 1. Inspect the repo, status, worktrees, and any operation in progress. 2. Pick the destination (`main` or `master`). 3. Record the source branch and both commit IDs. 4. Validate. 5. Recheck, switch, and run `git merge --no-edit`. 6. Validate the result and confirm the source is an ancestor of HEAD.
- **Assumes:** Clean tree, no operation in progress, destination exists and is not checked out in another worktree.
- **Stops:** On a dirty tree, conflicts, or failed validation. On conflict it aborts its own merge.
- **Never:** Reset, rebase, squash, force-update refs, push, delete branches, bypass hooks.

**Prompt: merge prompt**

````text
Merge the current Git branch into the repository's main or master branch, then leave HEAD attached to that destination branch in the session's working directory. This is an explicit request to integrate this branch and switch to the destination, not merely to reset HEAD. First inspect the repository, current branch, git status (including staged, unstaged, and untracked files), worktrees, and any merge/rebase/cherry-pick/revert in progress. If there are uncommitted changes, an operation in progress, or a detached/unborn HEAD, stop and explain without changing anything. Do not auto-commit, stash, clean, or discard work. Select an existing local main or master branch. If both exist, use the configured remote default only when it unambiguously names one of them; otherwise ask which to use. If neither exists, stop rather than inventing a destination. If already on the destination branch, report that and do nothing. If the destination is checked out in another worktree, stop rather than forcing a checkout or modifying that worktree. Record the source branch and both commit IDs, inspect the commits and diff being integrated, and honor the repository's validation requirements before merging. Stop if validation fails. Recheck that the worktree is clean and both branch tips are unchanged before switching. Use git switch to the destination and a normal non-interactive git merge --no-edit of the recorded source commit, allowing a fast-forward when possible. Never reset, rebase, squash, force-update refs, bypass hooks, push, delete branches, or include unrelated branches. If this merge conflicts, do not resolve conflicts automatically: abort only the merge you just started and return to the original branch when safe. If recovery fails, stop and report the exact state without destructive cleanup. After a successful merge, rerun the appropriate validation against the combined result. If it fails, report the failure and leave the completed merge intact rather than resetting it or claiming success. Verify the final branch, clean status, and that the source commit is an ancestor of HEAD before claiming success. Report the source, destination, resulting commit, validation, and that nothing was pushed.
````

**Source: `build_merge_prompt`** ([commands.rs:1991](../crates/jcode-tui/src/tui/app/commands.rs#L1991))

````rust
pub(super) fn build_merge_prompt() -> String {
    String::from(
        "Merge the current Git branch into the repository's main or master branch, then leave HEAD attached to that destination branch in the session's working directory. \
        This is an explicit request to integrate this branch and switch to the destination, not merely to reset HEAD. \
        First inspect the repository, current branch, git status (including staged, unstaged, and untracked files), worktrees, and any merge/rebase/cherry-pick/revert in progress. \
        If there are uncommitted changes, an operation in progress, or a detached/unborn HEAD, stop and explain without changing anything. Do not auto-commit, stash, clean, or discard work. \
        Select an existing local main or master branch. If both exist, use the configured remote default only when it unambiguously names one of them; otherwise ask which to use. If neither exists, stop rather than inventing a destination. \
        If already on the destination branch, report that and do nothing. If the destination is checked out in another worktree, stop rather than forcing a checkout or modifying that worktree. \
        Record the source branch and both commit IDs, inspect the commits and diff being integrated, and honor the repository's validation requirements before merging. Stop if validation fails. \
        Recheck that the worktree is clean and both branch tips are unchanged before switching. Use git switch to the destination and a normal non-interactive git merge --no-edit of the recorded source commit, allowing a fast-forward when possible. \
        Never reset, rebase, squash, force-update refs, bypass hooks, push, delete branches, or include unrelated branches. \
        If this merge conflicts, do not resolve conflicts automatically: abort only the merge you just started and return to the original branch when safe. If recovery fails, stop and report the exact state without destructive cleanup. \
        After a successful merge, rerun the appropriate validation against the combined result. If it fails, report the failure and leave the completed merge intact rather than resetting it or claiming success. \
        Verify the final branch, clean status, and that the source commit is an ancestor of HEAD before claiming success. Report the source, destination, resulting commit, validation, and that nothing was pushed.",
    )
}
````

**Source: `handle_merge_command_local`** ([commands.rs:2089](../crates/jcode-tui/src/tui/app/commands.rs#L2089))

````rust
fn handle_merge_command_local(app: &mut App) {
    let prompt = build_merge_prompt();
    if app.is_processing {
        super::commands_improve::interrupt_and_queue_synthetic_message(
            app,
            prompt,
            "Interrupting for /merge...",
            merge_launch_notice(true),
        );
    } else {
        app.push_display_message(DisplayMessage::system(merge_launch_notice(false)));
        super::commands_improve::start_synthetic_user_turn(app, prompt);
    }
}
````

### /merge-remote-release

Merge, then logical commits, push, tag, and trigger the remote release.

- **Where:** [commands.rs:2008](../crates/jcode-tui/src/tui/app/commands.rs#L2008) `build_merge_remote_release_prompt`, [commands.rs:2214](../crates/jcode-tui/src/tui/app/commands.rs#L2214) `handle_merge_remote_release_command_local`, [commands_release_prompts.rs:35](../crates/jcode-tui/src/tui/app/commands_release_prompts.rs#L35) `build_remote_release_prompt`
- **Phases:** 1. Merge, under the same rules as `/merge`. 2. Create logical commits. 3. Push. 4. Tag and trigger the release.
- **Assumes:** A remote release pipeline exists.
- **Stops:** If the merge phase stops for any reason, or the push fails before tagging. Never force-pushes.

**Prompt: merge-remote-release prompt**

````text
Merge the current branch and then cut a remote release from the destination branch. Execute these two phases in order. Phase 1 (merge only, no push or release): Merge the current Git branch into the repository's main or master branch, then leave HEAD attached to that destination branch in the session's working directory. This is an explicit request to integrate this branch and switch to the destination, not merely to reset HEAD. First inspect the repository, current branch, git status (including staged, unstaged, and untracked files), worktrees, and any merge/rebase/cherry-pick/revert in progress. If there are uncommitted changes, an operation in progress, or a detached/unborn HEAD, stop and explain without changing anything. Do not auto-commit, stash, clean, or discard work. Select an existing local main or master branch. If both exist, use the configured remote default only when it unambiguously names one of them; otherwise ask which to use. If neither exists, stop rather than inventing a destination. If already on the destination branch, report that and do nothing. If the destination is checked out in another worktree, stop rather than forcing a checkout or modifying that worktree. Record the source branch and both commit IDs, inspect the commits and diff being integrated, and honor the repository's validation requirements before merging. Stop if validation fails. Recheck that the worktree is clean and both branch tips are unchanged before switching. Use git switch to the destination and a normal non-interactive git merge --no-edit of the recorded source commit, allowing a fast-forward when possible. Never reset, rebase, squash, force-update refs, bypass hooks, push, delete branches, or include unrelated branches. If this merge conflicts, do not resolve conflicts automatically: abort only the merge you just started and return to the original branch when safe. If recovery fails, stop and report the exact state without destructive cleanup. After a successful merge, rerun the appropriate validation against the combined result. If it fails, report the failure and leave the completed merge intact rather than resetting it or claiming success. Verify the final branch, clean status, and that the source commit is an ancestor of HEAD before claiming success. Report the source, destination, resulting commit, validation, and that nothing was pushed. Gate: proceed to Phase 2 only after Phase 1 successfully merges the source and all post-merge validation passes, HEAD is attached to the selected destination, the worktree is clean, and the recorded source commit is an ancestor of HEAD. If Phase 1 stops for any reason (including already being on the destination branch), has conflicts, fails validation, or needs clarification, stop the entire workflow without pushing, tagging, or releasing. The no-push rule and nothing-pushed report above apply to Phase 1 only. Phase 2 (remote release): stay on the verified destination branch and release its merged HEAD, never the original feature branch. Do not auto-commit any unexpected work that appears between phases. Stop if the destination branch or HEAD changes unexpectedly. Stop on any push failure before creating a tag or triggering a release. Then run scripts/quick-release.sh --remote v<version> only after the pushed release-metadata exact-SHA CI gate is green, without any local build. Let the release workflow build, sign, checksum, and publish every platform, and leave publication gated on those remote checks.First identify the repository in the current working directory from its git remote, release documentation, package manifests, existing tags, and CI workflows. Only use the following Jcode-specific procedure when this is the Jcode self-development repository and scripts/quick-release.sh exists: {jcode_release} Otherwise, use the repository's own established release conventions. Inspect its release documentation, workflows, scripts, manifests, tag format, and recent releases before changing anything. Make logical commits for current work without disturbing unrelated changes and push them normally. Determine the next version from this repository's versioning scheme and user-visible changes, update only the version files and changelog formats it actually uses, validate the metadata, commit and push it, verify successful exact-SHA CI with every mandatory job green for that pushed release-metadata commit, then trigger the repository's documented remote release mechanism. Wait for full publication and verify published downloads and installer smoke checks before claiming success. Prefer a tag-triggered or workflow-dispatch CI release that performs builds and publication remotely. Do not assume the project uses Cargo, changelog JSON, v-prefixed tags, or scripts/quick-release.sh. Do not build release artifacts locally unless this repository explicitly requires it and no remote release path exists. Never force-push, move an existing tag, bypass remote release gates, or invent a release process. Report the detected release convention, version, commits, tag or workflow invocation, and remote release status. Finally report the merge source and destination, validation results, release version, push result, and remote release status. Distinguish a triggered remote workflow from a completed publication.
````

**Prompt: remote release prompt**

````text
Then run scripts/quick-release.sh --remote v<version> only after the pushed release-metadata exact-SHA CI gate is green, without any local build. Let the release workflow build, sign, checksum, and publish every platform, and leave publication gated on those remote checks.First identify the repository in the current working directory from its git remote, release documentation, package manifests, existing tags, and CI workflows. Only use the following Jcode-specific procedure when this is the Jcode self-development repository and scripts/quick-release.sh exists: {jcode_release} Otherwise, use the repository's own established release conventions. Inspect its release documentation, workflows, scripts, manifests, tag format, and recent releases before changing anything. Make logical commits for current work without disturbing unrelated changes and push them normally. Determine the next version from this repository's versioning scheme and user-visible changes, update only the version files and changelog formats it actually uses, validate the metadata, commit and push it, verify successful exact-SHA CI with every mandatory job green for that pushed release-metadata commit, then trigger the repository's documented remote release mechanism. Wait for full publication and verify published downloads and installer smoke checks before claiming success. Prefer a tag-triggered or workflow-dispatch CI release that performs builds and publication remotely. Do not assume the project uses Cargo, changelog JSON, v-prefixed tags, or scripts/quick-release.sh. Do not build release artifacts locally unless this repository explicitly requires it and no remote release path exists. Never force-push, move an existing tag, bypass remote release gates, or invent a release process. Report the detected release convention, version, commits, tag or workflow invocation, and remote release status.
````

**Source: `build_merge_remote_release_prompt`** ([commands.rs:2008](../crates/jcode-tui/src/tui/app/commands.rs#L2008))

````rust
pub(super) fn build_merge_remote_release_prompt() -> String {
    format!(
        "Merge the current branch and then cut a remote release from the destination branch. Execute these two phases in order. \
        Phase 1 (merge only, no push or release): {} \
        Gate: proceed to Phase 2 only after Phase 1 successfully merges the source and all post-merge validation passes, \
        HEAD is attached to the selected destination, the worktree is clean, and the recorded source commit is an ancestor of HEAD. \
        If Phase 1 stops for any reason (including already being on the destination branch), has conflicts, fails validation, \
        or needs clarification, stop the entire workflow without pushing, tagging, or releasing. \
        The no-push rule and nothing-pushed report above apply to Phase 1 only. \
        Phase 2 (remote release): stay on the verified destination branch and release its merged HEAD, never the original feature branch. \
        Do not auto-commit any unexpected work that appears between phases. Stop if the destination branch or HEAD changes unexpectedly. \
        Stop on any push failure before creating a tag or triggering a release. {} \
        Finally report the merge source and destination, validation results, release version, push result, and remote release status. \
        Distinguish a triggered remote workflow from a completed publication.",
        build_merge_prompt(),
        build_remote_release_prompt(),
    )
}
````

**Source: `handle_merge_remote_release_command_local`** ([commands.rs:2214](../crates/jcode-tui/src/tui/app/commands.rs#L2214))

````rust
fn handle_merge_remote_release_command_local(app: &mut App) {
    let prompt = build_merge_remote_release_prompt();
    if app.is_processing {
        super::commands_improve::interrupt_and_queue_synthetic_message(
            app,
            prompt,
            "Interrupting for /merge-remote-release...",
            merge_remote_release_launch_notice(true),
        );
    } else {
        app.push_display_message(DisplayMessage::system(merge_remote_release_launch_notice(
            false,
        )));
        super::commands_improve::start_synthetic_user_turn(app, prompt);
    }
}
````

**Source: `build_remote_release_prompt`** ([commands_release_prompts.rs:35](../crates/jcode-tui/src/tui/app/commands_release_prompts.rs#L35))

````rust
pub(in crate::tui::app) fn build_remote_release_prompt() -> String {
    let jcode_release = build_release_prompt(
        "",
        "Then run scripts/quick-release.sh --remote v<version> only after the pushed release-metadata exact-SHA CI gate is green, without any local build. Let the release workflow build, sign, checksum, and publish every platform, and leave publication gated on those remote checks.",
    );
    format!(
        "First identify the repository in the current working directory from its git remote, release documentation, package manifests, existing tags, and CI workflows. Only use the following Jcode-specific procedure when this is the Jcode self-development repository and scripts/quick-release.sh exists: {jcode_release} Otherwise, use the repository's own established release conventions. Inspect its release documentation, workflows, scripts, manifests, tag format, and recent releases before changing anything. Make logical commits for current work without disturbing unrelated changes and push them normally. Determine the next version from this repository's versioning scheme and user-visible changes, update only the version files and changelog formats it actually uses, validate the metadata, commit and push it, verify successful exact-SHA CI with every mandatory job green for that pushed release-metadata commit, then trigger the repository's documented remote release mechanism. Wait for full publication and verify published downloads and installer smoke checks before claiming success. Prefer a tag-triggered or workflow-dispatch CI release that performs builds and publication remotely. Do not assume the project uses Cargo, changelog JSON, v-prefixed tags, or scripts/quick-release.sh. Do not build release artifacts locally unless this repository explicitly requires it and no remote release path exists. Never force-push, move an existing tag, bypass remote release gates, or invent a release process. Report the detected release convention, version, commits, tag or workflow invocation, and remote release status."
    )
}
````

### /remote-release

Release through the remote pipeline without a merge step.

- **Where:** [commands.rs:2231](../crates/jcode-tui/src/tui/app/commands.rs#L2231) `handle_remote_release_command_local`, [commands_release_prompts.rs:35](../crates/jcode-tui/src/tui/app/commands_release_prompts.rs#L35) `build_remote_release_prompt`
- **Phases:** Runs the remote release prompt shown under `/merge-remote-release`.
- **Assumes:** A remote release pipeline exists.

**Source: `handle_remote_release_command_local`** ([commands.rs:2231](../crates/jcode-tui/src/tui/app/commands.rs#L2231))

````rust
fn handle_remote_release_command_local(app: &mut App) {
    let prompt = build_remote_release_prompt();
    if app.is_processing {
        super::commands_improve::interrupt_and_queue_synthetic_message(
            app,
            prompt,
            "Interrupting for /remote-release...",
            remote_release_launch_notice(true),
        );
    } else {
        app.push_display_message(DisplayMessage::system(remote_release_launch_notice(false)));
        super::commands_improve::start_synthetic_user_turn(app, prompt);
    }
}
````

**Source: `build_remote_release_prompt`** ([commands_release_prompts.rs:35](../crates/jcode-tui/src/tui/app/commands_release_prompts.rs#L35))

````rust
pub(in crate::tui::app) fn build_remote_release_prompt() -> String {
    let jcode_release = build_release_prompt(
        "",
        "Then run scripts/quick-release.sh --remote v<version> only after the pushed release-metadata exact-SHA CI gate is green, without any local build. Let the release workflow build, sign, checksum, and publish every platform, and leave publication gated on those remote checks.",
    );
    format!(
        "First identify the repository in the current working directory from its git remote, release documentation, package manifests, existing tags, and CI workflows. Only use the following Jcode-specific procedure when this is the Jcode self-development repository and scripts/quick-release.sh exists: {jcode_release} Otherwise, use the repository's own established release conventions. Inspect its release documentation, workflows, scripts, manifests, tag format, and recent releases before changing anything. Make logical commits for current work without disturbing unrelated changes and push them normally. Determine the next version from this repository's versioning scheme and user-visible changes, update only the version files and changelog formats it actually uses, validate the metadata, commit and push it, verify successful exact-SHA CI with every mandatory job green for that pushed release-metadata commit, then trigger the repository's documented remote release mechanism. Wait for full publication and verify published downloads and installer smoke checks before claiming success. Prefer a tag-triggered or workflow-dispatch CI release that performs builds and publication remotely. Do not assume the project uses Cargo, changelog JSON, v-prefixed tags, or scripts/quick-release.sh. Do not build release artifacts locally unless this repository explicitly requires it and no remote release path exists. Never force-push, move an existing tag, bypass remote release gates, or invent a release process. Report the detected release convention, version, commits, tag or workflow invocation, and remote release status."
    )
}
````

### /triage

Triage and fix open GitHub issues for the repo in the working directory.

- **Where:** [commands.rs:2040](../crates/jcode-tui/src/tui/app/commands.rs#L2040) `build_triage_prompt`, [commands.rs:2066](../crates/jcode-tui/src/tui/app/commands.rs#L2066) `handle_triage_command_local`
- **Phases:** 1. Collect open issues with `gh`. 2. Classify each into one bucket: auto-fix, needs-info, needs-human, duplicate, or question. 3. Fix auto-fix issues with a test and a `fix: ... (fixes #n)` commit. 4. Report a table of results.
- **Assumes:** `gh` is authenticated. Labels exist. Repo norms allow the chosen branch or direct commit style.
- **Spawns:** Swarm workers, one per issue, when there are more than about 3 auto-fix issues.
- **Feedback:** Comments on each issue, signed with an agent attribution line. The final report is a table plus commit and PR links.
- **Focus:** Text after `/triage` is appended as "Additional focus from the user."

**Prompt: triage prompt**

````text
Triage the open GitHub issues for the repository in the current working directory, then autonomously fix the ones that are safe to fix. Hard rules: every public comment, issue reply, or PR description you post MUST end with a clear agent attribution line like '--- *— Jcode agent (automated triage), on behalf of @<repo-owner>*' so it can never be mistaken for the human. Never close an issue as wontfix/invalid without user confirmation (closing as completed is fine only after a verified fix). Be brief, friendly, and factual toward reporters. Prefer a branch + PR unless the repo's established norm is committing directly to the default branch. Workflow: (1) Collect: verify gh auth status, identify the repo with gh repo view, list open issues newest-first (gh issue list --state open --limit 50 --json number,title,labels,createdAt,author,comments,body), focus on untriaged ones (no labels or no maintainer/agent comment), and read each candidate fully with gh issue view <n> --comments. (2) Classify each into exactly one bucket and track them in a todo list: auto-fix (clear, reproducible, low-risk, verifiable), needs-info (comment asking for the specific missing details), needs-human (design decisions, breaking changes, security-sensitive, large refactors), duplicate (link the original, do not close without confirmation unless unambiguous), or question/support (answer directly if verifiable against the code or docs). Apply existing labels only (check gh label list first, never invent labels). (3) Fix the auto-fix bucket: locate the root cause first (demote to needs-human if you cannot pin it confidently), implement the smallest correct fix with a test when practical, verify with builds/tests before claiming anything, commit referencing the issue (fix: <summary> (fixes #<n>)), and comment on the issue describing what was done, signed. If there are more than about 3 auto-fix issues, consider spawning swarm workers, one per issue, and synthesize their reports. (4) Report back with a compact table of issue number, title, bucket, and action taken, plus links to commits/PRs and one-line recommendations for the needs-human issues. Additional focus from the user: 
````

**Source: `build_triage_prompt`** ([commands.rs:2040](../crates/jcode-tui/src/tui/app/commands.rs#L2040))

````rust
pub(super) fn build_triage_prompt(focus: &str) -> String {
    let mut prompt = String::from(
        "Triage the open GitHub issues for the repository in the current working directory, then autonomously fix the ones that are safe to fix. \
        Hard rules: every public comment, issue reply, or PR description you post MUST end with a clear agent attribution line like '--- *— Jcode agent (automated triage), on behalf of @<repo-owner>*' so it can never be mistaken for the human. \
        Never close an issue as wontfix/invalid without user confirmation (closing as completed is fine only after a verified fix). Be brief, friendly, and factual toward reporters. Prefer a branch + PR unless the repo's established norm is committing directly to the default branch. \
        Workflow: (1) Collect: verify gh auth status, identify the repo with gh repo view, list open issues newest-first (gh issue list --state open --limit 50 --json number,title,labels,createdAt,author,comments,body), focus on untriaged ones (no labels or no maintainer/agent comment), and read each candidate fully with gh issue view <n> --comments. \
        (2) Classify each into exactly one bucket and track them in a todo list: auto-fix (clear, reproducible, low-risk, verifiable), needs-info (comment asking for the specific missing details), needs-human (design decisions, breaking changes, security-sensitive, large refactors), duplicate (link the original, do not close without confirmation unless unambiguous), or question/support (answer directly if verifiable against the code or docs). Apply existing labels only (check gh label list first, never invent labels). \
        (3) Fix the auto-fix bucket: locate the root cause first (demote to needs-human if you cannot pin it confidently), implement the smallest correct fix with a test when practical, verify with builds/tests before claiming anything, commit referencing the issue (fix: <summary> (fixes #<n>)), and comment on the issue describing what was done, signed. If there are more than about 3 auto-fix issues, consider spawning swarm workers, one per issue, and synthesize their reports. \
        (4) Report back with a compact table of issue number, title, bucket, and action taken, plus links to commits/PRs and one-line recommendations for the needs-human issues.",
    );
    let focus = focus.trim();
    if !focus.is_empty() {
        prompt.push_str(" Additional focus from the user: ");
        prompt.push_str(focus);
    }
    prompt
}
````

**Source: `handle_triage_command_local`** ([commands.rs:2066](../crates/jcode-tui/src/tui/app/commands.rs#L2066))

````rust
fn handle_triage_command_local(app: &mut App, rest: &str) {
    let prompt = build_triage_prompt(rest);
    if app.is_processing {
        super::commands_improve::interrupt_and_queue_synthetic_message(
            app,
            prompt,
            "Interrupting for /triage...",
            triage_launch_notice(true),
        );
    } else {
        app.push_display_message(DisplayMessage::system(triage_launch_notice(false)));
        super::commands_improve::start_synthetic_user_turn(app, prompt);
    }
}
````

## State and server-driven commands
### /agents

Sets which agent handles each role: swarm, review, judge, memory, or ambient.

- **Where:** [commands.rs:3110](../crates/jcode-tui/src/tui/app/commands.rs#L3110) `handle_agents_command`
- **Overrides:** Session and global. Session overrides win over global. An unset role uses the built-in default.

**Source: `handle_agents_command`** ([commands.rs:3110](../crates/jcode-tui/src/tui/app/commands.rs#L3110))

````rust
pub(super) fn handle_agents_command(app: &mut App, trimmed: &str) -> bool {
    if !trimmed.starts_with("/agents") {
        return false;
    }

    let rest = trimmed.strip_prefix("/agents").unwrap_or_default().trim();
    let (global, rest) = match rest.split_once(' ') {
        Some(("global" | "default", tail)) => (true, tail.trim()),
        _ if matches!(rest, "global" | "default") => (true, ""),
        _ => (false, rest),
    };
    app.agent_models_global_scope = global;
    if rest.is_empty() {
        app.open_agents_picker();
        return true;
    }

    let Some(target) = parse_agents_target(rest) else {
        app.push_display_message(DisplayMessage::error(
            "Usage: /agents [default|global] [swarm|review|judge|memory|ambient]".to_string(),
        ));
        return true;
    };

    app.open_agent_model_picker(target);
    true
}
````

### /subagent

Starts a subagent on a prompt. Remote mode only.

- **Where:** [commands.rs:688](../crates/jcode-tui/src/tui/app/commands.rs#L688) `handle_subagent_command`
- **Usage:** `/subagent [--type <kind>] [--model <name>] [--continue <session_id>] <prompt>`
- **Assumes:** A live server connection. Refuses otherwise.

**Source: `handle_subagent_command`** ([commands.rs:688](../crates/jcode-tui/src/tui/app/commands.rs#L688))

````rust
fn handle_subagent_command(app: &mut App, trimmed: &str) -> bool {
    if !trimmed.starts_with("/subagent") || trimmed.starts_with("/subagent-model") {
        return false;
    }

    if app.is_remote {
        app.push_display_message(DisplayMessage::error(
            "/subagent requires a live jcode server connection in remote mode.".to_string(),
        ));
        return true;
    }

    let rest = trimmed.strip_prefix("/subagent").unwrap_or_default().trim();
    if rest.is_empty() {
        app.push_display_message(DisplayMessage::error(
            "Usage: /subagent [--type <kind>] [--model <name>] [--continue <session_id>] <prompt>"
                .to_string(),
        ));
        return true;
    }

    match parse_manual_subagent_spec(rest) {
        Ok(spec) => launch_manual_subagent(app, spec),
        Err(error) => {
            app.push_display_message(DisplayMessage::error(format!(
                "{}\nUsage: /subagent [--type <kind>] [--model <name>] [--continue <session_id>] <prompt>",
                error
            )));
        }
    }
    true
}
````

### /subagent-model

Sets the model used by subagents. Remote mode only.

- **Where:** [commands.rs:642](../crates/jcode-tui/src/tui/app/commands.rs#L642) `handle_subagent_model_command`
- **Assumes:** A live server connection.

**Source: `handle_subagent_model_command`** ([commands.rs:642](../crates/jcode-tui/src/tui/app/commands.rs#L642))

````rust
fn handle_subagent_model_command(app: &mut App, trimmed: &str) -> bool {
    if !trimmed.starts_with("/subagent-model") {
        return false;
    }

    if app.is_remote {
        app.push_display_message(DisplayMessage::error(
            "/subagent-model requires a live jcode server connection in remote mode.".to_string(),
        ));
        return true;
    }

    let rest = trimmed
        .strip_prefix("/subagent-model")
        .unwrap_or_default()
        .trim();

    if rest.is_empty() || matches!(rest, "show" | "status") {
        app.push_display_message(DisplayMessage::system(format!(
            "Subagent model for this session: {}\n\nUse /subagent-model <name> to pin a model, or /subagent-model inherit to use the current model.",
            current_subagent_model_summary(app)
        )));
        return true;
    }

    if matches!(rest, "inherit" | "reset" | "clear") {
        app.session.subagent_model = None;
        let _ = app.session.save();
        app.push_display_message(DisplayMessage::system(format!(
            "Subagent model reset to inherit the current model ({}).",
            app.provider.model()
        )));
        app.set_status_notice("Subagent model: inherit");
        return true;
    }

    app.session.subagent_model = Some(rest.to_string());
    let _ = app.session.save();
    app.push_display_message(DisplayMessage::system(format!(
        "Subagent model pinned to {} for this session.",
        rest
    )));
    app.set_status_notice(format!("Subagent model → {}", rest));
    true
}
````

### /swarm-prompt

Overrides the swarm prompt from a file.

- **Where:** [commands.rs:2936](../crates/jcode-tui/src/tui/app/commands.rs#L2936) `handle_swarm_prompt_command`
- **Lookup order:** 1. `./.jcode/swarm-prompt.md`. 2. `~/.jcode/swarm-prompt.md`. 3. The built-in default.

**Source: `handle_swarm_prompt_command`** ([commands.rs:2936](../crates/jcode-tui/src/tui/app/commands.rs#L2936))

````rust
pub(super) fn handle_swarm_prompt_command(app: &mut App, trimmed: &str) -> bool {
    if trimmed != "/swarm-prompt"
        && trimmed != "/swarm-prompt edit"
        && trimmed != "/swarm-prompt open"
    {
        if trimmed.starts_with("/swarm-prompt ") {
            app.push_display_message(DisplayMessage::error("Usage: /swarm-prompt".to_string()));
            return true;
        }
        return false;
    }

    let jcode_dir = match crate::storage::jcode_dir() {
        Ok(path) => path,
        Err(error) => {
            app.push_display_message(DisplayMessage::error(format!(
                "Failed to locate the Jcode config directory: {}",
                error
            )));
            return true;
        }
    };
    let path = match ensure_swarm_prompt_edit_path(app.session.working_dir.as_deref(), &jcode_dir) {
        Ok(path) => path,
        Err(error) => {
            app.push_display_message(DisplayMessage::error(format!(
                "Failed to prepare the swarm prompt file: {}",
                error
            )));
            return true;
        }
    };

    let editor = jcode_env::var("VISUAL")
        .or_else(|_| jcode_env::var("EDITOR"))
        .unwrap_or_else(|_| "nano".to_string());
    let mut parts = editor.split_whitespace();
    let Some(bin) = parts.next() else {
        app.push_display_message(DisplayMessage::error(
            "$VISUAL/$EDITOR is empty; cannot open the swarm prompt.".to_string(),
        ));
        return true;
    };
    let extra: Vec<&str> = parts.collect();
    let mut command = jcode_env::command(bin);
    command.args(&extra).arg(&path);
    match run_interactive_editor(&mut command) {
        Ok(status) if status.success() => {
            app.push_display_message(DisplayMessage::system(format!(
                "Edited the active swarm routing prompt in {}:\n{}\n\nNew agents will use this prompt immediately. Existing agents retain their current prompt to preserve their context cache.",
                editor,
                path.display()
            )));
            app.set_status_notice("Edited swarm prompt");
        }
        Ok(status) => app.push_display_message(DisplayMessage::error(format!(
            "Editor '{}' exited with status {} while editing {}",
            editor,
            status,
            path.display()
        ))),
        Err(error) => app.push_display_message(DisplayMessage::error(format!(
            "Failed to launch editor '{}' for {}: {}",
            editor,
            path.display(),
            error
        ))),
    }
    true
}
````

### /catchup

Catches up on work from other sessions. Opens a picker, or takes the next candidate.

- **Where:** [commands.rs:1276](../crates/jcode-tui/src/tui/app/commands.rs#L1276) `handle_catchup_command`
- **Subcommands:** `""`, `list`, `show`: open the picker. `next`: take the first candidate.
- **Assumes:** A connected shared server session. `next` refuses while the agent is busy.

**Source: `handle_catchup_command`** ([commands.rs:1276](../crates/jcode-tui/src/tui/app/commands.rs#L1276))

````rust
fn handle_catchup_command(app: &mut App, trimmed: &str) -> bool {
    if !trimmed.starts_with("/catchup") {
        return false;
    }
    if !app.is_remote {
        app.push_display_message(DisplayMessage::error(
            "/catchup currently requires a connected shared server session.".to_string(),
        ));
        return true;
    }

    let rest = trimmed.strip_prefix("/catchup").unwrap_or_default().trim();
    match rest {
        "" | "list" | "show" => {
            app.open_catchup_picker();
            true
        }
        "next" => {
            if app.is_processing {
                app.set_status_notice("Finish current work before Catch Up");
                return true;
            }
            let candidates = load_catchup_candidates(app);
            let total = candidates.len();
            let Some(target) = candidates.first() else {
                app.push_display_message(DisplayMessage::system(
                    "No sessions currently need catch up.".to_string(),
                ));
                app.set_status_notice("Catch Up: none waiting");
                return true;
            };

            let source_session_id = active_session_id(app);
            let target_name = crate::id::extract_session_name(&target.id)
                .map(|name| name.to_string())
                .unwrap_or_else(|| target.id.clone());
            app.queue_catchup_resume(
                target.id.clone(),
                Some(source_session_id),
                Some((1, total)),
                true,
            );
            app.push_display_message(DisplayMessage::system(format!(
                "Queued Catch Up for {}.",
                target_name,
            )));
            app.set_status_notice(format!("Catch Up → {}", target_name));
            true
        }
        _ => {
            app.push_display_message(DisplayMessage::error(
                "Usage: /catchup [next|list]".to_string(),
            ));
            true
        }
    }
}
````

### /transfer

Moves the active remote session. The TUI command sends the request, and the server handler does the move.

- **Where:** [commands.rs:523](../crates/jcode-tui/src/tui/app/commands.rs#L523) `handle_transfer_command_local`, [client_actions.rs:818](../crates/jcode-app-core/src/server/client_actions.rs#L818) `handle_transfer (server)`
- **Assumes:** An active remote session.

**Source: `handle_transfer_command_local`** ([commands.rs:523](../crates/jcode-tui/src/tui/app/commands.rs#L523))

````rust
pub(super) fn handle_transfer_command_local(app: &mut App) {
    if app.pending_transfer_request || app.pending_local_transfer.is_some() {
        app.push_display_message(DisplayMessage::system(
            "A transfer is already pending.".to_string(),
        ));
        app.set_status_notice("Transfer already pending");
        return;
    }

    app.pending_transfer_request = true;
    if app.is_processing {
        app.interleave_message = Some(transfer_pause_message());
        app.interleave_images.clear();
        app.push_display_message(DisplayMessage::system(
            "Queued /transfer. The current session will be asked to pause, then the compacted handoff will open in a new window."
                .to_string(),
        ));
        app.set_status_notice("Transfer queued after current turn");
    } else {
        let _ = maybe_begin_pending_local_transfer(app);
    }
}
````

**Source: `handle_transfer (server)`** ([client_actions.rs:818](../crates/jcode-app-core/src/server/client_actions.rs#L818))

````rust
pub(super) async fn handle_transfer(
    id: u64,
    client_session_id: &str,
    agent: &Arc<Mutex<Agent>>,
    client_event_tx: &mpsc::UnboundedSender<ServerEvent>,
) {
    let started = Instant::now();
    crate::logging::event_info(
        "SESSION_LIFECYCLE",
        vec![
            ("phase", "transfer_start".to_string()),
            ("request_id", id.to_string()),
            ("session_id", client_session_id.to_string()),
        ],
    );
    let parent = match Session::load(client_session_id) {
        Ok(session) => session,
        Err(error) => {
            crate::logging::event_warn(
                "SESSION_LIFECYCLE",
                vec![
                    ("phase", "transfer_load_error".to_string()),
                    ("request_id", id.to_string()),
                    ("session_id", client_session_id.to_string()),
                    ("error", crate::util::format_error_chain(&error)),
                    ("elapsed_ms", started.elapsed().as_millis().to_string()),
                ],
            );
            let _ = client_event_tx.send(ServerEvent::Error {
                id,
                message: format!("Failed to load session for transfer: {error}"),
                retry_after_secs: None,
            });
            return;
        }
    };

    let provider = {
        let agent_guard = agent.lock().await;
        agent_guard.provider_fork()
    };

    let transfer_compaction = match crate::compaction::build_transfer_compaction_state(
        provider,
        transfer_active_messages(&parent),
        parent.compaction.as_deref().cloned(),
    )
    .await
    {
        Ok(compaction) => compaction,
        Err(error) => {
            crate::logging::event_warn(
                "SESSION_LIFECYCLE",
                vec![
                    ("phase", "transfer_compaction_error".to_string()),
                    ("request_id", id.to_string()),
                    ("session_id", client_session_id.to_string()),
                    ("error", crate::util::format_error_chain(&error)),
                    ("elapsed_ms", started.elapsed().as_millis().to_string()),
                ],
            );
            let _ = client_event_tx.send(ServerEvent::Error {
                id,
                message: format!("Failed to compact session for transfer: {error}"),
                retry_after_secs: None,
            });
            return;
        }
    };

    let (new_session_id, new_session_name) = match create_transfer_child_session(
        client_session_id,
        &parent,
        transfer_compaction.map(Arc::new),
    ) {
        Ok(result) => result,
        Err(error) => {
            crate::logging::event_warn(
                "SESSION_LIFECYCLE",
                vec![
                    ("phase", "transfer_create_error".to_string()),
                    ("request_id", id.to_string()),
                    ("session_id", client_session_id.to_string()),
                    ("error", crate::util::format_error_chain(&error)),
                    ("elapsed_ms", started.elapsed().as_millis().to_string()),
                ],
            );
            let _ = client_event_tx.send(ServerEvent::Error {
                id,
                message: format!("Failed to create transfer session: {error}"),
// ... 22 more lines. Read the full function at the link.
````

### /initiatives

Lists, shows, and resumes initiatives.

- **Where:** [commands.rs:2349](../crates/jcode-tui/src/tui/app/commands.rs#L2349) `initiatives parser`
- **Subcommands:** `/initiatives` (list), `/initiatives resume`, `/initiatives show <id>`.

**Source: `initiatives parser`** ([commands.rs:2349](../crates/jcode-tui/src/tui/app/commands.rs#L2349))

````rust
pub(super) fn handle_goals_command(app: &mut App, trimmed: &str) -> bool {
    let Some(trimmed) = trimmed
        .strip_prefix("/initiatives")
        .or_else(|| trimmed.strip_prefix("/goals"))
    else {
        return false;
    };
    let trimmed = format!("/initiatives{}", trimmed);

    if trimmed == "/initiatives" {
        match crate::goal::open_goals_overview_for_session(
            active_session_id(app).as_str(),
            active_working_dir(app).as_deref(),
            true,
        ) {
            Ok(snapshot) => {
                show_in_side_panel(app, snapshot);
                let count = crate::goal::list_relevant_goals(active_working_dir(app).as_deref())
                    .map(|goals| goals.len())
                    .unwrap_or(0);
                app.push_display_message(DisplayMessage::system(format!(
                    "Opened initiatives overview in the side panel ({} initiative{}).",
                    count,
                    if count == 1 { "" } else { "s" }
                )));
                app.set_status_notice("Initiatives");
            }
            Err(e) => app.push_display_message(DisplayMessage::error(format!(
                "Failed to open initiatives overview: {}",
                e
            ))),
        }
        return true;
    }

    if trimmed == "/initiatives resume" {
        match crate::goal::resume_goal_for_session(
            active_session_id(app).as_str(),
            active_working_dir(app).as_deref(),
            true,
        ) {
            Ok(Some(result)) => {
                show_in_side_panel(app, result.snapshot);
                let mut msg = format!("Resumed initiative {}.", result.goal.title);
                if let Some(next_step) = result.goal.next_steps.first() {
                    msg.push_str(&format!(" Next step: {}", next_step));
                }
                app.push_display_message(DisplayMessage::system(msg));
                app.set_status_notice(format!("Initiative: {}", result.goal.title));
            }
            Ok(None) => app.push_display_message(DisplayMessage::system(
                "No resumable initiatives found for this session.".to_string(),
            )),
            Err(e) => app.push_display_message(DisplayMessage::error(format!(
                "Failed to resume initiative: {}",
                e
            ))),
        }
        return true;
    }

    if let Some(id) = trimmed.strip_prefix("/initiatives show ") {
        let id = id.trim();
        if id.is_empty() {
            app.push_display_message(DisplayMessage::error(
                "Usage: /initiatives show <id>".to_string(),
            ));
            return true;
        }
        match crate::goal::open_goal_for_session(
            active_session_id(app).as_str(),
            active_working_dir(app).as_deref(),
            id,
            true,
        ) {
            Ok(Some(result)) => {
                show_in_side_panel(app, result.snapshot);
                app.push_display_message(DisplayMessage::system(format!(
                    "Opened initiative {} in the side panel.",
                    result.goal.title
                )));
                app.set_status_notice(format!("Initiative: {}", result.goal.title));
            }
            Ok(None) => app.push_display_message(DisplayMessage::error(format!(
                "Initiative not found: {}",
                id
            ))),
            Err(e) => app.push_display_message(DisplayMessage::error(format!(
                "Failed to open initiative: {}",
                e
// ... 14 more lines. Read the full function at the link.
````

### /workspace

Workspace layout. Subcommand `split`. The handler was not confirmed in source. The snippet below shows where the command is registered.

- **Where:** [commands_dispatch.rs:160](../crates/jcode-tui/src/tui/app/commands_dispatch.rs#L160) `command registration`
- **Note:** The command is singular, `/workspace`.

**Source: `command registration`** ([commands_dispatch.rs:160](../crates/jcode-tui/src/tui/app/commands_dispatch.rs#L160))

````rust
            | "/goals"
            | "/debug-fixture"
            | "/subagent-model"
            | "/z"
            | "/zz"
            | "/zzz"
            | "/zstatus"
            | "/autoreview"
            | "/autojudge"
            | "/review"
            | "/judge"
            | "/subagent"
            | "/fork"
            | "/split"
            | "/btw"
            | "/transfer"
            | "/desktop"
            | "/workspace"
    )
}

/// Return true after explaining why a laptop-local action is unavailable.
pub(super) fn ssh_local_action_blocked(app: &mut App, action: &str) -> bool {
````

### /remote

Access Jcode from another device through Jcode Cloud. Early access.

- **Where:** [commands_remote.rs:25](../crates/jcode-tui/src/tui/app/commands_remote.rs#L25) `handle_remote_command`, [control.rs:36](../crates/jcode-base/src/gateway/control.rs#L36) `parse_remote_command`
- **Subcommands:** `/remote` or `/remote cloud` (manage Jcode Cloud). `/remote status` (gateway state, dial address, paired devices). Pairing, device revocation, gateway toggle.
- **Assumes:** A Jcode account.

**Source: `handle_remote_command`** ([commands_remote.rs:25](../crates/jcode-tui/src/tui/app/commands_remote.rs#L25))

````rust
pub(super) fn handle_remote_command(app: &mut App, trimmed: &str) -> bool {
    let Some(parsed) = parse_remote_command(trimmed) else {
        return false;
    };

    match parsed {
        Err(message) => app.push_display_message(DisplayMessage::error(message)),
        Ok(RemoteCommand::Help) => {
            app.push_display_message(DisplayMessage::system(REMOTE_HELP.to_string()));
            app.set_status_notice("Remote help");
        }
        Ok(RemoteCommand::Cloud) => activate_cloud(app),
        Ok(RemoteCommand::Status) => show_status(app),
        Ok(RemoteCommand::On) => toggle(app, true),
        Ok(RemoteCommand::Off) => toggle(app, false),
        Ok(RemoteCommand::Pair) => show_pairing_invite(app),
        Ok(RemoteCommand::Revoke(target)) => revoke(app, &target),
    }

    true
}
````

**Source: `parse_remote_command`** ([control.rs:36](../crates/jcode-base/src/gateway/control.rs#L36))

````rust
pub fn parse_remote_command(input: &str) -> Option<Result<RemoteCommand, String>> {
    let trimmed = input.trim();
    let rest = trimmed
        .strip_prefix("/remote")
        .filter(|rest| rest.is_empty() || rest.starts_with(char::is_whitespace))?;

    let mut parts = rest.split_whitespace();
    let Some(sub) = parts.next() else {
        return Some(Ok(RemoteCommand::Cloud));
    };

    let command = match sub.to_ascii_lowercase().as_str() {
        "cloud" | "setup" => RemoteCommand::Cloud,
        "status" | "local" => RemoteCommand::Status,
        "on" | "enable" => RemoteCommand::On,
        "off" | "disable" => RemoteCommand::Off,
        "pair" => RemoteCommand::Pair,
        "help" => RemoteCommand::Help,
        "revoke" | "unpair" => {
            let target = parts.clone().collect::<Vec<_>>().join(" ");
            if target.trim().is_empty() {
                return Some(Err("Usage: /remote revoke <device-id-or-name>".to_string()));
            }
            RemoteCommand::Revoke(target.trim().to_string())
        }
        other => {
            return Some(Err(format!(
                "Unknown /remote subcommand: {other}\nUsage: /remote [cloud|status|on|off|pair|revoke <device>]"
            )));
        }
    };

    // Only `revoke` takes an argument.
    if !matches!(command, RemoteCommand::Revoke(_)) && parts.next().is_some() {
        return Some(Err(format!(
            "/remote {sub} takes no arguments\nUsage: /remote [cloud|status|on|off|pair|revoke <device>]"
        )));
    }

    Some(Ok(command))
}
````

### /cloud

Cloud session commands. On the CLI, these are exposed as `jcode cloud`.

- **Where:** [dispatch.rs:714](../src/cli/dispatch.rs#L714) `CLI dispatch for jcode cloud`
- **Note:** The snippet shows the CLI dispatch arm. The cloud internals were not read.

**Source: `CLI dispatch for jcode cloud`** ([dispatch.rs:714](../src/cli/dispatch.rs#L714))

````rust
        Some(Command::Cloud(CloudCommand::Sessions { action })) => {
            commands::run_cloud_command(commands::CloudSubcommand::Sessions(
                map_cloud_sessions_subcommand(action),
            ))?;
        }
        Some(Command::Cloud(subcmd)) => {
            super::cloud_move::run_cli(subcmd)?;
        }
        Some(Command::Pair { list, revoke }) => {
            commands::run_pair_command(list, revoke)?;
        }
        Some(Command::Permissions) => {
            tui::permissions::run_permissions()?;
        }
        Some(Command::Transcript {
            text,
            mode,
            session,
        }) => {
````

### /dictate

Voice dictation. Alias `/dictation`. Configured under `[dictation]` in `~/.jcode/config.toml`.

- **Where:** [commands.rs:2638](../crates/jcode-tui/src/tui/app/commands.rs#L2638) `handle_dictation_command`, [dictation.rs:1](../crates/jcode-tui/src/tui/app/dictation.rs#L1) `handle_dictation_trigger`
- **Options:** command, mode, hotkey, timeout.

**Source: `handle_dictation_command`** ([commands.rs:2638](../crates/jcode-tui/src/tui/app/commands.rs#L2638))

````rust
pub(super) fn handle_dictation_command(app: &mut App, trimmed: &str) -> bool {
    if let Some(rest) = slash_command_rest(trimmed, "/voice history") {
        let notice = app.jarvis_listener.queue_history(rest);
        app.set_status_notice(notice);
        return true;
    }
    if trimmed == "/voice" {
        app.toggle_voice_input();
        return true;
    }
    if trimmed.starts_with("/voice ") {
        let key = app.voice_input_key_label().unwrap_or("unbound").to_string();
        app.push_display_message(DisplayMessage::error(format!(
            "Usage: /voice (or {key}) starts recording, run it again to send, Esc cancels.\n\
             Needs a Nari API key (NARI_API_KEY or ~/.config/jcode/nari.env)."
        )));
        return true;
    }
    if trimmed == "/dictate" || trimmed == "/dictation" {
        app.handle_dictation_trigger();
        return true;
    }

    if trimmed.starts_with("/dictate ") || trimmed.starts_with("/dictation ") {
        app.push_display_message(DisplayMessage::error(
            "Usage: /dictate\nConfigure [dictation] in ~/.jcode/config.toml to customize command, mode, hotkey, and timeout."
                .to_string(),
        ));
        return true;
    }

    false
}
````

**Source: `handle_dictation_trigger`** ([dictation.rs:1](../crates/jcode-tui/src/tui/app/dictation.rs#L1))

````rust
use super::*;
use std::process::{ExitStatus, Stdio};
use std::sync::Arc;
use tokio::io::AsyncReadExt;
use tokio::process::{Child, Command};
use tokio::sync::Mutex;
use tokio::time::{Duration, Instant, sleep};

pub(crate) struct ActiveDictation {
    #[cfg(unix)]
    pid: u32,
    #[cfg(not(unix))]
    child: Arc<Mutex<Option<Child>>>,
}
````

## Skills

Skills are not hard-coded commands. The skill file is the prompt.
### /pr

Skill, not a hard-coded command. Writes a PR body. The skill file is the prompt.

- **Where:** [SKILL.md](../../.agents/skills/pr/SKILL.md)

**Prompt: pr skill**

````text
Use this template for writing the PR body:

```markdown
## Summary

<diagram, diff-sketch, or tree>

## Evidence

- **Before:** <screenshot/output/failing test run>
  **After:** <screenshot/output/passing test run>

## Merge Danger

**Door:** <one-way or two-way>

<optional: description>

**Blast Radius:** <one-word description>

<optional: potential ramifications of merge>
```

## Sections

Skip all preambles and keep prose brief. Use the user's domain language from `GLOSSARY.md`.

### Summary

Pick the smallest view that makes the key point clear.

- Show logic or an algorithm as pseudocode:

```text
on(save)
  if content is unchanged
    return cached result
  write new content
  return fresh result
```

- Show runtime control flow as a call tree:

```text
submitForm
  createSession
    persistPrompt
    launchAgent
  navigateToSession
```

- Show UI structure as a component tree, including state and module boundaries that matter:

```text
<SessionPage> (apps/example/src/routes/session.tsx)
  useSessionEvents()
  <SessionToolbar>
    <RunSkillButton> (packages/ui)
```

- Show file responsibility or a broad refactor as a shallow file tree:

```text
src/
├── commands/       # parses user actions
├── sessions/       # owns session state
└── transport/      # sends API requests
```

- Show component interaction, control flow, or data flow with Mermaid:

```mermaid
sequenceDiagram
    participant User
    participant UI
    participant Daemon
    User->>UI: choose command
    UI->>Daemon: send expanded prompt
    Daemon-->>UI: stream result
```

- Use `diff` when the point is what changes and the surrounding shape already exists. Match the diff shape to the topic.

For a component change:

```diff
 <SessionPage>
   useSessionEvents()
   <SessionToolbar>
+    <RunSkillButton />
   <SessionTimeline>
+    <SkillResultCard />
```

For a file-layout change:

```diff
 src/
 ├── commands/
+│   └── show-me.ts       # expands the slash command
 ├── sessions/
-└── transport.ts
+└── transport/
+    ├── client.ts
+    └── stream.ts
```

For a call-tree or call-stack change:

```diff
 submitForm
   createSession
     persistPrompt
+    expandSkillMention
     launchAgent
-  navigateToSession
+  navigateToSession
+    subscribeToEvents
```

For a state or control-flow change:

```diff
 on(save)
-  write content
+  if content is unchanged
+    return cached result
+  write new content
+  invalidate cache
```

- Show the whole block when most of it is new, when omitted context would hide ownership or order, or when the user needs a copyable target shape:

```ts
function expandSkill(command: string): string {
  const skillName = command.slice(1);
  return `use the ${skillName} skill`;
}
```

#### Guidance

Place each visual next to the short text it supports. Keep only the calls, files, props, states, and boundaries needed to answer the user's current question or the options to resolve the current discussion point.

You may use one of these, you may use several, it is unlikely you will use all of them. Use your judgement and don't overwhelm the user.

### Evidence

Concrete evidence that the change works. Show a before and after.

Screenshots are S-tier - when the environment is set up for it and the change is visual.

Execution-based evidence is A-tier. Test results, console output. Show the exact test that now fails and passes, using pseudocode.

### Merge Danger

Describe whether it's a one-way or two-way door. You can walk back through two-way doors, but not one-way doors. A PR that is cheap to roll back is lower risk. Changes that involve destructive actions or hard-to-reverse decisions are one-way doors.

The blast radius is the potential impact or scope of the changes introduced by this PR. Consider all possibilities. Examples are layout shift, breakages for consumers, mobile responsiveness, etc.
````

### /handoff

Skill, not a hard-coded command. Compacts the conversation into a handoff document for a fresh agent. Runs only when invoked (`disable-model-invocation: true`).

- **Where:** [SKILL.md](../../.agents/skills/handoff/SKILL.md)

**Prompt: handoff skill**

````text
Write a handoff document summarising the current conversation so a fresh agent can continue the work. Save to the temporary directory of the user's OS (`$TMPDIR`, else `/tmp`; `%TEMP%` on Windows) - not the current workspace.

Include a "suggested skills" section in the document, naming which skills the next agent should call the Skill tool for.

Do not duplicate content already captured in other artifacts (specs, plans, ADRs, issues, commits, diffs). Reference them by path or URL instead.

Redact any sensitive information, such as API keys, passwords, or personally identifiable information.

If the user passed arguments, treat them as a description of what the next session will focus on and tailor the doc accordingly.
````
