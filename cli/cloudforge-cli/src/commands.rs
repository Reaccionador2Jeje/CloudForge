use crate::{
    cli::{Command, InstancesCommand, NodesCommand, SystemCommand},
    client::ApiClient,
    config::Config,
};
use anyhow::{Context, Result};
use serde::Deserialize;
use serde_json::{json, Value};
use std::io::{self, Write};

#[derive(Debug, Deserialize)]
struct LoginResponse {
    access_token: String,
    user: UserView,
    expires_at: Value,
}

#[derive(Debug, Deserialize)]
struct UserView {
    email: String,
    display_name: String,
}

pub fn run(command: Command, api_url: String, config: &mut Config) -> Result<()> {
    match command {
        Command::Status => status(&api_url, config),
        Command::Login(args) => login(&api_url, config, args.email),
        Command::Logout => logout(&api_url, config),
        Command::Whoami => whoami(&api_url, config),
        Command::System { command } => system(&api_url, config, command),
        Command::Instances { command } => instances(&api_url, config, command),
        Command::Nodes { command } => nodes(&api_url, config, command),
    }
}

fn client(api_url: &str, config: &Config) -> Result<ApiClient> {
    ApiClient::new(api_url.to_owned(), config.access_token.clone())
}

fn print_json(value: &Value) -> Result<()> {
    println!("{}", serde_json::to_string_pretty(value)?);
    Ok(())
}

fn status(api_url: &str, config: &Config) -> Result<()> {
    let api = ApiClient::new(api_url.to_owned(), None)?;
    let live: Value = api.get("/health/live")?;
    let ready: Value = api.get("/health/ready")?;
    let info: Value = api.get("/v1/system/info")?;

    println!("CloudForge API: {}", api_url.trim_end_matches('/'));
    println!(
        "Liveness: {}",
        live.get("status")
            .and_then(Value::as_str)
            .unwrap_or("unknown")
    );
    println!(
        "Readiness: {}",
        ready
            .get("status")
            .and_then(Value::as_str)
            .unwrap_or("unknown")
    );
    println!(
        "Database: {}",
        ready
            .get("database")
            .and_then(Value::as_str)
            .unwrap_or("unknown")
    );
    println!(
        "Authenticated: {}",
        if config.access_token.is_some() {
            "yes (saved session)"
        } else {
            "no"
        }
    );
    println!();
    print_json(&info)
}

fn login(api_url: &str, config: &mut Config, email: Option<String>) -> Result<()> {
    let email = match email {
        Some(value) => value,
        None => {
            print!("Email: ");
            io::stdout().flush()?;
            let mut value = String::new();
            io::stdin().read_line(&mut value)?;
            value.trim().to_owned()
        }
    };

    let password = rpassword::prompt_password("Password: ")
        .context("Unable to read password from terminal")?;
    let api = ApiClient::new(api_url.to_owned(), None)?;
    let response: LoginResponse = api.post(
        "/v1/auth/login",
        &json!({ "email": email, "password": password }),
    )?;

    config.api_url = Some(api_url.to_owned());
    config.access_token = Some(response.access_token);
    config.save()?;

    println!(
        "Signed in as {} ({})",
        response.user.display_name, response.user.email
    );
    println!("Session expires at: {}", response.expires_at);
    println!("Session saved in the user configuration directory with restricted permissions.");
    Ok(())
}

fn logout(api_url: &str, config: &mut Config) -> Result<()> {
    if config.access_token.is_none() {
        println!("No saved CloudForge session.");
        return Ok(());
    }

    client(api_url, config)?.post_empty("/v1/auth/logout")?;
    config.access_token = None;
    config.save()?;
    println!("Session revoked and removed from local configuration.");
    Ok(())
}

fn whoami(api_url: &str, config: &Config) -> Result<()> {
    let user: Value = client(api_url, config)?.get("/v1/auth/me")?;
    print_json(&user)
}

fn system(api_url: &str, config: &Config, command: SystemCommand) -> Result<()> {
    let api = client(api_url, config)?;
    let path = match command {
        SystemCommand::Info => "/v1/system/info",
        SystemCommand::Components => "/v1/system/components",
    };
    let value: Value = api.get(path)?;
    print_json(&value)
}

fn instances(api_url: &str, config: &Config, command: InstancesCommand) -> Result<()> {
    match command {
        InstancesCommand::List => {
            let value: Value = client(api_url, config)?.get("/v1/instances")?;
            print_json(&value)
        }
    }
}

fn nodes(api_url: &str, config: &Config, command: NodesCommand) -> Result<()> {
    match command {
        NodesCommand::List => {
            let value: Value = client(api_url, config)?.get("/v1/nodes")?;
            print_json(&value)
        }
    }
}
