
/// Records the model each request names, so a test sees which model answered.
struct ModelEcho(std::sync::Mutex<Vec<String>>);

#[async_trait]
impl ChatProvider for ModelEcho {
    fn name(&self) -> &str {
        "echo"
    }
    async fn complete(&self, request: ChatRequest) -> Result<ChatResponse, ProviderError> {
        self.0.lock().unwrap().push(request.model.clone());
        Ok(ChatResponse::new(ChatMessage::text("assistant", "older turns discussed orders.")))
    }
}

fn ai(toml: &str) -> saya_config::ResolvedAi {
    saya_config::resolve(
        saya_config::ResolutionInput::new(saya_config::ConnectionsFile::default())
            .with_user(saya_config::ConfigFile::from_toml(toml).unwrap()),
    )
    .unwrap()
    .ai
}

/// A summarising side request uses `[ai] small_model`; unset it asks the main
/// model, exactly the request it always sent.
#[tokio::test]
async fn the_summariser_asks_the_small_model_when_one_is_set() {
    let state = turns(5);
    let history = state.provider_history();
    let plan = plan(&state.turns, &history).expect("long history plans");
    for (toml, expected) in [
        ("[ai]\nmodel = 'big'\nsmall_model = 'tiny'\n", "tiny"),
        ("[ai]\nmodel = 'big'\n", "big"),
    ] {
        let provider = ModelEcho(Default::default());
        summarise_side(&provider, &ai(toml), &plan).await.expect("summarises");
        assert_eq!(*provider.0.lock().unwrap(), vec![expected.to_string()]);
    }
}
