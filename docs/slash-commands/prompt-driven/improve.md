# /improve

Resumable improvement loop. Ranks 3 to 7 candidate changes, executes the strongest, validates, then reassesses and either continues or stops with a reason. Plan-only mode stops after the ranked list.

- **Where:** [commands_improve.rs:115](../../../crates/jcode-tui/src/tui/app/commands_improve.rs#L115) `build_improve_prompt`, [commands_improve.rs:601](../../../crates/jcode-tui/src/tui/app/commands_improve.rs#L601) `handle_improve_command_local`
- **Phases:** 1. Inspect the repo and its current state. 2. Write a ranked todo list with the `todo` tool. 3. Execute, updating todos, and validate with builds, tests, or measurements. 4. Reassess, then loop or stop when returns are small.
- **Plan-only variant:** Stops after step 2. No edits, no patches, no git changes.
- **Assumes:** A git repo. The `todo` tool is available. A focus area is optional.
- **Feedback:** None built in. The final message is the report.

**Source: `build_improve_prompt`** ([commands_improve.rs:115](../../../crates/jcode-tui/src/tui/app/commands_improve.rs#L115))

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

**Source: `handle_improve_command_local`** ([commands_improve.rs:601](../../../crates/jcode-tui/src/tui/app/commands_improve.rs#L601))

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
