//! `inbox` and `receive` without a ticket: answering what waits for this device.

use super::follow::{finish_transfer, pick_by_id, save_dir, Interrupts, EXIT_INTERRUPTED};
use super::output::{peer_name, short_id};
use super::*;

/// A pending invite from its id or a unique id prefix, or from a paired
/// device's name as stored here; with no query, the only pending invite if it
/// is from a paired device. An unpaired (nearby) sender picks its own name,
/// and accepting it pairs it, so it is only ever chosen by id.
/// Returns the invite id and a "name (fingerprint)" label for the caller to show.
async fn resolve_invite(c: &mut Client, query: Option<&str>) -> Result<(String, String)> {
    let pending: Vec<PendingInvite> = c.call(Request::ListIncoming).await?;
    let devices: Vec<PairedDeviceInfo> = c.call(Request::ListDevices).await?;
    // Our own name for a paired sender; `None` for an unpaired one.
    let paired_name = |p: &PendingInvite| {
        devices
            .iter()
            .find(|d| {
                d.pairing_status.is_active() && d.endpoint_id.eq_ignore_ascii_case(&p.endpoint_id)
            })
            .map(|d| d.display_name.clone())
    };
    let label = |p: &PendingInvite| {
        let name = match paired_name(p) {
            Some(n) => safe(&n),
            None => format!("unpaired device calling itself {}", safe(&p.sender_name)),
        };
        format!("{name} ({})", short_fingerprint(&p.endpoint_id))
    };
    let list = |ps: &[&PendingInvite]| {
        ps.iter()
            .map(|p| format!("  {}  {}", short_id(&p.invite_id), label(p)))
            .collect::<Vec<_>>()
            .join("\n")
    };
    let found = |p: &PendingInvite| (p.invite_id.clone(), label(p));
    let Some(q) = query else {
        return match pending.as_slice() {
            [] => bail!("no pending invites"),
            [one] if paired_name(one).is_some() => Ok(found(one)),
            [one] => bail!(
                "the pending invite is from an unpaired device; name it by id:\n{}",
                list(&[one])
            ),
            many => bail!(
                "{} invites are pending; name one:\n{}",
                many.len(),
                list(&many.iter().collect::<Vec<_>>())
            ),
        };
    };
    match pick_by_id(&pending, |p| p.invite_id.as_str(), q) {
        Ok(Some(p)) => return Ok(found(p)),
        Err(hits) => bail!("{q:?} matches several invites:\n{}", list(&hits)),
        Ok(None) => {}
    }
    let by_name: Vec<&PendingInvite> = pending
        .iter()
        .filter(|p| paired_name(p).is_some_and(|n| n.trim().eq_ignore_ascii_case(q.trim())))
        .collect();
    match by_name.as_slice() {
        [one] => Ok(found(one)),
        [] => bail!("no pending invite matches {q:?}; see `dashbeam inbox`"),
        many => bail!("{q:?} matches several invites:\n{}", list(many)),
    }
}

