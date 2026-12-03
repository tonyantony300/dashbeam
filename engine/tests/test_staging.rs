//! Receives are staged inside the destination folder, not the system temp dir,
//! so a transfer only ever needs space on the drive the user picked.

mod common;

use common::TestFixture;
use engine::{download, start_share, AddrInfoOptions, ReceiveOptions, SendOptions};
use std::path::{Path, PathBuf};
use std::str::FromStr;

/// Bigger than one chunk group, so the file is staged in several writes.
const BIG: usize = 1024 * 1024;

/// A `BIG` payload unique to `seed`. Tests run in parallel and the temp-dir
/// staging path is keyed by content, so tests that touch it must not share it.
fn payload(seed: usize) -> Vec<u8> {
    (0..BIG).map(|i| ((i + seed) % 251) as u8).collect()
}

fn hash_hex(ticket: &str) -> String {
    let parsed = iroh_blobs::ticket::BlobTicket::from_str(ticket).unwrap();
    data_encoding::HEXLOWER.encode(parsed.hash().as_bytes())
}

/// Every entry directly inside `dir`, by name.
fn entries(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().to_string())
        .collect();
    names.sort();
    names
}

/// A ticket that carries its own addresses, so these tests do not depend on
/// the public DNS discovery service being reachable.
fn send_options() -> SendOptions {
    SendOptions {
        ticket_type: AddrInfoOptions::RelayAndAddresses,
        ..Default::default()
    }
}

