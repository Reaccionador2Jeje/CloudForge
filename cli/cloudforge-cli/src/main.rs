mod cli;
mod client;
mod commands;
mod config;

use anyhow::Result;
use clap::Parser;
use cli::Cli;
use config::Config;

fn main() -> Result<()> {
    let cli = Cli::parse();
    let mut config = Config::load()?;

    let api_url = cli
        .api_url
        .or_else(|| config.api_url.clone())
        .unwrap_or_else(|| "http://127.0.0.1:8080".to_owned());

    commands::run(cli.command, api_url, &mut config)
}
