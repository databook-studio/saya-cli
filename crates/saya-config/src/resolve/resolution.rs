use super::prices::PricedModel;
use super::*;

pub fn resolve(input: ResolutionInput) -> Result<ResolvedConfig, ConfigError> {
    let mut file = ConfigFile::default();
    let mut recorder = Recorder::default();
    if let Some(user) = input.user.as_ref() {
        require_unique_endpoints(&user.ai.endpoints)?;
        merge(&mut file, user, &mut recorder, SettingSource::UserFile);
    }
    let protected = snapshot_protected(&file);
    // Editors may offer `bypass` only on the user layer's word: a project
    // file cannot state it even when the launch trusts the project config.
    let user_allows_bypass_in_editors = file.permissions.allow_bypass_in_editors;
    // Likewise the remembered choices: no project file turns them on or off.
    let user_memory_choices = file.memory.choices;
    let user_model = file.ai.model.clone();
    let provenance_before_project = recorder.snapshot();
    if let Some(project) = input.project.as_ref() {
        require_unique_endpoints(&project.ai.endpoints)?;
        // A project-layer `[host_commands]` is a hard refusal — not a
        // revert: a model-writable file must never shape unsandboxed
        // execution (not enable it, not widen its timeout, not name its
        // env), and `--trust-project-config` does not unlock it.
        if !project.host_commands.pass_env.is_empty()
            || project.host_commands.timeout_seconds.is_some()
        {
            return Err(ConfigError::HostCommandsFromProject);
        }
        // A project-layer `[session_commands]` is a hard refusal — not a
        // revert: a model-writable deny could name every program the
        // session's work needs, herding it onto the unsandboxed host lane.
        if !project.session_commands.deny.is_empty() {
            return Err(ConfigError::SessionCommandsFromProject);
        }
        merge(
            &mut file,
            project,
            &mut recorder,
            SettingSource::ProjectFile,
        );
    }
    let ignored_project_overrides = if input.cli.trust_project_config {
        // Trusted or not, the project never supplied `allow_bypass_in_editors`.
        recorder.rollback(
            &["permissions.allow_bypass_in_editors".to_owned()],
            &provenance_before_project,
        );
        Vec::new()
    } else {
        let ignored = revert_untrusted(&mut file, &protected, input.named_by_user);
        // The boundary reverted those keys to their trusted values, so the
        // recorder rolls them back to what they were attributed as before
        // the project layer merged — the ignored list is the key set.
        recorder.rollback(&ignored, &provenance_before_project);
        ignored
    };
    file.memory.choices = user_memory_choices;
    // `[ai] price_*` is the price of the model stated beside it. A project may
    // choose another model, which that price says nothing about.
    let priced_model = match (user_model, file.ai.model.clone()) {
        (_, stated) if input.cli.trust_project_config => PricedModel::Stated(stated),
        (None, Some(_)) => PricedModel::Unknown,
        (stated, _) => PricedModel::Stated(stated),
    };
    let env_file_source = |var: &str| SettingSource::EnvFile {
        var: var.to_owned(),
    };
    let process_env_source = |var: &str| SettingSource::Env {
        var: var.to_owned(),
    };
    apply_env(&mut file, &input.env_file, &mut recorder, &env_file_source)?;
    apply_env(
        &mut file,
        &input.process_env,
        &mut recorder,
        &process_env_source,
    )?;
    apply_cli(&mut file, &input.cli, &mut recorder);
    // `spending.toml` is the user's, and the only place that states these.
    for (key, stated) in [
        ("limits.day_cost_usd", input.spending.day_cost_micros),
        ("limits.month_cost_usd", input.spending.month_cost_micros),
    ] {
        if stated.is_some() {
            recorder.record(key, SettingSource::UserFile);
        }
    }
    if !input.spending.prices.is_empty() {
        recorder.record("ai.prices", SettingSource::UserFile);
    }
    // The first-run choice: with no provider stated by any layer, one known
    // provider key in the environment names it. Two or more are refused here,
    // before any resolved setting is built, so no surface can guess.
    crate::provider_auto::apply(
        &mut file,
        &input.process_env,
        &mut recorder,
        input.cli.prompted_provider,
    )?;
    // `profile_name` mirrors the selection chain below: the flag, then the
    // process environment, then `default_profile` (as attributed by the
    // merge), then the single-profile inference as a plain default.
    let profile_source = if input.cli.profile.is_some() {
        Some(SettingSource::Cli {
            flag: "--profile".into(),
        })
    } else if input.process_env.contains_key("SAYA_PROFILE") {
        Some(SettingSource::Env {
            var: "SAYA_PROFILE".into(),
        })
    } else {
        recorder
            .origin_of("default_profile")
            .map(|origin| origin.source.clone())
    };
    let selected = input
        .cli
        .profile
        .or_else(|| input.process_env.get("SAYA_PROFILE").cloned())
        .or(file.default_profile.clone())
        .or_else(|| {
            (input.connections.profiles.len() == 1)
                .then(|| input.connections.profiles.keys().next().cloned())
                .flatten()
        });
    if selected.is_none() && input.connections.profiles.len() > 1 {
        return Err(ConfigError::MissingProfile);
    }
    if let Some(source) = profile_source {
        recorder.record_reference("profile_name", source, None);
    }
    let environment_profile = input.env_file.contains_key("SAYA_DB_TYPE")
        || input.process_env.contains_key("SAYA_DB_TYPE");
    let profile = selected
        .as_ref()
        .map(|name| match input.connections.profiles.get(name).cloned() {
            Some(profile) => Ok(Some(profile)),
            None if environment_profile => Ok(None),
            None => Err(ConfigError::UnknownProfile(name.clone())),
        })
        .transpose()?
        .flatten();
    let profile = overlay_database_environment(profile, &input.env_file, &input.process_env)?;
    let tools = crate::tools::resolve(&file.tools)?;
    let web_search = crate::web_search::resolve(&file.web_search)?;
    let mcp_servers = crate::mcp::resolve(&file.mcp_servers, file.tools.mcp_search_threshold)?;
    let mut permissions = crate::permissions::resolve(&file.permissions);
    permissions.allow_bypass_in_editors = user_allows_bypass_in_editors.unwrap_or(false);
    let memory = crate::memory::resolve(&file.memory)?;
    let instructions = crate::instructions::resolve(&file.instructions)?;
    let coding = crate::coding::resolve(&file.job)?;
    let agents = crate::agents::resolve(&file.agents)?;
    let limits = crate::limits::resolve(&file.limits, &input.spending)?;
    // The model is needed before the budget: an unset budget derives from the
    // model's window, whether the user declared it or the built-in table knows
    // the model. A layer-stated budget always wins.
    let provider = file
        .ai
        .provider
        .unwrap_or(ProviderName::from(AiProvider::Ollama));
    let model = file
        .ai
        .model
        .clone()
        .or_else(|| provider.preset_model().map(str::to_owned))
        // A Bedrock model id is never an Ollama tag, so it has its own default.
        .or_else(|| {
            (provider.protocol() == AiProvider::Bedrock)
                .then(|| crate::default_model(AiProvider::Bedrock).to_owned())
        })
        .unwrap_or_else(|| crate::default_model(crate::AiProvider::Ollama).into());
    let base_url = file
        .ai
        .base_url
        .clone()
        .or_else(|| provider.preset_base_url().map(str::to_owned));
    let api = crate::openai_api::resolve_api(
        "ai.api",
        provider.protocol(),
        base_url.as_deref(),
        &model,
        file.ai.api,
    )?;
    let known_window = file
        .ai
        .context_window_tokens
        .or_else(|| crate::context_window_tokens(&model));
    let (context_byte_budget, window_raised_budget) = match file.ai.context_byte_budget {
        Some(value) => (value, false),
        None => match known_window {
            // A window whose derivation clamps to the historical floor leaves
            // the built-in default in place, so it is reported as the default;
            // only a window that actually raises the budget is window-derived.
            Some(tokens) => {
                let derived = derive_context_byte_budget(tokens);
                (derived, derived != DEFAULT_CONTEXT_BYTE_BUDGET)
            }
            None => (DEFAULT_CONTEXT_BYTE_BUDGET, false),
        },
    };
    if window_raised_budget {
        recorder.record("ai.context_byte_budget", SettingSource::WindowDerived);
    }
    require_context_byte_budget(context_byte_budget)?;
    require_context_window_tokens(file.ai.context_window_tokens)?;
    let prices = super::prices::resolve_prices(&file.ai)?;
    let named = &input.spending.prices;
    let price_book = super::prices::book(prices, priced_model.or_running(&model), named);
    require_compaction_trigger_percent(file.ai.compaction_trigger_percent)?;
    let compaction_trigger_percent = file
        .ai
        .compaction_trigger_percent
        .unwrap_or(DEFAULT_COMPACTION_TRIGGER_PERCENT);
    let retry_delays_ms = file
        .ai
        .retry_delays_ms
        .clone()
        .unwrap_or_else(|| DEFAULT_RETRY_DELAYS_MS.to_vec());
    require_retry_delays(&retry_delays_ms)?;
    let stall_timeout_seconds = file
        .ai
        .stall_timeout_seconds
        .unwrap_or(DEFAULT_STALL_TIMEOUT_SECONDS);
    require_stall_timeout(stall_timeout_seconds)?;
    let candidates = file.run.candidates.unwrap_or(DEFAULT_CANDIDATES);
    require_candidates(candidates)?;
    let jobs = crate::jobs::resolve(&file.jobs)?;
    let host_commands = crate::jobs::resolve_host_commands(file.host_commands.clone())?;
    let session_deny = crate::jobs::resolve_session_deny(file.session_commands.clone())?;
    let ai = ResolvedAi {
        provider: provider.protocol(),
        preset: provider.preset().map(|row| row.name),
        model,
        small_model: file.ai.small_model.clone(),
        // Cloned, not moved: the endpoint map inherits these same fields as
        // its fallback, and the file is read again by `resolve_endpoints`.
        base_url,
        api_key: file
            .ai
            .api_key
            .clone()
            .or_else(|| provider.preset_api_key()),
        allow_data_sharing: file.ai.allow_data_sharing.unwrap_or(false),
        temperature: file.ai.temperature.unwrap_or(0.1),
        timeout_seconds: file.ai.timeout_seconds.unwrap_or(60),
        idle_timeout_seconds: file.ai.idle_timeout_seconds.unwrap_or(90),
        request_timeout_seconds: file.ai.request_timeout_seconds.unwrap_or(600),
        stall_timeout_seconds,
        max_output_tokens: file.ai.max_output_tokens,
        reasoning_effort: file.ai.reasoning_effort,
        app_attribution: file.ai.app_attribution.unwrap_or(true),
        api,
        context_byte_budget,
        context_window_tokens: file.ai.context_window_tokens,
        accepts_images: file.ai.accepts_images,
        prices,
        show_thinking: file.ai.show_thinking.unwrap_or(false),
        compaction: file.ai.compaction.unwrap_or_default(),
        compaction_trigger_percent,
        retry_delays_ms,
        cloud: crate::cloud::resolve(file.ai.cloud.as_ref())?,
    };
    let endpoints = resolve_endpoints(&file.ai, &ai)?;
    let roles = crate::roles::resolve_roles(
        &file.ai.roles,
        &file.ai.review,
        &file.ai.escalation,
        &endpoints,
    )?;
    let mut provenance = recorder.finish();
    apply_user_facing_defaults(&mut provenance, &endpoints);
    apply_job_defaults(&mut provenance);
    apply_agents_defaults(&mut provenance);
    apply_tools_defaults(&mut provenance);
    let hooks = crate::hooks::resolve(&file.hooks)?;
    Ok(ResolvedConfig {
        profile_name: selected,
        profile,
        ai,
        prices: price_book,
        coding,
        agents,
        tools,
        hooks,
        web_search,
        mcp_servers,
        permissions,
        limits,
        max_rows: file.run.max_rows.unwrap_or(1000),
        read_only: file.run.read_only.unwrap_or(true),
        candidates,
        jobs,
        host_commands,
        session_deny,
        query_timeout_seconds: file.run.query_timeout_seconds.unwrap_or(60),
        output_format: file.output.format.unwrap_or(OutputFormat::Text),
        output_color: file.output.color.unwrap_or(ColorChoice::Auto),
        ui_theme: file.ui.theme.unwrap_or(ThemeChoice::Auto),
        ui_notifications: file.ui.notifications.unwrap_or(true),
        ui_notify_after_seconds: file.ui.notify_after_seconds.unwrap_or(30),
        ui_update_check: file.ui.update_check.unwrap_or(true),
        ui_status_cost: file.ui.status_cost.unwrap_or(true),
        memory,
        instructions,
        ignored_project_overrides,
        endpoints,
        roles,
        provenance,
    })
}
