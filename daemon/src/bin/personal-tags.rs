// SPDX-FileCopyrightText: 2026 Personal tags contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! `personal-tags`: synchronizes the tags of files synced by the Nextcloud desktop client.

use clap::{Parser, Subcommand};
use personal_tags_daemon::secrets::{FileStore, KeyringStore, SecretStore, StoredLogin};
use personal_tags_daemon::{api, client_config, daemon, login, socket, tags};
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

#[derive(Parser)]
#[command(
    name = "personal-tags",
    version,
    about = "Synchronizes Finder and file manager tags of Nextcloud-synced files with the personal tags app"
)]
struct Cli {
    /// The desktop client's configuration file
    #[arg(long, global = true)]
    client_config: Option<PathBuf>,
    /// Keep app passwords in this file (mode 600) instead of the system keyring
    #[arg(long, global = true)]
    credentials_file: Option<PathBuf>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Allow the daemon to access your accounts (opens Login Flow v2 in the browser)
    Login {
        /// Only this account's server
        #[arg(long)]
        server: Option<String>,
    },
    /// Forget the stored credentials
    Logout {
        #[arg(long)]
        server: Option<String>,
    },
    /// Show which accounts and folders can be synced
    Status,
    /// Synchronize tags until stopped
    Run {
        /// Sync once and exit
        #[arg(long)]
        once: bool,
        /// The daemon's state database
        #[arg(long)]
        state: Option<PathBuf>,
        /// The desktop client's integration socket
        #[arg(long)]
        socket: Option<PathBuf>,
        /// Seconds between change feed polls without notify_push (at least 10)
        #[arg(long, default_value_t = 60, value_parser = clap::value_parser!(u64).range(10..))]
        poll_interval: u64,
        /// Seconds between full checks of all files
        #[arg(long, default_value_t = 1800)]
        scan_interval: u64,
    },
}

fn accounts(cli: &Cli) -> Result<Vec<client_config::ClientAccount>, String> {
    let path = cli
        .client_config
        .clone()
        .or_else(client_config::default_path)
        .ok_or("cannot find the desktop client configuration")?;
    client_config::load(&path).map_err(|error| error.to_string())
}

fn default_state_path() -> Option<PathBuf> {
    let dirs = directories::ProjectDirs::from("com.github", "michael-markl", "personal-tags")?;
    Some(
        dirs.state_dir()
            .unwrap_or_else(|| dirs.data_local_dir())
            .join("state.db"),
    )
}

async fn login_command(cli: &Cli, server: Option<&str>, secrets: &dyn SecretStore) -> Result<(), String> {
    let accounts = accounts(cli)?;
    let selected: Vec<_> = accounts
        .iter()
        .filter(|account| {
            server.is_none_or(|server| account.server_url.trim_end_matches('/') == server.trim_end_matches('/'))
        })
        .collect();
    if selected.is_empty() {
        return Err("no matching account in the desktop client configuration".into());
    }
    for account in selected {
        let flow = login::start(&account.server_url)
            .await
            .map_err(|error| error.to_string())?;
        println!(
            "To allow personal-tags to access {} as {}, open:\n\n  {}\n",
            account.server_url, account.user, flow.login
        );
        let credentials = login::wait(&flow, Duration::from_secs(2), Duration::from_secs(20 * 60))
            .await
            .map_err(|error| error.to_string())?;
        let client = api::Client::new(&account.server_url, &credentials.login_name, &credentials.app_password)
            .map_err(|error| error.to_string())?;
        let user_id = client.user_id().await.map_err(|error| error.to_string())?;
        if user_id != account.user {
            return Err(format!(
                "you logged in as {user_id}, but the desktop client syncs {}",
                account.user
            ));
        }
        let stored = StoredLogin {
            login: credentials.login_name.clone(),
            password: credentials.app_password.clone(),
        };
        secrets.set(&account.key(), &stored.encode())?;
        println!("Logged in to {} as {user_id}.", account.server_url);
    }
    Ok(())
}

async fn status_command(cli: &Cli, secrets: &dyn SecretStore) -> Result<(), String> {
    for account in accounts(cli)? {
        let logged_in = matches!(secrets.get(&account.key()), Ok(Some(_)));
        println!(
            "{} ({})",
            account.key(),
            if logged_in {
                "logged in"
            } else {
                "not logged in: run `personal-tags login`"
            }
        );
        for folder in &account.folders {
            let note = if folder.virtual_files {
                "virtual files: not supported yet"
            } else if !folder.local_path.is_dir() {
                "missing"
            } else if !tags::local::is_supported(&folder.local_path, tags::local::Format::native()) {
                "the file system does not store tags"
            } else {
                "ready"
            };
            println!("  {} -> {}: {note}", folder.local_path.display(), folder.remote_path);
        }
    }
    Ok(())
}

#[tokio::main]
async fn main() -> ExitCode {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_env("PERSONAL_TAGS_LOG").unwrap_or_else(|_| "info".into()),
        )
        .init();
    let cli = Cli::parse();
    let secrets: Box<dyn SecretStore> = match &cli.credentials_file {
        Some(path) => Box::new(FileStore { path: path.clone() }),
        None => Box::new(KeyringStore),
    };
    let secrets = secrets.as_ref();
    let result = match &cli.command {
        Command::Login { server } => login_command(&cli, server.as_deref(), secrets).await,
        Command::Logout { server } => accounts(&cli).and_then(|accounts| {
            for account in accounts.iter().filter(|account| {
                server
                    .as_deref()
                    .is_none_or(|server| account.server_url.trim_end_matches('/') == server.trim_end_matches('/'))
            }) {
                secrets.delete(&account.key())?;
                println!("Forgot the credentials for {}.", account.key());
            }
            Ok(())
        }),
        Command::Status => status_command(&cli, secrets).await,
        Command::Run {
            once,
            state,
            socket: socket_path,
            poll_interval,
            scan_interval,
        } => {
            let options = daemon::Options {
                client_config: cli
                    .client_config
                    .clone()
                    .or_else(client_config::default_path)
                    .unwrap_or_default(),
                state_path: state
                    .clone()
                    .or_else(default_state_path)
                    .unwrap_or_else(|| PathBuf::from("personal-tags-state.db")),
                socket_path: socket_path.clone().or_else(socket::default_path),
                poll_interval: Duration::from_secs(*poll_interval),
                scan_interval: Duration::from_secs(*scan_interval),
                once: *once,
            };
            match daemon::prepare(&options, secrets).await {
                Ok(plan) => daemon::run(options, plan).await.map_err(|error| error.to_string()),
                Err(error) => Err(error.to_string()),
            }
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("personal-tags: {error}");
            ExitCode::FAILURE
        }
    }
}
