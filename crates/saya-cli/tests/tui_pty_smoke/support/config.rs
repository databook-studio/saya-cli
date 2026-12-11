struct ScratchConfig {
    config: PathBuf,
    connections: PathBuf,
}

#[cfg(feature = "databases")]
/// Whether the scratch config turns `[memory]` on. `Off` writes no `[memory]`
/// table (the original smoke test); `Assisted` writes `[memory] mode =
/// 'assisted'` — the section every failing demo tape ran.
#[derive(Copy, Clone)]
enum Memory {
    Off,
    Assisted,
}

#[cfg(feature = "databases")]
/// Writes a minimal, offline config + connections file under `home`. No
/// `--env-file`, the offline `ollama` provider stated so the ready screen
/// paints, and a single `demo` profile pointing at a scratch SQLite file the
/// test never queries. The profile name leads the
/// status line as `demo │ smoke`. When `memory` is
/// `Assisted` the config adds `[memory] mode = 'assisted'`, the suspect path
/// for defect #51; `Off` keeps the original no-`[memory]` shape.
///
/// The database file is created empty — a valid empty SQLite database. T19
/// switched `saya` to the new surface, which composes its session through the
/// line front's own composition: the configured profile's connection is opened
/// at launch, where the old surface left it unopened until the first query. A
/// profile naming a missing file is a startup failure for both surfaces now
/// ("SQLite connection failed"), so the fixture must hand the launch a real
/// file — exactly what `interactive_tui` has always done.
fn write_scratch_config(home: &Path, memory: Memory) -> ScratchConfig {
    let config = home.join("config.toml");
    let memory_section = match memory {
        Memory::Off => String::new(),
        Memory::Assisted => "\n[memory]\nmode = 'assisted'\n".to_string(),
    };
    std::fs::write(
        &config,
        // An offline provider is stated so the ready screen paints whatever
        // the host exports; `ollama` needs no credentials and no request is
        // sent. The optional [memory] section is the only difference between
        // the rungs.
        format!("[ai]\nprovider = 'ollama'\nmodel = 'smoke'\n\n[run]\nmax_rows = 10\n{memory_section}"),
    )
    .unwrap();

    let database = home.join("demo.sqlite3");
    std::fs::write(&database, b"").expect("the demo db file is created");
    let connections = home.join("connections.toml");
    std::fs::write(
        &connections,
        format!(
            "[profiles.demo]\ntype = 'sqlite'\npath = '{}'\n",
            database.display()
        ),
    )
    .unwrap();

    ScratchConfig {
        config,
        connections,
    }
}

/// The docker pagila profile, mirrored from `.saya/connections.toml` so rung 3
/// does not depend on the developer's checked-in file (the test owns its
/// scratch HOME). The password is an env reference; `run_saya_schema_refresh`
/// sets the env value, never inlining it.
const DOCKER_POSTGRES_PASSWORD_ENV: &str = "SAYA_DOCKER_POSTGRES_PASSWORD";

/// Writes a config + connections pointing at the local docker pagila profile
/// (`docker_postgres`, port 5434) with memory on. The model is the offline
/// `smoke` placeholder — the splash and the schema refresh never call the
/// provider — and the password stays an env reference, never inlined. Used by
/// rung 3 only.
fn write_docker_config(home: &Path) -> ScratchConfig {
    let config = home.join("config.toml");
    std::fs::write(
        &config,
        // Memory on, default profile = docker_postgres. The offline provider
        // is stated so the ready screen paints whatever the host exports; the
        // splash sends no request and `connection schema --refresh` reads no
        // model.
        "[ai]\nprovider = 'ollama'\nmodel = 'smoke'\n\n[run]\nmax_rows = 10\n\n\
         default_profile = 'docker_postgres'\n\n[memory]\nmode = 'assisted'\n",
    )
    .unwrap();

    let connections = home.join("connections.toml");
    std::fs::write(
        &connections,
        // Mirrors .saya/connections.toml's docker_postgres profile. The
        // password is an env reference to DOCKER_POSTGRES_PASSWORD_ENV (the
        // env var name, not the Rust const) — run_saya_schema_refresh sets
        // that env var in the child; the value is never inlined in config.
        format!(
            "[profiles.docker_postgres]\n\
             type = 'postgresql'\n\
             host = '127.0.0.1'\n\
             port = 5434\n\
             database = 'pagila'\n\
             user = 'databook'\n\
             password = {{ env = '{DOCKER_POSTGRES_PASSWORD_ENV}' }}\n\
             sslmode = 'disable'\n"
        ),
    )
    .unwrap();

    ScratchConfig {
        config,
        connections,
    }
}
