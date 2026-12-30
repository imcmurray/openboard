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
//! - `OPENBOARD_TZ_OFFSET_MINUTES`: the server's time zone as minutes east of UTC, -840 to 840, for the
//!   date reminders fire on (default: read from `TZ` when it is `UTC` or `Etc/GMT±N`, else UTC).
//! - `OPENBOARD_DEVICE_TYPES`: device name prefixes and their types, like `ACME-LT-=Laptop,ACME-PC-=Desktop`
//!   (default unset: no types).

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use openboard_server::app::{Server, router};
use openboard_server::backup;
use openboard_server::devices;
use openboard_server::people::People;
use openboard_server::reminders;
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
    let tz = std::env::var("OPENBOARD_TZ_OFFSET_MINUTES").ok();
    let zone = std::env::var("TZ").ok();
    let offset = reminders::offset_minutes(tz.as_deref(), zone.as_deref())?;
    let device_types = devices::settings_from(std::env::var("OPENBOARD_DEVICE_TYPES").ok().as_deref())?;

    let team = Team::load(&team_path).map_err(|error| error.to_string())?;
    let people_path = match std::env::var("OPENBOARD_PEOPLE") {
        Ok(path) if !path.is_empty() => PathBuf::from(path),
        _ => Path::new(&store).parent().unwrap_or(Path::new(".")).join("people.json"),
    };
    let people = People::load(&people_path).map_err(|error| error.to_string())?;
    let server = Server::open_with_people(&team, people, &store, &web)?.with_device_types(device_types);
    let listener =
        tokio::net::TcpListener::bind(&listen).await.map_err(|error| format!("Can't listen on {listen}: {error}"))?;
    println!("OpenBoard is serving {} people from {store} on http://{listen}", team.people().len());
    if let Some(settings) = backups {
        let line = format!("Backups: every 24 h to {}, keeping {}", settings.directory.display(), settings.keep);
        // Not awaited: shutting down drops the task.
        backup::spawn(&store, settings)?;
        println!("{line}");
    }
    // Not awaited: shutting down drops the task.
    reminders::spawn(&store, offset)?;
    println!("Reminders: checked every 15 min (UTC{offset:+} minutes)");
    if tz.as_deref().is_none_or(|value| value.trim().is_empty()) && reminders::tz_needs_hint(zone.as_deref()) {
        println!("Reminders use UTC dates; set OPENBOARD_TZ_OFFSET_MINUTES (minutes east of UTC) for your time zone.");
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