async fn wait_until_gone(path: &Path) -> bool {
    for _ in 0..200 {
        if !path.exists() {
            return true;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    !path.exists()
}

async fn receive(ticket: &str, output_dir: &Path) -> anyhow::Result<()> {
    let (_cancel_tx, cancel_rx) = common::no_cancel();
    download(
        ticket.to_string(),
        ReceiveOptions {
            output_dir: Some(output_dir.to_path_buf()),
            ..Default::default()
        },
        None,
        cancel_rx,
    )
    .await
    .map(|_| ())
}

#[tokio::test]
async fn e2e_partial_store_lives_in_the_destination_not_temp() {
    let fixture = TestFixture::new();
    let source = fixture.create_file("big.bin", &payload(1));
    let recv_dir = fixture.output_dir();

    let share = start_share(source, send_options(), None, None)
        .await
        .unwrap();
    let hash = hash_hex(&share.ticket);
    let staged = native::storage::recv_store_dir(&hash, &recv_dir);
    let in_temp = native::storage::temp_recv_store_dir(&hash);
    let _ = std::fs::remove_dir_all(&in_temp);

    // Cancel at once: the store is opened before the cancel is observed.
    let (cancel_tx, cancel_rx) = tokio::sync::oneshot::channel::<()>();
    cancel_tx.send(()).unwrap();
    let result = download(
        share.ticket.clone(),
        ReceiveOptions {
            output_dir: Some(recv_dir.clone()),
            ..Default::default()
        },
        None,
        cancel_rx,
    )
    .await;
    assert!(result.is_err());

    assert_eq!(staged.parent(), Some(recv_dir.as_path()));
    assert!(
        staged.is_dir(),
        "partial store should sit in the destination"
    );
    assert!(!in_temp.exists(), "nothing may be staged in the temp dir");

    let _ = std::fs::remove_dir_all(&staged);
    drop(share);
}

#[tokio::test]
async fn e2e_finished_receive_leaves_only_the_files_behind() {
    let fixture = TestFixture::new();
    let source = fixture.create_file("big.bin", &payload(2));
    let expected = std::fs::read(&source).unwrap();
    let recv_dir = fixture.output_dir();

    let share = start_share(source, send_options(), None, None)
        .await
        .unwrap();
    let hash = hash_hex(&share.ticket);
    let staged = native::storage::recv_store_dir(&hash, &recv_dir);
    let in_temp = native::storage::temp_recv_store_dir(&hash);
    let _ = std::fs::remove_dir_all(&in_temp);

    receive(&share.ticket, &recv_dir).await.expect("download");

    assert_eq!(std::fs::read(recv_dir.join("big.bin")).unwrap(), expected);
    assert!(
        wait_until_gone(&staged).await,
        "staging dir should be removed"
    );
    assert_eq!(entries(&recv_dir), vec!["big.bin".to_string()]);
    assert!(!in_temp.exists());

    drop(share);
}

/// A blob listed under two names is staged once: the first name gets the
/// staged file, the second a copy.
#[tokio::test]
async fn e2e_identical_files_in_one_transfer_all_arrive() {
    let fixture = TestFixture::new();
    let payload: Vec<u8> = (0..BIG).map(|i| (i % 241) as u8).collect();
    let source = fixture.create_dir_with_files(
        "twins",
        &[
            ("a.bin", payload.as_slice()),
            ("nested/b.bin", payload.as_slice()),
            ("small.txt", b"tiny"),
        ],
    );
    let recv_dir = fixture.output_dir();

    let share = start_share(source, send_options(), None, None)
        .await
        .unwrap();
    receive(&share.ticket, &recv_dir).await.expect("download");

    let root = recv_dir.join("twins");
    assert_eq!(std::fs::read(root.join("a.bin")).unwrap(), payload);
    assert_eq!(std::fs::read(root.join("nested/b.bin")).unwrap(), payload);
    assert_eq!(std::fs::read(root.join("small.txt")).unwrap(), b"tiny");

    drop(share);
}

/// A destination that cannot host the store must not fail the transfer.
#[tokio::test]
async fn e2e_falls_back_to_temp_when_the_destination_cannot_host_the_store() {
    let fixture = TestFixture::new();
    let source = fixture.create_file("big.bin", &payload(3));
    let expected = std::fs::read(&source).unwrap();
    let recv_dir = fixture.output_dir();

    let share = start_share(source, send_options(), None, None)
        .await
        .unwrap();
    let hash = hash_hex(&share.ticket);
    // A plain file where the store directory would go makes opening it fail.
    let blocker: PathBuf = native::storage::recv_store_dir(&hash, &recv_dir);
    std::fs::write(&blocker, b"not a directory").unwrap();
    let in_temp = native::storage::temp_recv_store_dir(&hash);

    receive(&share.ticket, &recv_dir).await.expect("download");

    assert_eq!(std::fs::read(recv_dir.join("big.bin")).unwrap(), expected);
    assert_eq!(
        std::fs::read(&blocker).unwrap(),
        b"not a directory",
        "whatever was already there is left alone"
    );
    assert!(
        wait_until_gone(&in_temp).await,
        "temp store should be removed"
    );

    drop(share);
}

/// Placement takes the staged files one by one, and a staged file is the
/// verified payload whatever happened to the files already placed: a failed
/// placement keeps what it did not place, so a retry does not fetch it again.
#[tokio::test]
async fn e2e_failed_placement_keeps_the_unplaced_files_staged() {
    let fixture = TestFixture::new();
    let payload: Vec<u8> = (0..BIG).map(|i| (i % 233) as u8).collect();
    let source = fixture.create_dir_with_files(
        "broken",
        &[
            ("a.bin", payload.as_slice()),
            ("sub/b.bin", payload.as_slice()),
        ],
    );
    let recv_dir = fixture.output_dir();
    // A file where `broken/sub/` must be created makes that export fail.
    std::fs::create_dir_all(recv_dir.join("broken")).unwrap();
    std::fs::write(recv_dir.join("broken/sub"), b"in the way").unwrap();

    let share = start_share(source, send_options(), None, None)
        .await
        .unwrap();
    let staged = native::storage::recv_store_dir(&hash_hex(&share.ticket), &recv_dir);

    let result = receive(&share.ticket, &recv_dir).await;

    assert!(
        result.is_err(),
        "the blocked placement must fail the receive"
    );
    assert_eq!(
        std::fs::read(staged.join(iroh_blobs::Hash::new(&payload).to_hex())).unwrap(),
        payload,
        "the file not yet placed stays staged"
    );

    drop(share);
}

/// A leftover store that can no longer be opened is removed when the receive
/// falls back to the temp dir, not orphaned in the destination.
#[tokio::test]
async fn e2e_unusable_leftover_store_is_removed_on_fallback() {
    let fixture = TestFixture::new();
    let payload: Vec<u8> = (0..BIG).map(|i| (i % 229) as u8).collect();
    let source = fixture.create_file("leftover.bin", &payload);
    let recv_dir = fixture.output_dir();

    let share = start_share(source, send_options(), None, None)
        .await
        .unwrap();
    let hash = hash_hex(&share.ticket);
    let staged = native::storage::recv_store_dir(&hash, &recv_dir);
    // A directory where the probe file goes makes the store fail to open.
    std::fs::create_dir_all(staged.join(".probe")).unwrap();
    let in_temp = native::storage::temp_recv_store_dir(&hash);

    receive(&share.ticket, &recv_dir).await.expect("download");

    assert_eq!(
        std::fs::read(recv_dir.join("leftover.bin")).unwrap(),
        payload
    );
    assert!(!staged.exists(), "the unusable store must be removed");
    assert!(
        wait_until_gone(&in_temp).await,
        "temp store should be removed"
    );

    drop(share);
}

/// Payload whose first bytes an earlier, interrupted receive already staged.
fn staged_payload() -> Vec<u8> {
    (0..300 * 1024).map(|i| (i % 227) as u8).collect()
}

/// Where the receive of `ticket` stages the blob of `content`.
fn staged_blob(ticket: &str, recv_dir: &Path, content: &[u8]) -> PathBuf {
    native::storage::recv_store_dir(&hash_hex(ticket), recv_dir)
        .join(iroh_blobs::Hash::new(content).to_hex())
}

#[tokio::test]
async fn e2e_receive_continues_a_partially_staged_file() {
    let fixture = TestFixture::new();
    let payload = staged_payload();
    let source = fixture.create_file("resumed.bin", &payload);
    let recv_dir = fixture.output_dir();

    let share = start_share(source, send_options(), None, None)
        .await
        .unwrap();
    let staged = staged_blob(&share.ticket, &recv_dir, &payload);
    std::fs::create_dir_all(staged.parent().unwrap()).unwrap();
    std::fs::write(&staged, &payload[..100_000]).unwrap();

    receive(&share.ticket, &recv_dir).await.expect("download");

    assert_eq!(
        std::fs::read(recv_dir.join("resumed.bin")).unwrap(),
        payload
    );
    assert!(wait_until_gone(staged.parent().unwrap()).await);

    drop(share);
}

/// Staged bytes are written without fsync, so a crash can leave garbage. The
/// resumed file then fails its hash check; the next attempt starts it over.
#[tokio::test]
async fn e2e_corrupt_staged_prefix_is_refetched_on_retry() {
    let fixture = TestFixture::new();
    let payload = staged_payload();
    let source = fixture.create_file("resumed.bin", &payload);
    let recv_dir = fixture.output_dir();

    let share = start_share(source, send_options(), None, None)
        .await
        .unwrap();
    let staged = staged_blob(&share.ticket, &recv_dir, &payload);
    std::fs::create_dir_all(staged.parent().unwrap()).unwrap();
    std::fs::write(&staged, vec![0u8; 100_000]).unwrap();

    assert!(receive(&share.ticket, &recv_dir).await.is_err());
    assert!(!recv_dir.join("resumed.bin").exists());
    assert!(!staged.exists(), "the corrupt staged file is dropped");

    receive(&share.ticket, &recv_dir).await.expect("retry");
    assert_eq!(
        std::fs::read(recv_dir.join("resumed.bin")).unwrap(),
        payload
    );

    drop(share);
}

/// A placement that fails after placing some files keeps the rest staged and
/// records what it placed. The retry places only the rest, from staging,
/// without reaching the sender.
#[tokio::test]
async fn e2e_failed_placement_is_finished_without_the_sender() {
    let fixture = TestFixture::new();
    let (first, second) = (payload(5), payload(4));
    let source = fixture.create_dir_with_files(
        "folder",
        &[
            ("a.bin", first.as_slice()),
            ("inner/b.bin", second.as_slice()),
        ],
    );
    let recv_dir = fixture.output_dir();
    // A file where the receive needs `inner/` fails the second placement.
    std::fs::create_dir_all(recv_dir.join("folder")).unwrap();
    let blocker = recv_dir.join("folder/inner");
    std::fs::write(&blocker, b"in the way").unwrap();

    let share = start_share(source, send_options(), None, None)
        .await
        .unwrap();
    let ticket = share.ticket.clone();
    assert!(receive(&ticket, &recv_dir).await.is_err());
    let staging = native::storage::recv_store_dir(&hash_hex(&ticket), &recv_dir);
    assert_eq!(std::fs::read(recv_dir.join("folder/a.bin")).unwrap(), first);
    assert!(
        staging
            .join(iroh_blobs::Hash::new(&second).to_hex())
            .exists(),
        "the file not yet placed is kept"
    );

    share.router.shutdown().await.unwrap();
    drop(share);
    std::fs::remove_file(&blocker).unwrap();

    receive(&ticket, &recv_dir)
        .await
        .expect("placed from staging");
    assert_eq!(
        std::fs::read(recv_dir.join("folder/inner/b.bin")).unwrap(),
        second
    );
    assert_eq!(
        entries(&recv_dir.join("folder")),
        ["a.bin", "inner"],
        "the file placed before is not placed again"
    );
    assert!(wait_until_gone(&staging).await);
}
