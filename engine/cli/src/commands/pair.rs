//! `nearby`, `pair` and `trust`: finding devices and pairing with them.

use super::follow::{Interrupts, EXIT_INTERRUPTED};
use super::output::format_duration;
use super::*;

/// How long a freshly started node listens before `nearby` lists devices,
/// at most, and at least once something answered.
const NEARBY_SCAN_SECS: u64 = 4;
const NEARBY_SCAN_MIN: Duration = Duration::from_millis(1500);

/// A node that just started hasn't heard from the network yet: wait until a
/// device has answered (and a moment more), or [`NEARBY_SCAN_SECS`] in all.
/// An older node keeps a live list, so it answers at once.
pub(super) async fn scan_if_just_started(c: &mut Client, json: bool) -> Result<()> {
    let st: StatusInfo = c.call(Request::Status).await?;
    if st.uptime_secs >= NEARBY_SCAN_SECS {
        return Ok(());
    }
    if !json && std::io::stderr().is_terminal() {
        eprintln!("looking for devices on this network…");
    }
    let start = tokio::time::Instant::now();
    let deadline = start + Duration::from_secs(NEARBY_SCAN_SECS - st.uptime_secs);
    while tokio::time::Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(500)).await;
        let nearby: Vec<Value> = c.call(Request::ListNearby).await?;
        let here: Vec<String> = c.call(Request::ListPairedNearby).await?;
        let named = nearby.iter().any(|d| d["displayName"].is_string());
        if (named || !here.is_empty()) && start.elapsed() >= NEARBY_SCAN_MIN {
            break;
        }
    }
    Ok(())
}

/// Default lifetime of the code `dashbeam pair` shows.
const DEFAULT_PAIR_HOST_TTL: u64 = 300;

/// How long `pair <nearby device>` waits for the other side to accept.
const NEARBY_PAIR_WAIT: Duration = Duration::from_secs(120);

enum PairMode {
    Host,
    Join(String),
    Nearby(String),
}

/// A pairing code (JSON, or a bare endpoint id) joins; anything else names a
/// nearby device. A bare id that a nearby device has is that device.
async fn pair_mode(c: &mut Client, args: PairArgs) -> Result<PairMode> {
    if let Some(code) = args.join {
        return Ok(PairMode::Join(code));
    }
    let Some(target) = args.target.filter(|_| !args.host) else {
        return Ok(PairMode::Host);
    };
    let t = target.trim();
    if engine::PairingTicket::decode(t).is_err() {
        return Ok(PairMode::Nearby(target));
    }
    if !t.starts_with('{') {
        // A bare endpoint id is also what `dashbeam pair` prints as its code,
        // so it names a nearby device only when that device asked to pair here.
        let waiting: PairRequests = c.call(Request::ListPairRequests).await?;
        if asked_to_pair(&waiting, t) {
            return Ok(PairMode::Nearby(target));
        }
    }
    Ok(PairMode::Join(target))
}

/// Whether the device with endpoint id `id` has a pair request waiting here.
fn asked_to_pair(waiting: &PairRequests, id: &str) -> bool {
    (waiting.incoming.iter()).any(|r| r.endpoint_id.eq_ignore_ascii_case(id))
}

