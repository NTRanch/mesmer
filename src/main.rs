//! mesmer — MCP stdio server (thin shell over the `mesmer` lib).
//!
//! Startup: load the XDG config file (see [`mesmer::config`]),
//! decode the build-validated embedded canon, open the store at
//! `$MESMER_DATA_DIR` (disclosure log at `$MESMER_STATE_DIR` when
//! set) — each env var overrides the config file's `data_dir` /
//! `state_dir`, which override the compiled-in contract (no data
//! dir named anywhere = refusal) — then serve. Modern protocol
//! era only (2026-07-28): `initialize` is refused at the stdio
//! front door by the era guard with the typed `-32022` error.
//!
//! Maintenance verb: `mesmer tools-list` prints the tools/list
//! payload as JSON (for surface measurement) and exits.

#![forbid(unsafe_code)]

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

use mesmer::canon::Canon;
use mesmer::config::Config;
use mesmer::guard;
use mesmer::server::{MesmerServer, tools_list_json};
use mesmer::store::{DATA_DIR_ENV, STATE_DIR_ENV, Store};
use mesmer::tools::Mesmer;
use rmcp::ServiceExt;
use rmcp::transport::async_rw::AsyncRwTransport;
use tokio::sync::Mutex;

/// Extract the `--config <path>` flag (and its `--config=<path>`
/// form) from the argument list, removing it. A flag with no
/// value is a startup error, not a silent default.
fn take_config_flag(args: &mut Vec<String>) -> Result<Option<PathBuf>, String> {
    let mut found: Option<PathBuf> = None;
    let mut index = 0;
    while index < args.len() {
        if args[index] == "--config" {
            if index + 1 >= args.len() {
                return Err("--config requires a value".to_string());
            }
            found = Some(PathBuf::from(args[index + 1].clone()));
            args.drain(index..=index + 1);
        } else if let Some(value) = args[index].strip_prefix("--config=") {
            found = Some(PathBuf::from(value.to_string()));
            args.remove(index);
        } else {
            index += 1;
        }
    }
    Ok(found)
}

fn load_state(config: &Config) -> Result<Mesmer, String> {
    let canon: Canon =
        serde_json::from_slice(include_bytes!(concat!(env!("OUT_DIR"), "/canon.json")))
            .map_err(|e| format!("compiled canon unreadable: {e}"))?;
    let dir = std::env::var_os(DATA_DIR_ENV)
        .map(PathBuf::from)
        .or_else(|| config.data_dir.clone())
        .ok_or_else(|| format!("{DATA_DIR_ENV} is not set; refusing to guess a data directory"))?;
    // The state dir is optional: unset keeps the legacy
    // single-directory layout (the disclosure log beside the
    // profiles). The deployed unit sets it to the XDG state
    // home, which activates the split (and the one-time,
    // hash-verified migration of a pre-split log).
    let state_dir = std::env::var_os(STATE_DIR_ENV)
        .map(PathBuf::from)
        .or_else(|| config.state_dir.clone())
        .unwrap_or_else(|| dir.clone());
    let store = Store::open_split(dir, state_dir)
        .map_err(|e| format!("store refused: {e}"))?
        .with_limits(config.profile_file_bytes_max, config.playlist_file_bytes_max);
    Ok(Mesmer::new(canon, store))
}

async fn run(state: Mesmer, config: &Config) -> std::io::Result<()> {
    let (client_side, server_side) = tokio::io::duplex(config.duplex_buffer_bytes);
    let (server_read, server_write) = tokio::io::split(server_side);
    let (client_read, client_write) = tokio::io::split(client_side);
    let stdout: guard::SharedStdout = Arc::new(Mutex::new(tokio::io::stdout()));
    let ordering = guard::Ordering::new();
    let handler = MesmerServer::new(state);
    let serve = tokio::spawn(async move {
        let transport = AsyncRwTransport::new_server(server_read, server_write);
        match handler.serve(transport).await {
            Ok(running) => running
                .waiting()
                .await
                .map(|_| ())
                .map_err(|e| std::io::Error::other(e.to_string())),
            // Bare EOF before any lifecycle frame is a clean end.
            Err(rmcp::service::ServerInitializeError::ConnectionClosed(_)) => Ok(()),
            Err(e) => Err(std::io::Error::other(e.to_string())),
        }
    });
    let mut pump = tokio::spawn(guard::pump(
        client_read,
        Arc::clone(&stdout),
        Arc::clone(&ordering),
    ));
    let guard_result = guard::run(tokio::io::stdin(), client_write, stdout, ordering).await;
    let serve_result = match serve.await {
        Ok(result) => result,
        Err(e) => Err(std::io::Error::other(e.to_string())),
    };
    let drain = std::time::Duration::from_secs(config.pump_drain_secs);
    if tokio::time::timeout(drain, &mut pump).await.is_err() {
        pump.abort();
    }
    guard_result.and(serve_result)
}

fn main() -> ExitCode {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let config_path = match take_config_flag(&mut args) {
        Ok(Some(path)) => path,
        Ok(None) => mesmer::config::default_config_path(),
        Err(e) => {
            eprintln!("mesmer: {e}");
            return ExitCode::FAILURE;
        }
    };
    if args.first().map(String::as_str) == Some("tools-list") {
        println!("{}", tools_list_json());
        return ExitCode::SUCCESS;
    }
    let config = match Config::load(&config_path) {
        Ok(config) => config,
        Err(e) => {
            eprintln!("mesmer: {e}");
            return ExitCode::FAILURE;
        }
    };
    let state = match load_state(&config) {
        Ok(state) => state,
        Err(e) => {
            eprintln!("mesmer: {e}");
            return ExitCode::FAILURE;
        }
    };
    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .worker_threads(config.worker_threads)
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(e) => {
            eprintln!("mesmer: cannot start runtime: {e}");
            return ExitCode::FAILURE;
        }
    };
    match runtime.block_on(run(state, &config)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("mesmer: serve loop ended: {e}");
            ExitCode::FAILURE
        }
    }
}
