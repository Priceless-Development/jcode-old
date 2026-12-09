# /remote-release

Release through the remote pipeline without a merge step.

- **Where:** [commands.rs:2231](../../../crates/jcode-tui/src/tui/app/commands.rs#L2231) `handle_remote_release_command_local`, [commands_release_prompts.rs:35](../../../crates/jcode-tui/src/tui/app/commands_release_prompts.rs#L35) `build_remote_release_prompt`, [commands_release_prompts.rs:3](../../../crates/jcode-tui/src/tui/app/commands_release_prompts.rs#L3) `build_release_prompt (the Jcode procedure)`
- **Phases:** Sends the remote release prompt shown below. `/merge-remote-release` sends the same prompt for its release phase.
- **Jcode procedure:** The Jcode steps apply only when the working directory is the Jcode self-development repository and `scripts/quick-release.sh` exists. In that case the prompt has the agent run `scripts/quick-release.sh --remote` after the exact-SHA CI gate. Any other repository uses its own release conventions, which the prompt tells the agent to detect and follow first.
- **Assumes:** A remote release pipeline exists.

**Source: `handle_remote_release_command_local`** ([commands.rs:2231](../../../crates/jcode-tui/src/tui/app/commands.rs#L2231))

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

**Source: `build_remote_release_prompt`** ([commands_release_prompts.rs:35](../../../crates/jcode-tui/src/tui/app/commands_release_prompts.rs#L35))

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

**Source: `build_release_prompt (the Jcode procedure)`** ([commands_release_prompts.rs:3](../../../crates/jcode-tui/src/tui/app/commands_release_prompts.rs#L3))

````rust
pub(super) fn build_release_prompt(
    before_bump_instruction: &str,
    release_instruction: &str,
) -> String {
    let mut prompt = build_commit_push_prompt();
    prompt.push(' ');
    prompt.push_str("Then cut a release. Find the last published release tag (gh release list --exclude-drafts --exclude-pre-releases, or git describe --tags --abbrev=0 if no draft tags exist) and review everything that changed since it to pick the semver bump: patch for fixes and small internal changes, minor for new features, major only for breaking changes. ");
    if !before_bump_instruction.is_empty() {
        prompt.push_str(before_bump_instruction);
        prompt.push(' ');
    }
    prompt.push_str("Bump the version in the root Cargo.toml, refresh Cargo.lock (for example with cargo check), and, if the repo has a changelog/ directory, write a user-facing changelog entry changelog/v<version>.json following changelog/README.md (translate all commits since the last published release into user-visible effects, skip internal-only changes, update changelog/index.json, and if changelog/discord/v<version>.json exists, update it to cover the same changes or remove it so Discord posts the full release notes automatically; when there are visual or UI/design changes, separate them into a dedicated **Visual & UI** section and capture real before/after TUI frames from the previous vs. new build using half-width `client:cells:64x34` captures, compose a side-by-side PNG with `scripts/compose_before_after.py --before-cells ... --after-cells ...` into `changelog/discord/v<version>-before-after.png` (so both halves combine into a normal screenshot width with automatic diff highlight boxes), inspect the generated PNG with the `read` tool to verify visual quality before attaching, and attach it via the `attachments` array in `changelog/discord/v<version>.json`). Commit the version bump together with the changelog entry as one release-metadata commit, and push. ");
    prompt.push_str("Record the exact SHA of the pushed release-metadata commit on main/master. Before invoking a tagging or staging release helper (including scripts/quick-release.sh), wait for repository CI on that exact SHA to complete successfully and verify every mandatory check and job is green. Recheck that HEAD still matches that SHA and the worktree is clean. Stop on missing, pending, skipped, cancelled, or failed checks. Never bypass CI prerequisites with flags, environment variables, manual tag pushes, or direct release publication. ");
    prompt.push_str(release_instruction);
    prompt.push_str(" Keep fast artifacts stage-only on a draft. Wait for the release workflow to finish full publication, then verify every required platform asset, signatures, checksums, published release downloads, and installer smoke checks before reporting success. Distinguish staging or a triggered workflow from completed publication. Do not force-push or move existing tags. Finally, report the new version, the commits created, the exact-SHA CI result, the tag push, and the verified release status.");
    prompt
}
````

**Prompt: remote release prompt**

````text
First identify the repository in the current working directory from its git remote, release documentation, package manifests, existing tags, and CI workflows. Only use the following Jcode-specific procedure when this is the Jcode self-development repository and scripts/quick-release.sh exists: {jcode_release} Otherwise, use the repository's own established release conventions. Inspect its release documentation, workflows, scripts, manifests, tag format, and recent releases before changing anything. Make logical commits for current work without disturbing unrelated changes and push them normally. Determine the next version from this repository's versioning scheme and user-visible changes, update only the version files and changelog formats it actually uses, validate the metadata, commit and push it, verify successful exact-SHA CI with every mandatory job green for that pushed release-metadata commit, then trigger the repository's documented remote release mechanism. Wait for full publication and verify published downloads and installer smoke checks before claiming success. Prefer a tag-triggered or workflow-dispatch CI release that performs builds and publication remotely. Do not assume the project uses Cargo, changelog JSON, v-prefixed tags, or scripts/quick-release.sh. Do not build release artifacts locally unless this repository explicitly requires it and no remote release path exists. Never force-push, move an existing tag, bypass remote release gates, or invent a release process. Report the detected release convention, version, commits, tag or workflow invocation, and remote release status.
````
