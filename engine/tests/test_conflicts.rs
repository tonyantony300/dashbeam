mod common;

use common::{MockEventEmitter, TestFixture};
use engine::{download, start_share, ReceiveOptions, SendOptions};

#[tokio::test]
async fn e2e_filename_conflict_resolved() {
    let fixture = TestFixture::new();
    let source = fixture.create_file("report.txt", b"new version of report");
    let recv_dir = fixture.output_dir();

    std::fs::write(recv_dir.join("report.txt"), b"old version of report")
        .expect("should create conflicting file");

    let receiver_emitter = MockEventEmitter::new();

    let share = start_share(source, SendOptions::default(), None, None)
        .await
        .expect("start_share should succeed");

    let (_cancel_tx, cancel_rx) = common::no_cancel();
    download(
        share.ticket.clone(),
        ReceiveOptions {
            output_dir: Some(recv_dir.clone()),
            ..Default::default()
        },
        Some(receiver_emitter.clone()),
        cancel_rx,
    )
    .await
    .expect("download should succeed even with conflict");

    let renamed = std::fs::read_to_string(recv_dir.join("report (1).txt"))
        .expect("renamed file should exist");
    assert_eq!(renamed, "new version of report");

    let original = std::fs::read_to_string(recv_dir.join("report.txt"))
        .expect("original file should still exist");
    assert_eq!(
        original, "old version of report",
        "original file must NOT be overwritten during conflict resolution"
    );

    assert!(
        receiver_emitter.has_event("receive-conflicts"),
        "should emit receive-conflicts event"
    );

    drop(share);
}

#[tokio::test]
async fn e2e_original_file_preserved() {
    let fixture = TestFixture::new();
    let source = fixture.create_file("keep_me.txt", b"incoming data");
    let recv_dir = fixture.output_dir();

    std::fs::write(recv_dir.join("keep_me.txt"), b"original data, do not touch")
        .expect("should create original file");

    let share = start_share(source, SendOptions::default(), None, None)
        .await
        .expect("start_share should succeed");

    let (_cancel_tx, cancel_rx) = common::no_cancel();
    download(
        share.ticket.clone(),
        ReceiveOptions {
            output_dir: Some(recv_dir.clone()),
            ..Default::default()
        },
        None,
        cancel_rx,
    )
    .await
    .expect("download should succeed");

    let original = std::fs::read_to_string(recv_dir.join("keep_me.txt")).unwrap();
    assert_eq!(
        original, "original data, do not touch",
        "original file must NOT be overwritten"
    );

    let renamed = std::fs::read_to_string(recv_dir.join("keep_me (1).txt"))
        .expect("incoming file should have been saved under a conflict-resolved name");
    assert_eq!(
        renamed, "incoming data",
        "incoming content must be preserved"
    );

    drop(share);
}

/// Replace is only applied once the user's answer arrives, and the old file is
/// overwritten in place with no renamed copy left behind.
#[tokio::test]
async fn e2e_replace_overwrites_after_the_user_chooses() {
    let fixture = TestFixture::new();
    let source = fixture.create_file("notes.txt", b"new notes");
    let recv_dir = fixture.output_dir();
    std::fs::write(recv_dir.join("notes.txt"), b"old notes").unwrap();

    let emitter = MockEventEmitter::new();
    let share = start_share(source, SendOptions::default(), None, None)
        .await
        .expect("start_share should succeed");

    let (choice_tx, choice_rx) = tokio::sync::oneshot::channel();
    let watcher = {
        let emitter = emitter.clone();
        tokio::spawn(async move {
            while !emitter.has_event("receive-conflicts-pending") {
                tokio::time::sleep(std::time::Duration::from_millis(20)).await;
            }
            let pending = emitter.events_with_name("receive-conflicts-pending");
            assert_eq!(pending[0].payload.as_deref(), Some(r#"["notes.txt"]"#));
            choice_tx.send(engine::ConflictPolicy::Replace).unwrap();
        })
    };

    let (_cancel_tx, cancel_rx) = common::no_cancel();
    engine::download_with_conflict_choice(
        share.ticket.clone(),
        ReceiveOptions {
            output_dir: Some(recv_dir.clone()),
            ..Default::default()
        },
        Some(emitter.clone()),
        cancel_rx,
        Some(choice_rx),
    )
    .await
    .expect("download should succeed");
    watcher.await.unwrap();

    assert_eq!(
        std::fs::read_to_string(recv_dir.join("notes.txt")).unwrap(),
        "new notes"
    );
    assert!(
        !recv_dir.join("notes (1).txt").exists(),
        "no renamed copy is left"
    );
    assert!(
        !emitter.has_event("receive-conflicts"),
        "nothing was renamed"
    );
    drop(share);
}

/// With nobody answering (the sender side of the choice is dropped), both are kept.
#[tokio::test]
async fn e2e_no_answer_keeps_both() {
    let fixture = TestFixture::new();
    let source = fixture.create_file("photo.jpg", b"incoming");
    let recv_dir = fixture.output_dir();
    std::fs::write(recv_dir.join("photo.jpg"), b"original").unwrap();

    let share = start_share(source, SendOptions::default(), None, None)
        .await
        .expect("start_share should succeed");
    let (choice_tx, choice_rx) = tokio::sync::oneshot::channel::<engine::ConflictPolicy>();
    drop(choice_tx);

    let (_cancel_tx, cancel_rx) = common::no_cancel();
    engine::download_with_conflict_choice(
        share.ticket.clone(),
        ReceiveOptions {
            output_dir: Some(recv_dir.clone()),
            ..Default::default()
        },
        None,
        cancel_rx,
        Some(choice_rx),
    )
    .await
    .expect("download should succeed");

    assert_eq!(
        std::fs::read(recv_dir.join("photo.jpg")).unwrap(),
        b"original"
    );
    assert_eq!(
        std::fs::read(recv_dir.join("photo (1).jpg")).unwrap(),
        b"incoming"
    );
    drop(share);
}
