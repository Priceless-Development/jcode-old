# Prompt-driven commands

Commands that send a prompt to the model. Each bullet links to its command page.

## Commands

- [/todos](todos.md): Shows the session todo list and toggles the side-panel todo screen. Unverified against the handler.
- [/plan](plan.md): One-shot planning. Presents a plan card and waits for approval. Makes no edits.
- [/initiatives](initiatives.md): Lists, shows, and resumes initiatives.
- [/overnight](overnight.md): Long unattended run. Two paths exist: the current session becomes the overnight session (the default for `/overnight`), or a hidden supervisor runs a separate coordinator session.
- [/improve](improve.md): Resumable improvement loop. Ranks 3 to 7 candidate changes, executes the strongest, validates, then reassesses and either continues or stops with a reason. Plan-only mode stops after the ranked list.
- [/refactor](refactor.md): Resumable refactor loop aimed at a practical 10/10 codebase. Like `/improve`, but each batch is checked by an independent read-only reviewer.
- [/test](test.md): Verification orchestrator. Turns a claim into a verification plan, runs the layers that apply, and returns a proof packet. Use it before the user checks by hand.
- [/judge](judge.md): One-shot review of the recent work. A judge session reads the parent conversation, checks the work against a rubric, and sends one message to the parent.
- [/autojudge](autojudge.md): Automatic judge that acts as a completion manager for the parent. It decides whether the parent should keep going and tells it what to do next.
- [/review](review.md): One-shot code review of the recent work. A reviewer session checks for defects and sends one message to the parent.
- [/autoreview](autoreview.md): Automatic version of `/review`. Runs in an automatic window that reviews the parent after work finishes. Same rubric and feedback as `/review`.
- [/merge](merge.md): Merges the current branch into `main` or `master`. Does not push.
- [/merge-remote-release](merge-remote-release.md): Merge, then logical commits, push, tag, and trigger the remote release.
- [/triage](triage.md): Triage and fix open GitHub issues for the repo in the working directory.
- [/remote-release](remote-release.md): Release through the remote pipeline without a merge step.

## Concepts

- [Schedule](../concepts/schedule.md)
- [Overnight](../concepts/overnight.md)
- [Ambient](../concepts/ambient.md)
