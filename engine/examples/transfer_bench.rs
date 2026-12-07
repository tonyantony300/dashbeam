//! Transfer benchmark: one process shares, another receives, over a real
//! iroh connection. Each side prints one JSON line with its phase timings so
//! a driver script can collect them alongside the process's CPU and memory.
//!
//! ```text
//! transfer_bench send [--no-relay] <path>...   # prints {"ticket":..,"prepare_ms":..}, serves until stdin closes
//! transfer_bench recv [--no-relay] <ticket> <out_dir>
//! ```
//!
//! Build with `cargo build --release --example transfer_bench`.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use engine::{
    download, start_share_items, AddrInfoOptions, EventEmitter, ReceiveOptions, RelayModeOption,
    SendOptions,
};
use tokio::io::AsyncReadExt;

/// Keeps the payload of `receive-completed`; every other event is dropped.
#[derive(Default)]
struct Completion(Mutex<Option<String>>);

impl EventEmitter for Completion {
    fn emit_event(&self, _event_name: &str) -> Result<(), String> {
        Ok(())
    }

    fn emit_event_with_payload(&self, event_name: &str, payload: &str) -> Result<(), String> {
        if event_name == "receive-completed" {
            *self.0.lock().unwrap() = Some(payload.to_string());
        }
        Ok(())
    }
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    anyhow::ensure!(
        !args.is_empty(),
        "usage: transfer_bench send|recv [--no-relay] ..."
    );
    let mode = args.remove(0);
    let relay_mode = match args.iter().position(|a| a == "--no-relay") {
        Some(index) => {
            args.remove(index);
            RelayModeOption::Disabled
        }
        None => RelayModeOption::Default,
    };

    match mode.as_str() {
        "send" => {
            anyhow::ensure!(!args.is_empty(), "send needs at least one path");
            let start = Instant::now();
            let mut share = start_share_items(
                args.into_iter().map(PathBuf::from).collect(),
                SendOptions {
                    relay_mode,
                    ticket_type: AddrInfoOptions::RelayAndAddresses,
                    ..Default::default()
                },
                &None,
                None,
            )
            .await?;
            let prepare_ms = start.elapsed().as_millis();
            println!(
                "{}",
                serde_json::json!({ "ticket": share.ticket, "prepare_ms": prepare_ms, "bytes": share.size })
            );
            // Serve until the driver closes stdin.
            let mut sink = Vec::new();
            tokio::io::stdin().read_to_end(&mut sink).await?;
            // Remove the blob store dir ourselves: dropping `share` only queues the
            // removal on the blocking pool, which runtime shutdown can cancel.
            // Router shutdown also shuts down the store behind the blobs protocol.
            let blobs_dir = share.blobs_data_dir.path().to_owned();
            let shutdown = share.router.shutdown().await;
            share.blobs_data_dir.disarm();
            drop(share);
            tokio::fs::remove_dir_all(blobs_dir).await?;
            shutdown?;
        }
        "recv" => {
            anyhow::ensure!(args.len() == 2, "recv needs <ticket> <out_dir>");
            let completion = Arc::new(Completion::default());
            let (_cancel_tx, cancel_rx) = tokio::sync::oneshot::channel();
            let start = Instant::now();
            download(
                args[0].clone(),
                ReceiveOptions {
                    output_dir: Some(PathBuf::from(&args[1])),
                    relay_mode,
                    ..Default::default()
                },
                Some(completion.clone()),
                cancel_rx,
            )
            .await?;
            let total_ms = start.elapsed().as_millis();
            let done: serde_json::Value = completion
                .0
                .lock()
                .unwrap()
                .as_deref()
                .map(serde_json::from_str)
                .transpose()?
                .unwrap_or_default();
            println!(
                "{}",
                serde_json::json!({
                    "total_ms": total_ms,
                    "download_ms": done["durationMs"],
                    "export_ms": done["exportMs"],
                })
            );
        }
        other => anyhow::bail!("unknown mode {other}"),
    }
    Ok(())
}