pub(super) async fn inbox(dir: &Path, action: Option<InboxAction>, json: bool) -> Result<i32> {
    let mut c = node(dir).await?;
    match action {
        None => {
            let pending: Vec<PendingInvite> = c.call(Request::ListIncoming).await?;
            let pairs = c.call::<PairRequests>(Request::ListPairRequests).await?;
            emit(json, &pending, || {
                if pending.is_empty() && pairs.incoming.is_empty() {
                    println!("no pending invites");
                }
                for r in &pairs.incoming {
                    let code = short_fingerprint(&r.endpoint_id);
                    println!(
                        "pair      {} ({code}) wants to pair; accept with: dashbeam pair {}",
                        safe(&r.sender_name),
                        crate::prompt::cli_arg(&r.sender_name, &code)
                    );
                }
                for p in &pending {
                    let what = match &p.text_preview {
                        Some(_) => "message".to_string(),
                        None => format!("{} file(s), {}", p.file_count, format_bytes(p.total_size)),
                    };
                    println!(
                        "{}  {} ({})  {what}",
                        short_id(&p.invite_id),
                        safe(&p.sender_name),
                        short_fingerprint(&p.endpoint_id),
                    );
                    match &p.text_preview {
                        Some(text) => println!("    {}", display_safe_multiline(text)),
                        None if !p.file_names.is_empty() => {
                            println!("    {}", safe(&p.file_names.join(", ")))
                        }
                        None => {}
                    }
                }
            })
        }
        Some(InboxAction::Accept {
            invite,
            out,
            no_wait,
        }) => {
            let save_to = save_dir(out)?;
            let (invite_id, from) = match resolve_invite(&mut c, invite.as_deref()).await {
                Ok(found) => found,
                Err(e) => match pair_request_hint(&mut c, invite.as_deref()).await? {
                    Some(hint) => bail!("{e:#}\n{hint}"),
                    None => return Err(e),
                },
            };
            if !json {
                eprintln!(
                    "accepting from {from} into {}",
                    safe(&save_to.display().to_string())
                );
            }
            let rec: TransferRecord = c
                .call(Request::AcceptIncoming {
                    invite_id,
                    dir: Some(save_to),
                })
                .await?;
            finish_transfer(dir, &mut c, rec, no_wait, json, TransferStatus::Received).await
        }
        Some(InboxAction::Decline { invite }) => {
            let (invite_id, from) = match resolve_invite(&mut c, invite.as_deref()).await {
                Ok(found) => found,
                // Not an invite: maybe a pair request.
                Err(e) => {
                    let pairs = c.call::<PairRequests>(Request::ListPairRequests).await?;
                    let query = match (invite.as_deref(), pairs.incoming.as_slice()) {
                        (Some(q), _) => q.to_string(),
                        (None, [one]) => one.endpoint_id.clone(),
                        _ => return Err(e),
                    };
                    let Ok(r) = c
                        .call::<PairRequest>(Request::DeclinePairRequest { device: query })
                        .await
                    else {
                        return Err(e);
                    };
                    return emit(json, &r, || {
                        println!(
                            "declined the pair request from {} ({})",
                            safe(&r.sender_name),
                            short_fingerprint(&r.endpoint_id)
                        )
                    });
                }
            };
            let _: Value = c.call(Request::DeclineIncoming { invite_id }).await?;
            emit(json, &Value::Null, || println!("declined {from}"))
        }
    }
}

/// For `inbox accept` that found no invite: a waiting pair request it could
/// have meant, and how to accept it.
async fn pair_request_hint(c: &mut Client, query: Option<&str>) -> Result<Option<String>> {
    let pairs = c.call::<PairRequests>(Request::ListPairRequests).await?;
    let matches = |r: &&PairRequest| {
        query.is_none_or(|q| {
            r.sender_name.trim().eq_ignore_ascii_case(q.trim())
                || short_fingerprint(&r.endpoint_id).eq_ignore_ascii_case(q.trim())
        })
    };
    Ok(pairs.incoming.iter().find(matches).map(|r| {
        let code = short_fingerprint(&r.endpoint_id);
        format!(
            "{} ({code}) asked to pair; accept with: dashbeam pair {}",
            safe(&r.sender_name),
            crate::prompt::cli_arg(&r.sender_name, &code)
        )
    }))
}

/// `dashbeam receive` with no ticket: waits for the next send from a paired
/// device, asks (unless `yes`), and downloads it into the current folder (or
/// `out`). A trusted device's send, which needs no answer, is followed into
/// the receive folder instead.
pub(super) async fn receive_next(
    dir: &Path,
    out: Option<PathBuf>,
    yes: bool,
    no_wait: bool,
    json: bool,
) -> Result<i32> {
    let ask = !yes;
    if ask && (json || !std::io::stdin().is_terminal()) {
        bail!("not on a terminal, so nobody can answer; pass --yes to accept the next send");
    }
    let save_to = save_dir(out)?;
    let mut c = node(dir).await?;
    let code = wait_for_send(dir, &mut c, &save_to, ask, no_wait, json).await;
    drop(c);
    // Best effort: unrenewed, the claim lapses within seconds anyway.
    if let Ok(mut c) = node(dir).await {
        let _: Result<Value> = c.call(Request::ReleaseReceive { dir: save_to }).await;
    }
    code
}

