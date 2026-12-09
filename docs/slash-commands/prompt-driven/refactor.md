# /refactor

Resumable refactor loop aimed at a practical 10/10 codebase. Like `/improve`, but each batch is checked by an independent read-only reviewer.

- **Where:** [commands_improve.rs:154](../../../crates/jcode-tui/src/tui/app/commands_improve.rs#L154) `build_refactor_prompt`, [commands_improve.rs:698](../../../crates/jcode-tui/src/tui/app/commands_improve.rs#L698) `handle_refactor_command_local`
- **Phases:** 1. Read the quality docs (`docs/REFACTORING.md`, `docs/plans/CODE_QUALITY_10_10_PLAN.md`, `docs/plans/CODE_QUALITY_TODO.md`). 2. Write a ranked todo list. 3. Implement in the main session. 4. Validate the batch. 5. Spawn one read-only reviewer with `swarm` `spawn`. 6. Apply valid findings, reassess, then loop or stop.
- **Reviewer:** A swarm worker told not to edit files, apply patches, or change git. It inspects the changed areas and nearby tests, then reports regressions, risks, abstraction problems, or follow-up refactors.
- **Rubric:** Behavior-preserving extraction, file splits, dead-code deletion, warning reduction, test improvements, clearer module boundaries.
- **Feedback:** The reviewer report returns to the main session, which applies the valid findings.

**Source: `build_refactor_prompt`** ([commands_improve.rs:154](../../../crates/jcode-tui/src/tui/app/commands_improve.rs#L154))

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

**Source: `handle_refactor_command_local`** ([commands_improve.rs:698](../../../crates/jcode-tui/src/tui/app/commands_improve.rs#L698))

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