pub(super) async fn pair(dir: &Path, args: PairArgs, json: bool) -> Result<i32> {
    let mut c = node(dir).await?;
    let before: Vec<PairedDeviceInfo> = c.call(Request::ListDevices).await?;
    let ttl = args.ttl.unwrap_or(DEFAULT_PAIR_HOST_TTL);
    match pair_mode(&mut c, args).await? {
        PairMode::Host => {
            let code: String = c
                .call(Request::HostPairing {
                    ttl_secs: Some(ttl),
                })
                .await?;
            if json {
                println!("{}", serde_json::to_string(&code)?);
            } else {
                eprintln!(
                    "pairing open for {}; on the other device run `dashbeam pair <code>` or enter the code in the app:",
                    format_duration(ttl)
                );
                println!("{code}");
                eprintln!("waiting for a device to pair (Ctrl-C closes pairing)…");
            }
            let deadline = tokio::time::Instant::now() + Duration::from_secs(ttl);
            match wait_paired(&mut c, &before, deadline, json, None).await? {
                Waited::Paired | Waited::Declined => Ok(0),
                Waited::Interrupted => {
                    // This connection may be mid-request; close on a fresh one.
                    let _: Value = node(dir).await?.call(Request::StopHostPairing).await?;
                    eprintln!("pairing closed");
                    Ok(EXIT_INTERRUPTED)
                }
                Waited::TimedOut => {
                    eprintln!("dashbeam: pairing code expired with no device paired");
                    Ok(1)
                }
            }
        }
        PairMode::Join(code) => {
            let _: Value = c.call(Request::Join { code }).await?;
            let now: Vec<PairedDeviceInfo> = c.call(Request::ListDevices).await?;
            let new = newly_paired(&before, &now);
            emit(json, &new, || {
                if new.is_empty() {
                    println!("paired");
                }
                print_paired(&new);
            })
        }
        PairMode::Nearby(device) => pair_nearby(&mut c, &before, &device, json).await,
    }
}

/// `pair <nearby device>`: accepts its waiting pair request (after showing
/// its verification code on a terminal), or sends ours and waits.
async fn pair_nearby(
    c: &mut Client,
    before: &[PairedDeviceInfo],
    device: &str,
    json: bool,
) -> Result<i32> {
    let target: PairTarget = c
        .call(Request::FindPairTarget {
            device: device.to_string(),
        })
        .await?;
    let name = safe(&target.name);
    let code = short_fingerprint(&target.endpoint_id);
    // An unpaired device picks its own name, so the node accepts its request
    // only for the code or id itself, or for a yes given after comparing the
    // code here. Off a terminal it refuses a bare name.
    let mut confirmed = None;
    if target.waiting && !json && std::io::stdin().is_terminal() {
        let q = format!(
            "\"{name}\" asked to pair, verification code {code}. Check that {name} shows the same code. Pair?"
        );
        if !crate::prompt::ask_yes_no(q).await {
            let _: Value = c
                .call(Request::DeclinePairRequest {
                    device: target.endpoint_id.clone(),
                })
                .await?;
            eprintln!("declined {name} ({code})");
            return Ok(1);
        }
        confirmed = Some(target.endpoint_id.clone());
    }
    let r: PairNearbyResult = c
        .call(Request::PairNearby {
            device: device.to_string(),
            confirmed,
        })
        .await?;
    if json {
        println!("{}", serde_json::to_string(&r)?);
    }
    match r.outcome {
        PairOutcome::Accepted => {
            if !json {
                println!("paired with {name} ({code})");
            }
            return Ok(0);
        }
        PairOutcome::NotDelivered => {
            eprintln!("dashbeam: the pair request could not be delivered to {name}");
            return Ok(1);
        }
        PairOutcome::Requested => {}
    }
    if !json {
        let me: DeviceInfo = c.call(Request::Identity).await?;
        let my_code = short_fingerprint(&me.endpoint_id);
        eprintln!("pair request sent to {name}");
        eprintln!(
            "on {name}, accept it in the app or run: dashbeam pair {}",
            crate::prompt::cli_arg(&me.display_name, &my_code)
        );
        eprintln!(
            "{name} will show \"{}\" with verification code {my_code}",
            safe(&me.display_name)
        );
        eprintln!("waiting for {name} to accept (Ctrl-C stops waiting)…");
    }
    let deadline = tokio::time::Instant::now() + NEARBY_PAIR_WAIT;
    match wait_paired(c, before, deadline, json, Some(&target.endpoint_id)).await? {
        Waited::Paired => Ok(0),
        Waited::Declined => {
            eprintln!("dashbeam: {name} declined the pair request");
            Ok(1)
        }
        Waited::Interrupted => Ok(EXIT_INTERRUPTED),
        Waited::TimedOut => {
            eprintln!(
                "dashbeam: no answer within {}; {name} can still accept for a few minutes, so check `dashbeam devices` later",
                format_duration(NEARBY_PAIR_WAIT.as_secs())
            );
            Ok(1)
        }
    }
}

