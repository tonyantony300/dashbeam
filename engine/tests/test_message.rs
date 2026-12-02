mod common;

use common::{MockEventEmitter, TestFixture};
use engine::{download, start_share, start_share_items, ReceiveOptions, SendOptions};

/// Files in `dir`, ignoring the hidden staging store a receive may leave
/// behind for a moment.
fn visible_entries(dir: &std::path::Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().to_string())
        .filter(|name| !name.starts_with('.'))
        .collect()
}

async fn receive_as_message(
    ticket: String,
    recv_dir: &std::path::Path,
) -> (engine::ReceiveResult, std::sync::Arc<MockEventEmitter>) {
    let emitter = MockEventEmitter::new();
    let (_cancel_tx, cancel_rx) = common::no_cancel();
    let result = download(
        ticket,
        ReceiveOptions {
            output_dir: Some(recv_dir.to_path_buf()),
            as_message: true,
            ..Default::default()
        },
        Some(emitter.clone()),
        cancel_rx,
    )
    .await
    .expect("download should succeed");
    (result, emitter)
}

#[tokio::test]
async fn e2e_message_is_returned_not_saved() {
    let fixture = TestFixture::new();
    let body = "Hello 👋\nsecond line";
    let source = fixture.create_file("Hello.txt", body.as_bytes());
    let recv_dir = fixture.output_dir();

    let share = start_share(source, SendOptions::default(), None, None)
        .await
        .expect("start_share should succeed");

    let (result, emitter) = receive_as_message(share.ticket.clone(), &recv_dir).await;

    assert_eq!(result.text.as_deref(), Some(body));
    assert!(
        visible_entries(&recv_dir).is_empty(),
        "a message must not be written to the download folder"
    );

    let completed = emitter.events_with_name("receive-completed");
    let payload: serde_json::Value =
        serde_json::from_str(completed.last().unwrap().payload.as_deref().unwrap()).unwrap();
    assert_eq!(payload["kind"], "message");
    assert_eq!(payload["text"], body);

    drop(share);
}

#[tokio::test]
async fn e2e_oversized_message_falls_back_to_a_file() {
    let fixture = TestFixture::new();
    let big = "a".repeat(engine::MAX_MESSAGE_BYTES + 1);
    let source = fixture.create_file("big.txt", big.as_bytes());
    let recv_dir = fixture.output_dir();

    let share = start_share(source, SendOptions::default(), None, None)
        .await
        .expect("start_share should succeed");

    let (result, _emitter) = receive_as_message(share.ticket.clone(), &recv_dir).await;

    assert_eq!(result.text, None);
    assert_eq!(
        std::fs::read(recv_dir.join("big.txt")).expect("file should be saved"),
        big.as_bytes()
    );

    drop(share);
}

#[tokio::test]
async fn e2e_non_utf8_message_falls_back_to_a_file() {
    let fixture = TestFixture::new();
    let bytes: &[u8] = &[0xff, 0xfe, 0x00, 0x80];
    let source = fixture.create_file("blob.txt", bytes);
    let recv_dir = fixture.output_dir();

    let share = start_share(source, SendOptions::default(), None, None)
        .await
        .expect("start_share should succeed");

    let (result, _emitter) = receive_as_message(share.ticket.clone(), &recv_dir).await;

    assert_eq!(result.text, None);
    assert_eq!(
        std::fs::read(recv_dir.join("blob.txt")).expect("file should be saved"),
        bytes
    );

    drop(share);
}

#[tokio::test]
async fn e2e_message_flag_with_several_files_saves_them() {
    let fixture = TestFixture::new();
    let a = fixture.create_file("a.txt", b"aaa");
    let b = fixture.create_file("b.txt", b"bbb");
    let recv_dir = fixture.output_dir();

    let share = start_share_items(vec![a, b], SendOptions::default(), &None, None)
        .await
        .expect("start_share_items should succeed");

    let (result, _emitter) = receive_as_message(share.ticket.clone(), &recv_dir).await;

    assert_eq!(result.text, None);
    assert_eq!(std::fs::read(recv_dir.join("a.txt")).unwrap(), b"aaa");
    assert_eq!(std::fs::read(recv_dir.join("b.txt")).unwrap(), b"bbb");

    drop(share);
}
