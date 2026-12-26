use crate::config::Config;
use crate::jobs::JobStore;
use crate::llm::{HttpLlmClient, LlmClient};
use crate::tasker::TaskerStore;
use std::sync::Arc;

#[derive(Clone)]
pub struct AppState {
    pub config: Config,
    pub jobs: JobStore,
    pub tasker: TaskerStore,
    pub llm: Arc<dyn LlmClient>,
}

impl AppState {
    pub fn new(config: Config) -> Self {
        let llm = HttpLlmClient::new(config.llm_base_url.clone(), config.llm_api_key.clone());
        Self {
            config,
            jobs: JobStore::new(),
            tasker: TaskerStore::new(),
            llm: Arc::new(llm),
        }
    }

    pub fn with_llm(config: Config, llm: Arc<dyn LlmClient>) -> Self {
        Self {
            config,
            jobs: JobStore::new(),
            tasker: TaskerStore::new(),
            llm,
        }
    }
}
