//! `msg`: text messages with paired devices.

use super::follow::finish_transfer;
use super::*;

pub(super) async fn msg(dir: &Path, action: MsgAction, json: bool) -> Result<i32> {
    let mut c = node(dir).await?;
    match action {
        MsgAction::Send {
            device,
            text,
            no_wait,
            ..
        } => {
            let m: Message = c
                .call(Request::SendMessage {
                    device,
                    text: text.join(" "),
                })
                .await?;
            let Some(id) = m.transfer_id.clone().filter(|_| !no_wait) else {
                return emit(json, &m, || {
                    println!(
                        "queued for {} (transfer {})",
                        safe(&peer_label(&m)),
                        m.transfer_id.as_deref().unwrap_or("-")
                    )
                });
            };
            let rec: TransferRecord = c.call(Request::GetTransfer { id }).await?;
            finish_transfer(dir, &mut c, rec, false, json, TransferStatus::Delivered).await
        }
        MsgAction::Wait { timeout } => {
            let list: Vec<Message> = c
                .call(Request::WaitMessages {
                    timeout_secs: timeout.min(ipc::MAX_WAIT_SECS),
                })
                .await?;
            emit(json, &list, || print_messages(&list))?;
            // 2 = nothing arrived, so scripts can loop on it.
            Ok(if list.is_empty() { 2 } else { 0 })
        }
        MsgAction::List => {
            let list: Vec<Message> = c.call(Request::ListMessages { after_seq: None }).await?;
            emit(json, &list, || print_messages(&list))
        }
    }
}

fn peer_label(m: &Message) -> String {
    m.peer
        .name
        .clone()
        .or_else(|| m.sender_name.clone())
        .or_else(|| m.peer.endpoint_id.clone())
        .unwrap_or_else(|| "-".into())
}

fn print_messages(list: &[Message]) {
    if list.is_empty() {
        println!("no messages");
    }
    for m in list {
        let arrow = match m.direction {
            Direction::Outbound => "->",
            Direction::Inbound => "<-",
        };
        println!(
            "[{}] {arrow} {}:\n{}\n",
            m.seq,
            safe(&peer_label(m)),
            display_safe_multiline(&m.text)
        );
    }
}
