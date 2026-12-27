#![cfg_attr(windows, windows_subsystem = "windows")]

mod accounts;
mod acp;
mod config;
mod git;
mod gui;
mod host_mcp;
mod mcp;
mod server;
mod session;
mod state;
mod terminal;
mod update;
mod voice;
mod wsl;

use state::AppState;
use std::sync::Arc;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if let Some(pos) = args.iter().position(|a| a == "--dist") {
        if let Some(dir) = args.get(pos + 1) {
            std::env::set_var("AGY_DESKTOP_DIST_DIR", dir);
        }
    }
    if args.iter().any(|a| a == "--debug") {
        std::env::set_var("AGY_DESKTOP_DEBUG", "1");
    }

    #[cfg(windows)]
    {
        let server_only = args.iter().any(|a| a == "--server");
        let port = parse_port(&args, if server_only { 8787 } else { 0 });
        if !server_only {
            match start_backend_and_window(port) {
                Ok(()) => return,
                Err(e) => {
                    eprintln!("agy-desktop failed: {e}");
                    std::process::exit(1);
                }
            }
        } else {
            if let Err(e) = run_headless(port) {
                eprintln!("agy-desktop failed: {e}");
                std::process::exit(1);
            }
        }
    }

    #[cfg(not(windows))]
    {
        let port = parse_port(&args, 8787);
        if let Err(e) = run_headless(port) {
            eprintln!("agy-desktop failed: {e}");
            std::process::exit(1);
        }
    }
}

fn parse_port(args: &[String], default: u16) -> u16 {
    args.iter()
        .position(|a| a == "--port")
        .and_then(|i| args.get(i + 1))
        .and_then(|p| p.parse::<u16>().ok())
        .unwrap_or(default)
}

#[cfg(windows)]
fn start_backend_and_window(port: u16) -> Result<(), String> {
    type BackendReady = (String, tokio::runtime::Handle, Arc<AppState>);
    let (tx, rx) = std::sync::mpsc::channel::<Result<BackendReady, String>>();
    std::thread::spawn(move || {
        let rt = match tokio::runtime::Builder::new_multi_thread().enable_all().build() {
            Ok(rt) => rt,
            Err(e) => {
                let _ = tx.send(Err(e.to_string()));
                return;
            }
        };
        let handle = rt.handle().clone();
        rt.block_on(async move {
            let state = AppState::new();
            let token = state.api_token.clone();
            let app = server::build_router(state.clone());
            let listener = match tokio::net::TcpListener::bind(("127.0.0.1", port)).await {
                Ok(l) => l,
                Err(e) => {
                    let _ = tx.send(Err(e.to_string()));
                    return;
                }
            };
            let addr = listener.local_addr().map(|a| a.to_string()).unwrap_or_default();
            let _ = tx.send(Ok((format!("http://{addr}/?token={token}"), handle, state)));
            if let Err(e) = axum::serve(listener, app).await {
                eprintln!("server error: {e}");
            }
        });
    });
    let (url, handle, shutdown_state) = rx.recv().map_err(|e| e.to_string())??;
    let close_to_tray = shutdown_state.close_to_tray.clone();
    gui::run(
        url,
        move || {
            let _ = handle.block_on(async move {
                shutdown_state.shutdown().await;
            });
        },
        close_to_tray,
    )
}

#[cfg(not(windows))]
fn start_backend_and_window(_port: u16) -> Result<(), String> {
    Ok(())
}

fn run_headless(port: u16) -> Result<(), String> {
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    rt.block_on(async move {
        let state: Arc<AppState> = AppState::new();
        let token = state.api_token.clone();
        let app = server::build_router(state);
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", port))
            .await
            .map_err(|e| format!("bind failed: {e}"))?;
        let addr = listener.local_addr().map_err(|e| e.to_string())?;
        println!("agy-desktop backend listening on http://{addr}/?token={token}");
        axum::serve(listener, app).await.map_err(|e| e.to_string())
    })
}
