//! `_saya/setup/local`: which local model runtimes answer on this machine,
//! and the models each serves. It is the discovery `saya setup` runs, with its
//! bounds (300 ms to connect, 1.5 s in all, four at a time) and its rule that
//! a probe never leaves the machine: an address the host names must be a
//! loopback one, and is tried as each runtime. A runtime is looked for only
//! when this is asked.

use std::rc::Rc;

use serde_json::{Value, json};

use super::server::Server;
use super::updates::one_line;
use super::wire::{self, INVALID_PARAMS};
use crate::local_models::{Found, Limits, Runtime, Target, default_targets, discover_with};

/// Extra addresses one request may name, and models one runtime lists.
pub(super) const MAX_HOSTS: usize = 4;
pub(super) const MAX_LOCAL_MODELS: usize = 200;

const RUNTIMES: [Runtime; 4] = [
    Runtime::Ollama,
    Runtime::LmStudio,
    Runtime::LlamaCpp,
    Runtime::Vllm,
];

/// The targets the extra `hosts` name, or why one is refused.
fn extra_targets(params: &Value) -> Result<Vec<Target>, String> {
    let Some(hosts) = params.get("hosts") else {
        return Ok(Vec::new());
    };
    let hosts = hosts
        .as_array()
        .ok_or("hosts must be an array of base URLs")?;
    if hosts.len() > MAX_HOSTS {
        return Err(format!("hosts takes at most {MAX_HOSTS} addresses"));
    }
    let mut targets = Vec::new();
    for host in hosts {
        let text = host.as_str().ok_or("hosts must be an array of base URLs")?;
        let url = url::Url::parse(text).map_err(|_| "a host must be an absolute URL".to_owned())?;
        if !matches!(url.scheme(), "http" | "https") {
            return Err("a host must be an http or https URL".into());
        }
        let name = url.host_str().ok_or("a host must name a machine")?;
        let port = url.port_or_known_default().unwrap_or(80);
        for runtime in RUNTIMES {
            let target = Target::new(runtime, name, port)
                .map_err(|_| "a host must be a loopback address (localhost or 127.0.0.1)")?;
            targets.push(target);
        }
    }
    Ok(targets)
}

fn runtime_id(runtime: Runtime) -> &'static str {
    match runtime {
        Runtime::Ollama => "ollama",
        Runtime::LmStudio => "lmstudio",
        Runtime::LlamaCpp => "llamacpp",
        Runtime::Vllm => "vllm",
    }
}

fn rows(found: Vec<Found>) -> Vec<Value> {
    let mut seen = Vec::new();
    let mut rows = Vec::new();
    for runtime in found {
        if seen.contains(&runtime.base_url) {
            continue;
        }
        let models: Vec<String> = runtime
            .models
            .iter()
            .take(MAX_LOCAL_MODELS)
            .map(|model| one_line(&model.id))
            .collect();
        rows.push(json!({
            "id": runtime_id(runtime.runtime),
            "name": runtime.runtime.display(),
            "baseUrl": runtime.base_url,
            "models": models,
        }));
        seen.push(runtime.base_url);
    }
    rows
}

impl Server {
    pub(super) fn setup_local(self: &Rc<Self>, id: &Value, params: &Value) -> Option<String> {
        let mut targets = default_targets();
        match extra_targets(params) {
            Ok(extra) => targets.extend(extra),
            Err(message) => return Some(wire::error(id, INVALID_PARAMS, &message)),
        }
        let (server, id) = (Rc::clone(self), id.clone());
        self.tasks.borrow_mut().spawn_local(async move {
            let found = discover_with(&targets, Limits::default()).await;
            let checked = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
            let answer = json!({"runtimes": rows(found), "checkedAt": checked});
            server.out.send(wire::response(&id, answer)).await;
        });
        None
    }
}
