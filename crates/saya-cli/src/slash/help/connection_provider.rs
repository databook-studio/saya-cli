fn command_help_connection_provider(name: &str) -> Option<&'static str> {
    match name {
        #[cfg(feature = "databases")]
        "connect" => {
            Some("connect <profile> — set the active database profile. Example: /connect prod")
        }
        #[cfg(feature = "databases")]
        "connections" => Some(
            "connections — list configured database connection profiles. Example: /connections",
        ),
        #[cfg(feature = "databases")]
        "include" => Some(
            "include <profile> — include an additional database profile. Example: /include staging",
        ),
        #[cfg(feature = "databases")]
        "exclude" => {
            Some("exclude <profile> — exclude a database profile. Example: /exclude staging")
        }
        "provider" => {
            Some("provider [name] — set the AI provider, or list the choices (a picker in the full-screen terminal). Example: /provider groq")
        }
        "model" => Some("model [name] — set the AI model, or list the choices (a picker in the full-screen terminal). Example: /model gpt-4o"),
        "privacy" => {
            Some("privacy [on|off] — view or toggle cloud data sharing. Example: /privacy off")
        }
        "approvals" => Some(
            "approvals [ask|accept-edits|plan|bypass|read-only|never] — deprecated alias of /mode, \
             removed in the next release; it runs the same switch in the same words. \
             Example: /approvals ask",
        ),
        "mode" => Some(
            "mode [ask|accept-edits|plan|bypass|read-only|never] — view or set the session's consent \
             mode: one axis, where `read-only` and `never` are modes like the rest. `ask` puts every \
             call to you; `accept-edits` pre-answers the workspace file family (`write`, `edit`) and \
             asks for everything else; `plan` is the task posture — write-shaped tools are hidden \
             from the model and refuse before the approval match runs, so Plan still denies writes \
             under `bypass` (bypass auto-allows reads; Plan refuses writes); `read-only` runs \
             read-shaped calls and denies every call that would need approval; `never` denies every \
             call that would need approval; `bypass` runs every call without asking and is \
             reachable only where `[permissions] allow_bypass` is true in your user configuration. \
             What Plan guarantees is that a write attempt fails — hidden definitions, engine denial, \
             derived write permits off; ending with a plan rather than a half-done edit is what the \
             model is asked to do, not what Plan guarantees. `build` is an alias for `ask`. \
             Example: /mode plan",
        ),
        #[cfg(feature = "databases")]
        "schema" => Some(
            "schema [refresh] — display or refresh database schema context. Example: /schema refresh",
        ),
        #[cfg(feature = "databases")]
        "sql" => Some(
            "sql <query> — execute a raw SQL query directly. Example: /sql SELECT * FROM users LIMIT 10;",
        ),
        _ => None,
    }
}
