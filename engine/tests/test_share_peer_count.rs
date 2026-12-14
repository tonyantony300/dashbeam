mod common;

use common::TestFixture;
use engine::{download, start_share_items, ReceiveOptions, SendOptions};

/// A share session records how many peers pulled the whole payload, so a
/// broadcast history row can say "shared with N devices" rather than
/// attributing one peer's timings to the session.
#[tokio::test]
async fn share_counts_every_peer_that_completed_a_full_pull() {
    let fixture = TestFixture::new();
    let file = fixture.create_file("broadcast.bin", &vec![0xCD; 4096]);

    let share = start_share_items(vec![file], SendOptions::default(), &None, None)
        .await
        .expect("start_share_items should succeed");

    assert_eq!(share.completed_peers(), 0, "nobody has pulled yet");

    for _ in 0..2 {
        let recv_dir = fixture.output_dir();
        let (_cancel_tx, cancel_rx) = common::no_cancel();
        download(
            share.ticket.clone(),
            ReceiveOptions {
                output_dir: Some(recv_dir),
                ..Default::default()
            },
            None,
            cancel_rx,
        )
        .await
        .expect("download should succeed");
    }

    assert_eq!(share.completed_peers(), 2);

    drop(share);
}

/// Identical files are one blob, so a full download moves less than their total
/// size. It must still count as completed (it was reported as never finishing).
#[tokio::test]
async fn repeated_content_still_counts_as_a_full_pull() {
    let fixture = TestFixture::new();
    let same = vec![0xAB; 512 * 1024];
    let dir = fixture.dir.path().join("dup");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("a.bin"), &same).unwrap();
    std::fs::write(dir.join("b.bin"), &same).unwrap();
    std::fs::write(dir.join("c.bin"), vec![0xCD; 128 * 1024]).unwrap();

    let share = start_share_items(vec![dir], SendOptions::default(), &None, None)
        .await
        .expect("start_share_items should succeed");
    let (_cancel_tx, cancel_rx) = common::no_cancel();
    download(
        share.ticket.clone(),
        ReceiveOptions {
            output_dir: Some(fixture.output_dir()),
            ..Default::default()
        },
        None,
        cancel_rx,
    )
    .await
    .expect("download should succeed");

    // The provider records the completion just after the download returns.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while share.completed_peers() == 0 && std::time::Instant::now() < deadline {
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    assert_eq!(share.completed_peers(), 1);
}
