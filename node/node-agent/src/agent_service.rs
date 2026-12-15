//! Resident Node Agent loop. It reports liveness and inventory only;
//! it deliberately has no remote operation polling or execution path.

use std::{
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    thread,
    time::{Duration, Instant},
};

use uuid::Uuid;

use crate::agent_protocol::AgentSession;

const MAX_RETRY_SECONDS: u64 = 60;
const LOOP_TICK: Duration = Duration::from_millis(250);

fn retry_delay(attempt: u32) -> Duration {
    let exponent = attempt.min(6);
    let base = 1_u64 << exponent;
    let capped = base.min(MAX_RETRY_SECONDS);
    let random = Uuid::new_v4();
    let jitter_seed = u32::from_be_bytes(random.as_bytes()[..4].try_into().unwrap_or([0; 4]));
    let jitter = u64::from(jitter_seed) % (capped / 4 + 1);
    Duration::from_secs((capped + jitter).min(MAX_RETRY_SECONDS))
}

fn validate_intervals(heartbeat_seconds: u64, inventory_seconds: u64) -> Result<(), &'static str> {
    if !(5..=86_400).contains(&heartbeat_seconds) {
        return Err("heartbeat interval must be between 5 and 86400 seconds");
    }
    if !(heartbeat_seconds..=86_400).contains(&inventory_seconds) {
        return Err(
            "inventory interval must be at least the heartbeat interval and at most 86400 seconds",
        );
    }
    Ok(())
}

/// Runs until Ctrl-C. Network failures are retried with capped exponential backoff.
pub fn run(
    agent_url: &str,
    certificate_path: &Path,
    private_key_path: &Path,
    agent_version: &str,
    heartbeat_seconds: u64,
    inventory_seconds: u64,
) -> Result<(), Box<dyn std::error::Error>> {
    validate_intervals(heartbeat_seconds, inventory_seconds)?;
    let session = AgentSession::connect(agent_url, certificate_path, private_key_path)?;
    let stopping = Arc::new(AtomicBool::new(false));
    let signal_flag = Arc::clone(&stopping);
    ctrlc::set_handler(move || signal_flag.store(true, Ordering::SeqCst))?;

    eprintln!("CloudForge Node Agent running; Ctrl-C to stop.");
    let heartbeat_interval = Duration::from_secs(heartbeat_seconds);
    let inventory_interval = Duration::from_secs(inventory_seconds);
    let mut next_heartbeat = Instant::now();
    let mut next_inventory = Instant::now();
    let mut heartbeat_failures = 0_u32;
    let mut inventory_failures = 0_u32;

    while !stopping.load(Ordering::SeqCst) {
        let now = Instant::now();

        if now >= next_heartbeat {
            match session.heartbeat(agent_version) {
                Ok(response) => {
                    println!("heartbeat accepted at {}", response.received_at);
                    heartbeat_failures = 0;
                    next_heartbeat = Instant::now() + heartbeat_interval;
                }
                Err(error) => {
                    heartbeat_failures = heartbeat_failures.saturating_add(1);
                    let delay = retry_delay(heartbeat_failures - 1);
                    eprintln!(
                        "heartbeat failed: {error}; retrying in {}s",
                        delay.as_secs()
                    );
                    next_heartbeat = Instant::now() + delay;
                }
            }
        }

        if !stopping.load(Ordering::SeqCst) && Instant::now() >= next_inventory {
            match session.inventory() {
                Ok(response) => {
                    println!(
                        "inventory accepted: {} bytes at {}",
                        response.bytes, response.received_at
                    );
                    inventory_failures = 0;
                    next_inventory = Instant::now() + inventory_interval;
                }
                Err(error) => {
                    inventory_failures = inventory_failures.saturating_add(1);
                    let delay = retry_delay(inventory_failures - 1);
                    eprintln!(
                        "inventory failed: {error}; retrying in {}s",
                        delay.as_secs()
                    );
                    next_inventory = Instant::now() + delay;
                }
            }
        }

        thread::sleep(LOOP_TICK);
    }

    eprintln!("CloudForge Node Agent stopped cleanly.");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{retry_delay, validate_intervals, MAX_RETRY_SECONDS};

    #[test]
    fn validates_service_intervals() {
        assert!(validate_intervals(30, 300).is_ok());
        assert!(validate_intervals(4, 300).is_err());
        assert!(validate_intervals(30, 20).is_err());
        assert!(validate_intervals(30, 86_401).is_err());
    }

    #[test]
    fn retry_backoff_is_capped() {
        for attempt in 0..20 {
            assert!(retry_delay(attempt).as_secs() <= MAX_RETRY_SECONDS);
        }
    }
}
