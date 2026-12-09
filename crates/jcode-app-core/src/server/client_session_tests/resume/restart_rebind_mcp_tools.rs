#[tokio::test]
async fn restart_rebind_restores_session_with_mcp_tools() -> Result<()> {
    let _guard = crate::storage::lock_test_env();
    let (_runtime, prev_runtime) = setup_runtime_dir()?;

    // A session persisted on disk with no live agent: the state after a daemon
    // restart. Resume rebuilds it, and the registry it uses must end with `mcp`.
    let target_session_id = "session_restart_rebind_mcp";
    let mut persisted = crate::session::Session::create_with_id(
        target_session_id.to_string(),
        None,
        Some("Restart Rebind MCP".to_string()),
    );
    persisted.save()?;

    let provider: Arc<dyn Provider> = Arc::new(MockProvider);
    let connection_registry = Registry::new(provider.clone()).await;
    let connection_agent = Arc::new(Mutex::new(build_test_agent_with_id(
        provider.clone(),
        connection_registry.clone(),
        "session_restart_connection_temp",
        Vec::new(),
    )));
    let sessions = Arc::new(crate::server::session_manager::SessionManager::from_agents(
        HashMap::from([(
            "session_restart_connection_temp".to_string(),
            Arc::clone(&connection_agent),
        )]),
    ));
    let shutdown_signals = Arc::new(RwLock::new(HashMap::<String, InterruptSignal>::new()));
    let soft_interrupt_queues: SessionInterruptQueues = Arc::new(RwLock::new(HashMap::new()));
    let client_connections = Arc::new(RwLock::new(HashMap::<String, ClientConnectionInfo>::new()));
    let client_debug_state = Arc::new(RwLock::new(crate::server::debug::ClientDebugState::default()));
    let swarm_members = Arc::new(RwLock::new(HashMap::<String, SwarmMember>::new()));
    let swarms_by_id = Arc::new(RwLock::new(HashMap::<String, HashSet<String>>::new()));
    let file_touch = FileTouchService::new();
    let channel_subscriptions = Arc::new(RwLock::new(HashMap::<
        String,
        HashMap<String, HashSet<String>>,
    >::new()));
    let channel_subscriptions_by_session = Arc::new(RwLock::new(HashMap::<
        String,
        HashMap<String, HashSet<String>>,
    >::new()));
    let swarm_plans = Arc::new(RwLock::new(HashMap::<String, VersionedPlan>::new()));
    let swarm_coordinators = Arc::new(RwLock::new(HashMap::<String, String>::new()));
    let client_count = Arc::new(RwLock::new(1usize));
    let (writer, _peer_stream) = test_writer()?;
    let (client_event_tx, _client_event_rx) = mpsc::unbounded_channel::<ServerEvent>();
    let event_history = Arc::new(RwLock::new(VecDeque::<SwarmEvent>::new()));
    let event_counter = Arc::new(std::sync::atomic::AtomicU64::new(0));
    let (swarm_event_tx, _swarm_event_rx) = broadcast::channel::<SwarmEvent>(8);
    let mcp_pool = Arc::new(crate::mcp::SharedMcpPool::from_default_config());
    let mut client_selfdev = false;
    let mut client_session_id = "session_restart_connection_temp".to_string();

    tokio::time::timeout(
        std::time::Duration::from_secs(10),
        handle_resume_session(
            55,
            target_session_id.to_string(),
            None,
            None,
            false,
            None,
            true,
            &mut client_selfdev,
            &mut client_session_id,
            "conn_restart",
            &connection_agent,
            &provider,
            &connection_registry,
            &sessions,
            &shutdown_signals,
            &soft_interrupt_queues,
            &client_connections,
            &client_debug_state,
            &swarm_members,
            &swarms_by_id,
            &file_touch,
            &channel_subscriptions,
            &channel_subscriptions_by_session,
            &swarm_plans,
            &swarm_coordinators,
            &client_count,
            &writer,
            &"test-server".to_string(),
            &"test-icon".to_string(),
            &client_event_tx,
            &mcp_pool,
            &event_history,
            &event_counter,
            &swarm_event_tx,
            false,
            false,
        ),
    )
    .await??;

    assert_eq!(client_session_id, target_session_id);
    let restored_agent = sessions
        .read()
        .await
        .get(target_session_id)
        .cloned()
        .expect("restored target must be registered");
    let names = restored_agent.lock().await.registry().tool_names().await;
    assert!(
        names.iter().any(|n| n == "mcp"),
        "restart-rebound session must expose the mcp tool, got {names:?}"
    );

    restore_runtime_dir(prev_runtime);
    Ok(())
}
