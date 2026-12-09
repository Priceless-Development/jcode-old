use super::*;
use crate::provider::Provider as _;
use crate::session::Session;
use crate::todo::TodoPlan;

/// Point `JCODE_HOME` at a fresh temp dir for the test. Holds the env lock.
fn isolated_home() -> (std::sync::MutexGuard<'static, ()>, tempfile::TempDir) {
    let guard = crate::storage::lock_test_env();
    let temp = tempfile::tempdir().expect("tempdir");
    crate::env::set_var("JCODE_HOME", temp.path());
    (guard, temp)
}

fn save_session_with_plan(title: Option<&str>, user_intention: Option<&str>) -> String {
    let mut session = Session::create(None, Some("first prompt".to_string()));
    session.save().expect("save session");
    if title.is_some() || user_intention.is_some() {
        let plan = TodoPlan {
            title: title.map(str::to_string),
            user_intention: user_intention.map(str::to_string),
            ..TodoPlan::default()
        };
        crate::todo::save_plan(&session.id, &plan).expect("save plan");
    }
    session.id.clone()
}

#[test]
fn session_title_reports_plan_title_and_description() {
    let (_guard, _temp) = isolated_home();
    let session_id = save_session_with_plan(
        Some("terminal-bench: setup"),
        Some("Compare harness efficacy"),
    );

    let output = session_title_output(&session_id, None).expect("known session");
    assert_eq!(output.session_id, session_id);
    assert_eq!(output.title.as_deref(), Some("terminal-bench: setup"));
    assert_eq!(
        output.description.as_deref(),
        Some("Compare harness efficacy")
    );
    let value = serde_json::to_value(&output).expect("serialize");
    assert_eq!(value["title"], "terminal-bench: setup");
    assert_eq!(value["description"], "Compare harness efficacy");
}

#[test]
fn session_title_without_plan_has_null_description() {
    let (_guard, _temp) = isolated_home();
    let session_id = save_session_with_plan(None, None);

    let output = session_title_output(&session_id, None).expect("known session");
    assert!(output.description.is_none());
    assert!(serde_json::to_value(&output).expect("serialize")["description"].is_null());
}

#[test]
fn session_title_max_cells_cuts_the_title() {
    let (_guard, _temp) = isolated_home();
    let session_id = save_session_with_plan(Some("terminal-bench: setup"), None);

    let output = session_title_output(&session_id, Some(8)).expect("known session");
    let title = output.title.expect("title");
    assert_eq!(title, "termina…");
}

#[test]
fn session_title_resolves_short_name() {
    let (_guard, _temp) = isolated_home();
    let session_id = save_session_with_plan(Some("terminal-bench: setup"), None);
    let short_name = Session::load(&session_id)
        .expect("load")
        .short_name
        .expect("short name");

    let output = session_title_output(&short_name, None).expect("short name resolves");
    assert_eq!(output.session_id, session_id);
    assert_eq!(output.title.as_deref(), Some("terminal-bench: setup"));
}

#[test]
fn session_title_rename_wins_over_plan_title() {
    let (_guard, _temp) = isolated_home();
    let session_id = save_session_with_plan(Some("terminal-bench: setup"), None);
    let mut session = Session::load(&session_id).expect("load");
    session.rename_title(Some("My rename".to_string()));
    session.save().expect("save");

    let output = session_title_output(&session_id, None).expect("known session");
    assert_eq!(output.title.as_deref(), Some("My rename"));
}

#[test]
fn session_title_unknown_session_is_an_error() {
    let (_guard, _temp) = isolated_home();

    assert!(session_title_output("no-such-session-zzz", None).is_err());
    assert!(run_session_title_command("no-such-session-zzz", false, None).is_err());
    assert!(run_session_title_command("no-such-session-zzz", true, None).is_err());
}

/// Provider that accepts `low` and `medium` and counts model requests, so a test
/// can prove an unsupported level errors before any request is sent.
struct EffortProvider {
    effort: std::sync::Mutex<Option<String>>,
    requests: std::sync::Arc<std::sync::atomic::AtomicUsize>,
}

impl EffortProvider {
    fn new(effort: Option<&str>) -> std::sync::Arc<Self> {
        std::sync::Arc::new(Self {
            effort: std::sync::Mutex::new(effort.map(str::to_string)),
            requests: Default::default(),
        })
    }

    fn requests(&self) -> usize {
        self.requests.load(std::sync::atomic::Ordering::SeqCst)
    }
}

