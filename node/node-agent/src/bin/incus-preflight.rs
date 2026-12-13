#[path = "../providers/mod.rs"]
mod providers;

use providers::incus::IncusProvider;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let report = IncusProvider.preflight();
    println!("{}", serde_json::to_string_pretty(&report)?);
    if !report.health.provider_ready {
        std::process::exit(2);
    }
    Ok(())
}
