use clap::{Parser, Subcommand};
use exilense_backend::sync::{run_sync, SyncOptions};
use exilense_backend::{GameDataStore, DEFAULT_SOURCE_REPO};
use std::path::PathBuf;
use std::process::ExitCode;

#[derive(Debug, Parser)]
#[command(
    name = "exilense-gamedata",
    about = "Local SQLite Path of Exile 2 game-data and patch changelog CLI"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    Sync {
        #[arg(long)]
        db: PathBuf,
        #[arg(long)]
        git_ref: Option<String>,
        #[arg(long, value_delimiter = ',')]
        history_refs: Vec<String>,
        #[arg(long, default_value_t = false)]
        skip_changelogs: bool,
        #[arg(long, default_value_t = false)]
        include_ea_forum: bool,
    },
    Status {
        #[arg(long)]
        db: PathBuf,
    },
    History {
        #[arg(long)]
        db: PathBuf,
        #[arg(long)]
        version: Option<String>,
        #[arg(long)]
        entity_type: Option<String>,
        #[arg(long)]
        change_type: Option<String>,
        #[arg(long, default_value_t = 50)]
        limit: usize,
    },
    Changelogs {
        #[arg(long)]
        db: PathBuf,
        #[arg(long)]
        version: Option<String>,
    },
    Search {
        #[arg(long)]
        db: PathBuf,
        #[arg(long)]
        entity_type: Option<String>,
        #[arg(long)]
        query: Option<String>,
        #[arg(long, default_value_t = 25)]
        limit: usize,
    },
}

#[tokio::main]
async fn main() -> ExitCode {
    let cli = Cli::parse();
    match execute(cli).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("error: {err}");
            ExitCode::FAILURE
        }
    }
}

async fn execute(cli: Cli) -> exilense_backend::Result<()> {
    match cli.command {
        Command::Sync {
            db,
            git_ref,
            history_refs,
            skip_changelogs,
            include_ea_forum,
        } => {
            let options = SyncOptions {
                source_repo: DEFAULT_SOURCE_REPO.to_string(),
                git_ref,
                history_refs,
                skip_changelogs,
                include_ea_forum,
            };
            let outcome = run_sync(&db, &options).await?;
            println!("{}", serde_json::to_string_pretty(&outcome)?);
        }
        Command::Status { db } => {
            let store = GameDataStore::open_read_only(&db)?;
            let status = store.status()?;
            println!("{}", serde_json::to_string_pretty(&status)?);
        }
        Command::History {
            db,
            version,
            entity_type,
            change_type,
            limit,
        } => {
            let store = GameDataStore::open_read_only(&db)?;
            let events = store.list_history(
                version.as_deref(),
                entity_type.as_deref(),
                change_type.as_deref(),
                limit,
            )?;
            println!("{}", serde_json::to_string_pretty(&events)?);
        }
        Command::Changelogs { db, version } => {
            let store = GameDataStore::open_read_only(&db)?;
            if let Some(ver) = version {
                let detail = store.get_changelog(&ver)?;
                println!("{}", serde_json::to_string_pretty(&detail)?);
            } else {
                let list = store.list_changelogs()?;
                println!("{}", serde_json::to_string_pretty(&list)?);
            }
        }
        Command::Search {
            db,
            entity_type,
            query,
            limit,
        } => {
            let store = GameDataStore::open_read_only(&db)?;
            let matches = store.search_catalog(entity_type.as_deref(), query.as_deref(), limit)?;
            println!("{}", serde_json::to_string_pretty(&matches)?);
        }
    }
    Ok(())
}