#[async_trait::async_trait]
impl crate::provider::Provider for EffortProvider {
    async fn complete(
        &self,
        _messages: &[crate::message::Message],
        _tools: &[crate::message::ToolDefinition],
        _system: &str,
        _resume_session_id: Option<&str>,
    ) -> Result<crate::provider::EventStream> {
        self.requests
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Err(anyhow::anyhow!("request sent"))
    }

    fn name(&self) -> &str {
        "effort-mock"
    }

    fn fork(&self) -> std::sync::Arc<dyn crate::provider::Provider> {
        std::sync::Arc::new(Self {
            effort: std::sync::Mutex::new(self.effort.lock().unwrap().clone()),
            requests: self.requests.clone(),
        })
    }

    fn reasoning_effort(&self) -> Option<String> {
        self.effort.lock().unwrap().clone()
    }

    fn set_reasoning_effort(&self, effort: &str) -> Result<()> {
        if effort != "low" && effort != "medium" {
            anyhow::bail!("unsupported reasoning effort: {effort}");
        }
        *self.effort.lock().unwrap() = Some(effort.to_string());
        Ok(())
    }
}

async fn effort_agent(provider: &std::sync::Arc<EffortProvider>) -> crate::agent::Agent {
    let provider: std::sync::Arc<dyn crate::provider::Provider> = provider.clone();
    let registry = crate::tool::Registry::new(provider.clone()).await;
    crate::agent::Agent::new(provider, registry)
}

#[tokio::test]
async fn run_prepare_applies_effort_and_rejects_unsupported_before_request() {
    let (_guard, _temp) = isolated_home();
    let provider = EffortProvider::new(None);
    let mut agent = effort_agent(&provider).await;

    // Unsupported level: the helper fails, so the caller closes the agent and returns.
    let error = prepare_run_agent(&mut agent, None, Some("xhigh"))
        .expect_err("unsupported effort must fail before any request");
    assert!(error.to_string().contains("unsupported reasoning effort"));
    assert_eq!(provider.requests(), 0);

    // Supported level: applied, reported through the provider, still no request sent.
    prepare_run_agent(&mut agent, None, Some("medium")).expect("medium is supported");
    assert_eq!(provider.reasoning_effort().as_deref(), Some("medium"));
    assert_eq!(provider.requests(), 0);

    // No --effort: nothing changes.
    prepare_run_agent(&mut agent, None, None).expect("no effort is a no-op");
    assert_eq!(provider.reasoning_effort().as_deref(), Some("medium"));
}

#[tokio::test]
async fn run_prepare_effort_flag_wins_over_resumed_session_effort() {
    let (_guard, _temp) = isolated_home();
    let mut session = Session::create(None, Some("first prompt".to_string()));
    session.reasoning_effort = Some("low".to_string());
    session.save().expect("save session");

    let provider = EffortProvider::new(None);
    let mut agent = effort_agent(&provider).await;
    prepare_run_agent(&mut agent, Some(&session.id), Some("medium")).expect("prepare");
    assert_eq!(provider.reasoning_effort().as_deref(), Some("medium"));
}

#[tokio::test]
async fn run_ndjson_done_event_reports_effort() {
    let provider = EffortProvider::new(Some("medium"));
    let event = ndjson_done_event("sid", "p", provider.as_ref(), &NdjsonRunState::default());
    assert_eq!(event["type"], "done");
    assert_eq!(event["reasoning_effort"], "medium");

    let provider = EffortProvider::new(None);
    let event = ndjson_done_event("sid", "p", provider.as_ref(), &NdjsonRunState::default());
    assert!(event["reasoning_effort"].is_null());
}

#[tokio::test]
async fn run_report_reads_effort_from_provider() {
    let (_guard, _temp) = isolated_home();
    let provider = EffortProvider::new(Some("medium"));
    let agent = effort_agent(&provider).await;

    let report = run_command_report(&agent, provider.as_ref(), "ok".to_string());
    assert_eq!(report.reasoning_effort.as_deref(), Some("medium"));
    let value = serde_json::to_value(&report).expect("serialize report");
    assert_eq!(value["reasoning_effort"], "medium");

    let provider = EffortProvider::new(None);
    let agent = effort_agent(&provider).await;
    let value = serde_json::to_value(run_command_report(&agent, provider.as_ref(), String::new()))
        .expect("serialize report");
    assert!(value["reasoning_effort"].is_null());
}

#[test]
fn session_title_rejects_zero_max_cells() {
    use clap::Parser;
    let parse = |cells: &str| {
        crate::cli::args::Args::try_parse_from([
            "jcode",
            "session",
            "title",
            "fox",
            "--max-cells",
            cells,
        ])
    };
    assert!(parse("0").is_err());
    assert!(parse("1").is_ok());
}