/// The body of [`receive_next`], holding the claim on `save_to` while it waits.
async fn wait_for_send(
    dir: &Path,
    c: &mut Client,
    save_to: &Path,
    ask: bool,
    no_wait: bool,
    json: bool,
) -> Result<i32> {
    let inbound = |after_seq| Request::ListTransfers {
        after_seq,
        direction: Some(Direction::Inbound),
    };
    // Only transfers that start from now on; invites already waiting count.
    // A record's seq moves on every update, so earlier ones are known by id.
    let earlier: Vec<TransferRecord> = c.call(inbound(None)).await?;
    let base = earlier.iter().map(|r| r.seq).max();
    let earlier: std::collections::HashSet<String> = earlier.into_iter().map(|r| r.id).collect();
    let devices: Vec<PairedDeviceInfo> = c.call(Request::ListDevices).await?;
    if !json {
        eprintln!(
            "waiting for a paired device to send (Ctrl-C stops); saving into {}",
            safe(&save_to.display().to_string())
        );
        if devices.iter().any(|d| d.trusted) {
            eprintln!("a trusted device's send is saved here too, without asking");
        }
    }
    let mut noted = std::collections::HashSet::new();
    let mut ctrl_c = Interrupts::listen();
    loop {
        let _: Value = c
            .call(Request::ClaimReceive {
                dir: save_to.to_path_buf(),
            })
            .await?;
        let devices: Vec<PairedDeviceInfo> = c.call(Request::ListDevices).await?;
        let paired = |id: &str| {
            devices
                .iter()
                .find(|d| d.pairing_status.is_active() && d.endpoint_id.eq_ignore_ascii_case(id))
        };
        let mut pending: Vec<PendingInvite> = c.call(Request::ListIncoming).await?;
        pending.sort_by_key(|p| p.received_at_ms);
        for p in pending.iter().filter(|p| p.text_preview.is_none()) {
            let Some(d) = paired(&p.endpoint_id) else {
                if noted.insert(p.invite_id.clone()) && !json {
                    eprintln!(
                        "{} ({}), not paired, wants to send {} file(s); see `dashbeam inbox`",
                        safe(&p.sender_name),
                        short_fingerprint(&p.endpoint_id),
                        p.file_count
                    );
                }
                continue;
            };
            let from = format!(
                "{} ({})",
                safe(&d.display_name),
                short_fingerprint(&p.endpoint_id)
            );
            let names = invite_names(c, p).await?;
            let what = match names.as_slice() {
                [] if p.file_count == 1 => "1 file".to_string(),
                [] => format!("{} files", p.file_count),
                [one] => safe(one),
                names => format!("{} items: {}", names.len(), safe(&names.join(", "))),
            };
            let what = format!("{what} ({})", format_bytes(p.total_size));
            if ask && !crate::prompt::ask_yes_no(format!("Accept {what} from {from}?")).await {
                let _: Value = c
                    .call(Request::DeclineIncoming {
                        invite_id: p.invite_id.clone(),
                    })
                    .await?;
                eprintln!("declined {from}");
                return Ok(1);
            }
            let rec: TransferRecord = c
                .call(Request::AcceptIncoming {
                    invite_id: p.invite_id.clone(),
                    dir: Some(save_to.to_path_buf()),
                })
                .await?;
            return finish_transfer(dir, c, rec, no_wait, json, TransferStatus::Received).await;
        }
        // A trusted device's send started without asking.
        let started: Vec<TransferRecord> = c.call(inbound(base)).await?;
        if let Some(rec) = started
            .into_iter()
            .find(|r| !r.message && !earlier.contains(&r.id))
        {
            if !json {
                eprintln!("receiving from {}", safe(&peer_name(&rec)));
            }
            return finish_transfer(dir, c, rec, no_wait, json, TransferStatus::Received).await;
        }
        tokio::select! {
            () = tokio::time::sleep(Duration::from_secs(1)) => {}
            () = ctrl_c.next() => {
                eprintln!("stopped waiting");
                return Ok(EXIT_INTERRUPTED);
            }
        }
    }
}

/// An invite's file names, which arrive a moment after the invite: waits up
/// to 2 s for them, else returns none.
async fn invite_names(c: &mut Client, p: &PendingInvite) -> Result<Vec<String>> {
    let mut names = p.file_names.clone();
    for _ in 0..8 {
        if !names.is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
        let now: Vec<PendingInvite> = c.call(Request::ListIncoming).await?;
        match now.into_iter().find(|n| n.invite_id == p.invite_id) {
            Some(n) => names = n.file_names,
            None => break,
        }
    }
    Ok(names)
}
