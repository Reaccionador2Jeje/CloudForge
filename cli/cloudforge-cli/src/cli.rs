use clap::{Args, Parser, Subcommand};

#[derive(Debug, Parser)]
#[command(
    name = "cloudforge",
    version,
    about = "Manage CloudForge infrastructure from your terminal"
)]
pub struct Cli {
    /// CloudForge API base URL. Can also be set with CLOUDFORGE_API_URL.
    #[arg(long, global = true, env = "CLOUDFORGE_API_URL")]
    pub api_url: Option<String>,

    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Check API health and print platform information.
    Status,
    /// Authenticate and save a local bearer session.
    Login(LoginArgs),
    /// Revoke the saved bearer session.
    Logout,
    /// Show the authenticated account.
    Whoami,
    /// Inspect platform information.
    System {
        #[command(subcommand)]
        command: SystemCommand,
    },
    /// Manage registered instances.
    Instances {
        #[command(subcommand)]
        command: InstancesCommand,
    },
    /// Inspect registered compute nodes.
    Nodes {
        #[command(subcommand)]
        command: NodesCommand,
    },
}

#[derive(Debug, Args)]
pub struct LoginArgs {
    /// Account email. If omitted, the CLI asks for it.
    #[arg(long)]
    pub email: Option<String>,
}

#[derive(Debug, Subcommand)]
pub enum SystemCommand {
    /// Print the API's system information.
    Info,
    /// Print the capability catalog.
    Components,
}

#[derive(Debug, Subcommand)]
pub enum InstancesCommand {
    /// List instances owned by the authenticated account.
    List,
}

#[derive(Debug, Subcommand)]
pub enum NodesCommand {
    /// List nodes visible to the authenticated account.
    List,
}