enum Waited {
    Paired,
    Declined,
    Interrupted,
    TimedOut,
}

/// Polls until a device not in `before` is paired (and prints it), the pair
/// request we sent to `asked` is declined, Ctrl-C, or `deadline`.
async fn wait_paired(
    c: &mut Client,
    before: &[PairedDeviceInfo],
    deadline: tokio::time::Instant,
    json: bool,
    asked: Option<&str>,
) -> Result<Waited> {
    let mut ctrl_c = Interrupts::listen();
    while tokio::time::Instant::now() < deadline {
        let poll = async {
            tokio::time::sleep(Duration::from_secs(1)).await;
            let devices = c
                .call::<Vec<PairedDeviceInfo>>(Request::ListDevices)
                .await?;
            let declined = match asked {
                Some(id) => c
                    .call::<PairRequests>(Request::ListPairRequests)
                    .await?
                    .sent
                    .iter()
                    .any(|r| r.declined && r.endpoint_id.eq_ignore_ascii_case(id)),
                None => false,
            };
            anyhow::Ok((devices, declined))
        };
        let (now, declined) = tokio::select! {
            now = poll => now?,
            () = ctrl_c.next() => return Ok(Waited::Interrupted),
        };
        let new = newly_paired(before, &now);
        if !new.is_empty() {
            if !json {
                print_paired(&new);
            }
            return Ok(Waited::Paired);
        }
        if declined {
            return Ok(Waited::Declined);
        }
    }
    Ok(Waited::TimedOut)
}

fn print_paired(devices: &[&PairedDeviceInfo]) {
    for d in devices {
        println!(
            "paired with {} ({})",
            safe(&d.display_name),
            short_fingerprint(&d.endpoint_id)
        );
    }
}

fn newly_paired<'a>(
    before: &[PairedDeviceInfo],
    now: &'a [PairedDeviceInfo],
) -> Vec<&'a PairedDeviceInfo> {
    now.iter()
        .filter(|d| d.pairing_status.is_active())
        .filter(|d| {
            !before
                .iter()
                .any(|b| b.endpoint_id == d.endpoint_id && b.pairing_status.is_active())
        })
        .collect()
}

pub(super) async fn trust(dir: &Path, device: String, trusted: bool, json: bool) -> Result<i32> {
    let d: PairedDeviceInfo = node(dir)
        .await?
        .call(Request::Trust { device, trusted })
        .await?;
    emit(json, &d, || {
        let what = if d.trusted { "trusted" } else { "untrusted" };
        println!(
            "{} ({}) is now {what}",
            safe(&d.display_name),
            short_fingerprint(&d.endpoint_id)
        );
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_endpoint_id_names_a_waiting_pair_request() {
        let id = "71621c683203fe9788c8d96aaee7f74bee849cfc84cc52e5e58682dc7065d160";
        // Nobody asked: the id is a pairing code to join.
        assert!(!asked_to_pair(&PairRequests::default(), id));
        let waiting = PairRequests {
            incoming: vec![PairRequest {
                endpoint_id: id.to_string(),
                sender_name: "Dev B".into(),
                device_type: "CLI".into(),
                received_at_ms: 0,
                expires_at_ms: u64::MAX,
            }],
            sent: vec![],
        };
        assert!(asked_to_pair(&waiting, id));
        assert!(asked_to_pair(&waiting, &id.to_uppercase()));
        assert!(!asked_to_pair(&waiting, &id[..60]));
    }
}
