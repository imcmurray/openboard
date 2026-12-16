//! `openboard-server` serves the board to the team; `openboard-server new-token` prints a token for
//! `team.json`.
//!
//! Settings come from the environment:
//! - `OPENBOARD_STORE`: the SQLite file (default `/data/OpenBoard.sqlite`).
//! - `OPENBOARD_TEAM`: the team file (default `/config/team.json`).
//! - `OPENBOARD_PEOPLE`: names and levels set on the Organization page (default `people.json` beside the store).
//! - `OPENBOARD_WEB`: the web app's files (default `/app/web`).
//! - `OPENBOARD_LISTEN`: the address to listen on (default `0.0.0.0:8080`).
//! - `OPENBOARD_BACKUPS`: a folder for nightly `export_json` backups (default unset: no backups).
//! - `OPENBOARD_BACKUP_KEEP`: how many backups to keep, 1 or more (default `14`).

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use openboard_server::app::{Server, router};
use openboard_server::backup;
use openboard_server::people::People;
use openboard_server::team::{Team, new_token};

fn setting(name: &str, default: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| default.to_string())
}

#[tokio::main]
async fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match arguments.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        [] | ["serve"] => match serve().await {
            Ok(()) => ExitCode::SUCCESS,
            Err(message) => {
                eprintln!("{message}");
                ExitCode::FAILURE
            }
        },
        ["new-token"] => {
            println!("{}", new_token());
            ExitCode::SUCCESS
        }
        _ => {
            eprintln!("Usage: openboard-server [serve | new-token]");
            ExitCode::FAILURE
        }
    }
}

async fn serve() -> Result<(), String> {
    let store = setting("OPENBOARD_STORE", "/data/OpenBoard.sqlite");
    let team_path = PathBuf::from(setting("OPENBOARD_TEAM", "/config/team.json"));
    let web = PathBuf::from(setting("OPENBOARD_WEB", "/app/web"));
    let listen = setting("OPENBOARD_LISTEN", "0.0.0.0:8080");

    let backups = backup::settings_from(
        std::env::var("OPENBOARD_BACKUPS").ok().as_deref(),
        std::env::var("OPENBOARD_BACKUP_KEEP").ok().as_deref(),
    )?;

    let team = Team::load(&team_path).map_err(|error| error.to_string())?;
    let people_path = match std::env::var("OPENBOARD_PEOPLE") {
        Ok(path) if !path.is_empty() => PathBuf::from(path),
        _ => Path::new(&store).parent().unwrap_or(Path::new(".")).join("people.json"),
    };
    let people = People::load(&people_path).map_err(|error| error.to_string())?;
    let server = Server::open_with_people(&team, people, &store, &web)?;
    let listener =
        tokio::net::TcpListener::bind(&listen).await.map_err(|error| format!("Can't listen on {listen}: {error}"))?;
    println!("OpenBoard is serving {} people from {store} on http://{listen}", team.people().len());
    if let Some(settings) = backups {
        let line = format!("Backups: every 24 h to {}, keeping {}", settings.directory.display(), settings.keep);
        // Not awaited: shutting down drops the task.
        backup::spawn(&store, settings)?;
        println!("{line}");
    }
    axum::serve(listener, router(server))
        .with_graceful_shutdown(stopped())
        .await
        .map_err(|error| format!("The server stopped: {error}"))
}

/// Ctrl-C in a terminal, or SIGTERM from `docker stop`.
async fn stopped() {
    let mut terminate =
        tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).expect("Can't listen for SIGTERM.");
    tokio::select! {
        _ = tokio::signal::ctrl_c() => {}
        _ = terminate.recv() => {}
    }
}
