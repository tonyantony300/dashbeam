//! Receive a collection straight into a staging directory of plain files.
//!
//! iroh-blobs' get state machine verifies every chunk against the ticket's
//! BLAKE3 root as it arrives; the verified bytes go to a writer thread that
//! appends them to `<staging>/<hash>`. A received file therefore costs one
//! create plus its writes: no blob-store database, no per-blob `fsync`, and
//! no copy out of a store afterwards — `export` renames the files into place.
//!
//! An interrupted receive leaves its staged files behind. The next attempt
//! keeps every file that hashes correctly and continues a partial one from
//! the last whole chunk group, verifying it in full once it is complete.
//! Once every file is staged and verified, the collection's own blobs (its
//! hash seq and its names) are staged beside them, so an attempt that finds
//! them can place the files without reaching the sender.
//!
//! Skipping `fsync` on staged files is deliberate: per-file fsync is what made
//! many-file receives slow, and a crash-corrupted partial file is caught by the
//! full-file BLAKE3 check on resume and refetched on the next attempt.

use std::collections::{HashMap, HashSet};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use anyhow::Context;
use bao_tree::io::fsm::BaoContentItem;
use bytes::Bytes;
use iroh_blobs::{
    format::collection::{Collection, CollectionMeta},
    get::fsm::{self, BlobContentNext, ConnectedNext, EndBlobNext},
    hashseq::HashSeq,
    protocol::{ChunkRanges, ChunkRangesExt, ChunkRangesSeq, GetRequest},
    Hash,
};
use protocol::{AppHandle, ProbedCollection, ReceiveProgress};
use tokio::sync::{mpsc, oneshot};

use crate::export::Placed;

/// iroh-blobs sends data in chunk groups of this many bytes; a partial file is
/// resumed from the last whole group.
const CHUNK_GROUP_BYTES: u64 = 16 * 1024;

/// Writes queued ahead of the disk. Leaves are at most one chunk group, so
/// this bounds the buffered data to a few MiB.
const WRITE_QUEUE: usize = 256;

pub struct Downloaded {
    pub collection: Collection,
    pub total_files: u64,
    pub payload_size: u64,
    /// Wire time for the payload, excluding connection setup and disk export.
    pub download_duration_ms: u64,
}

/// The staged file of `hash` inside `staging`.
pub fn staged_path(staging: &Path, hash: &Hash) -> PathBuf {
    staging.join(hash.to_hex())
}

/// Where the collection's own blobs, its hash seq and its names, are staged.
/// Apart from the files: a payload file may hash like either, and placing it
/// must not take the collection with it.
const ROOT_FILE: &str = "collection";
const NAMES_FILE: &str = "names";

/// The collection `root` as an earlier attempt staged it in full, every file
/// still to be placed verified; `None` when anything is missing or does not
/// hash, and the collection has to be fetched. Entries in `placed` were
/// placed by an earlier attempt and need no staged file.
pub async fn load_staged(
    staging: &Path,
    root: Hash,
    placed: &Placed,
    writer: &StagingWriter,
    app_handle: &AppHandle,
) -> Option<Downloaded> {
    let (collection, payload_size) = writer
        .read_staged(staging.to_path_buf(), root, placed.clone())
        .await
        .ok()??;
    emit_file_names(app_handle, &collection);
    // Reports the whole payload as present.
    ReceiveProgress::start(app_handle, payload_size, payload_size);
    Some(Downloaded {
        total_files: collection.len() as u64,
        collection,
        payload_size,
        download_duration_ms: 0,
    })
}

fn read_staged(
    staging: &Path,
    root: Hash,
    placed: &Placed,
    stop: &AtomicBool,
) -> Option<(Collection, u64)> {
    if stop.load(Ordering::Relaxed) {
        return None;
    }
    let root_bytes = std::fs::read(staging.join(ROOT_FILE)).ok()?;
    if Hash::new(&root_bytes) != root {
        return None;
    }
    let links = HashSeq::new(Bytes::from(root_bytes))?;
    let meta_hash = links.get(0)?;
    if stop.load(Ordering::Relaxed) {
        return None;
    }
    let meta = std::fs::read(staging.join(NAMES_FILE)).ok()?;
    if Hash::new(&meta) != meta_hash {
        return None;
    }
    if stop.load(Ordering::Relaxed) {
        return None;
    }
    let collection = parse_collection(&links, &meta).ok()?;
    let mut verified: HashMap<Hash, u64> = HashMap::new();
    let mut hash_buf = vec![0u8; HASH_BUFFER];
    let mut payload_size = 0;
    for (index, hash) in links.iter().skip(1).enumerate() {
        if stop.load(Ordering::Relaxed) {
            return None;
        }
        if let Some(entry) = placed.get(&index).filter(|e| e.hash == hash) {
            payload_size += entry.size;
            continue;
        }
        let size = match verified.get(&hash) {
            Some(size) => *size,
            None => {
                let path = staged_path(staging, &hash);
                let size = std::fs::metadata(&path).ok()?.len();
                if hash_file_into(&path, &mut hash_buf, stop).ok()? != hash {
                    return None;
                }
                verified.insert(hash, size);
                size
            }
        };
        payload_size += size;
    }
    Some((collection, payload_size))
}

/// The collection named by `meta` over the files of the hash seq `links`.
/// `Collection::read_fsm` pairs the two lists with `zip`, which would quietly
/// drop names without a file; a mismatch is rejected here instead.
fn parse_collection(links: &HashSeq, meta: &[u8]) -> anyhow::Result<Collection> {
    let mut meta: CollectionMeta =
        postcard::from_bytes(meta).context("the collection's names are malformed")?;
    anyhow::ensure!(meta.check_header(), "the payload is not a collection");
    let files = links.len().saturating_sub(1);
    anyhow::ensure!(
        meta.names().len() == files,
        "the collection lists {} names for {} files",
        meta.names().len(),
        files
    );
    Ok(std::mem::take(meta.names_mut())
        .into_iter()
        .zip(links.iter().skip(1))
        .collect())
}

/// Downloads the probed collection into `staging`, reusing whatever an earlier
/// attempt already staged there and skipping files only `placed` entries need.
pub async fn download_to_staging(
    probed: ProbedCollection,
    root: Hash,
    staging: &Path,
    placed: &Placed,
    writer: &StagingWriter,
    app_handle: &AppHandle,
) -> anyhow::Result<Downloaded> {
    let ProbedCollection {
        connection,
        hash_seq,
        sizes,
        split,
    } = probed;
    let total_files = sizes.len().saturating_sub(1) as u64;
    let payload_size = split.payload_bytes;

    // `blobs[0]` is the collection metadata, kept in memory until the files
    // are staged; the rest are the files, each staged on disk.
    let blobs: Vec<(Hash, u64)> = hash_seq.iter().zip(sizes.iter().copied()).collect();
    let meta_hash = blobs
        .first()
        .map(|(hash, _)| *hash)
        .context("the collection has no metadata")?;
    let plan = writer
        .plan(staging.to_path_buf(), blobs.clone(), placed.clone())
        .await?;

    let mut ranges = vec![ChunkRanges::all(), ChunkRanges::all()];
    ranges.extend(plan.iter().map(|step| match step {
        Step::Fetch { from } => ChunkRanges::chunks(from / 1024..),
        Step::Skip | Step::Repeat { .. } => ChunkRanges::empty(),
    }));
    let request = GetRequest::new(root, ChunkRangesSeq::from_ranges(ranges));

    let connected = fsm::start(connection, request, Default::default())
        .next()
        .await
        .context("payload request failed")?;
    let ConnectedNext::StartRoot(start_root) =
        connected.next().await.context("payload response failed")?
    else {
        anyhow::bail!("sender did not send the collection root");
    };
    let (at_end, root_bytes) = start_root
        .next()
        .concatenate_into_vec()
        .await
        .context("reading the collection failed")?;
    let EndBlobNext::MoreChildren(at_meta) = at_end.next() else {
        anyhow::bail!("sender did not send the collection metadata");
    };
    let (at_end, meta_bytes) = at_meta
        .next(meta_hash)
        .concatenate_into_vec()
        .await
        .context("reading the collection metadata failed")?;
    let collection = parse_collection(&hash_seq, &meta_bytes)?;
    emit_file_names(app_handle, &collection);
    let mut next = at_end.next();

    let (already, repeats) = initial_progress(&plan, &blobs, placed);
    let already = already.min(payload_size);
    let mut progress = ReceiveProgress::start(app_handle, already, payload_size);
    let mut received = already;

    let closing = loop {
        let more = match next {
            EndBlobNext::MoreChildren(more) => more,
            EndBlobNext::Closing(closing) => break closing,
        };
        // Offset 0 is the root and 1 the metadata, read above.
        let index = more.offset() as usize - 1;
        let Some(&(hash, _)) = blobs.get(index) else {
            break more.finish();
        };
        let Step::Fetch { from } = plan[index - 1] else {
            anyhow::bail!("sender sent blob {index}, which was not requested");
        };
        writer
            .send(WriteOp::Open {
                path: staged_path(staging, &hash),
                at: from,
            })
            .await?;
        let (mut content, _size) = more
            .next(hash)
            .next()
            .await
            .context("reading a blob header failed")?;
        let end = loop {
            match content.next().await {
                BlobContentNext::More((rest, item)) => {
                    content = rest;
                    if let BaoContentItem::Leaf(leaf) = item.map_err(explain_decode_error)? {
                        received += leaf.data.len() as u64;
                        writer
                            .send(WriteOp::Write {
                                offset: leaf.offset,
                                data: leaf.data,
                            })
                            .await?;
                        progress.record(received);
                    }
                }
                BlobContentNext::Done(end) => break end,
            }
        };
        if repeats[index - 1] > 0 {
            progress.credit(repeats[index - 1]);
            progress.record(received);
        }
        next = end.next();
    };
    closing
        .next()
        .await
        .context("closing the payload request failed")?;
    // The wire part is over; what follows is local work.
    progress.stop();
    writer.flush().await?;

    // A resumed file's earlier part was written by another attempt, without
    // fsync; only the whole file's hash proves it intact.
    let resumed: Vec<(PathBuf, Hash)> = plan
        .iter()
        .zip(blobs.iter().skip(1))
        .filter_map(|(step, (hash, _))| match step {
            Step::Fetch { from } if *from > 0 => Some((staged_path(staging, hash), *hash)),
            _ => None,
        })
        .collect();
    if !resumed.is_empty() {
        writer.verify(resumed).await?;
    }

    // Every file is staged and verified. The root goes last: finding it is
    // what makes a later attempt try to place the files without the sender.
    writer
        .write_file(staging.join(NAMES_FILE), meta_bytes.into())
        .await?;
    writer
        .write_file(staging.join(ROOT_FILE), root_bytes.into())
        .await?;
    writer.flush().await?;

    Ok(Downloaded {
        collection,
        total_files,
        payload_size,
        download_duration_ms: progress.finish(),
    })
}

/// A chunk that couldn't be read, named by what it says about the transfer.
/// Only a hash mismatch means bad data; the others mean it was cut off.
fn explain_decode_error(e: fsm::DecodeError) -> anyhow::Error {
    let why = match &e {
        fsm::DecodeError::Read { .. } => "the connection to the sender broke",
        fsm::DecodeError::ChunkNotFound { .. }
        | fsm::DecodeError::ParentNotFound { .. }
        | fsm::DecodeError::LeafNotFound { .. } => "the sender stopped before sending everything",
        fsm::DecodeError::ParentHashMismatch { .. } | fsm::DecodeError::LeafHashMismatch { .. } => {
            "received data failed verification (the file may have changed while it was sent)"
        }
        _ => "receiving the data failed",
    };
    anyhow::Error::new(e).context(why)
}

fn emit_file_names(app_handle: &AppHandle, collection: &Collection) {
    let Some(handle) = app_handle else {
        return;
    };
    if collection.is_empty() {
        return;
    }
    let names: Vec<&str> = collection.iter().map(|(name, _)| name.as_str()).collect();
    let payload = serde_json::to_string(&names).unwrap_or_else(|_| "[]".to_string());
    if let Err(e) = handle.emit_event_with_payload("receive-file-names", &payload) {
        tracing::warn!("Failed to emit receive-file-names: {e}");
    }
}

/// What to request for one payload blob.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    /// Already staged and verified.
    Skip,
    /// The same blob as payload entry `of`, which is staged once for both.
    Repeat { of: usize },
    /// Fetch from byte `from` (a chunk-group boundary) to the end.
    Fetch { from: u64 },
}

/// Computes the bytes already present at startup and the duplicate-entry bytes
/// to credit once each fetched blob completes. Already-placed entries count at
/// startup and are never credited again; an unplaced duplicate of a fetched
/// blob claims the wire copy if the first occurrence was already placed, so
/// neither is double-counted.
fn initial_progress(plan: &[Step], blobs: &[(Hash, u64)], placed: &Placed) -> (u64, Vec<u64>) {
    let mut repeats = vec![0u64; plan.len()];
    let mut wire_claimed = vec![false; plan.len()];
    let mut already = 0u64;
    for (index, (step, (hash, size))) in plan.iter().zip(blobs.iter().skip(1)).enumerate() {
        if placed.get(&index).is_some_and(|e| e.hash == *hash) {
            already = already.saturating_add(*size);
            continue;
        }
        match *step {
            Step::Skip => already = already.saturating_add(*size),
            Step::Fetch { from } => {
                wire_claimed[index] = true;
                already = already.saturating_add(from);
            }
            Step::Repeat { of } => match plan[of] {
                Step::Skip => already = already.saturating_add(*size),
                Step::Fetch { from } if !wire_claimed[of] => {
                    wire_claimed[of] = true;
                    already = already.saturating_add(from);
                }
                Step::Fetch { .. } | Step::Repeat { .. } => {
                    repeats[of] = repeats[of].saturating_add(*size);
                }
            },
        }
    }
    (already, repeats)
}

/// One step per payload blob (`blobs[1..]`; entry 0 is the metadata). A blob
/// whose entries are all `placed` already is skipped without looking for it.
fn plan_resume(
    staging: &Path,
    blobs: &[(Hash, u64)],
    placed: &Placed,
    stop: &AtomicBool,
) -> anyhow::Result<Vec<Step>> {
    let needed: HashSet<Hash> = blobs
        .iter()
        .skip(1)
        .enumerate()
        .filter(|(index, (hash, _))| !placed.get(index).is_some_and(|e| e.hash == *hash))
        .map(|(_, (hash, _))| *hash)
        .collect();
    let has_staged = std::fs::read_dir(staging)
        .map(|mut d| d.next().is_some())
        .unwrap_or(true);
    let mut seen = HashMap::new();
    let mut hash_buf = Vec::new();
    let mut plan = Vec::with_capacity(blobs.len().saturating_sub(1));
    for (index, (hash, size)) in blobs.iter().skip(1).enumerate() {
        anyhow::ensure!(!stop.load(Ordering::Relaxed), "cancelled");
        if let Some(&of) = seen.get(hash) {
            plan.push(Step::Repeat { of });
            continue;
        }
        seen.insert(*hash, index);
        if !needed.contains(hash) {
            plan.push(Step::Skip);
            continue;
        }
        if !has_staged {
            plan.push(Step::Fetch { from: 0 });
            continue;
        }
        let path = staged_path(staging, hash);
        let staged = match std::fs::metadata(&path) {
            Ok(meta) => meta.len(),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                plan.push(Step::Fetch { from: 0 });
                continue;
            }
            Err(e) => return Err(e).with_context(|| format!("cannot inspect {}", path.display())),
        };
        let step = if staged == *size {
            if hash_buf.is_empty() {
                hash_buf.resize(HASH_BUFFER, 0);
            }
            if hash_file_into(&path, &mut hash_buf, stop)? == *hash {
                Step::Skip
            } else {
                Step::Fetch { from: 0 }
            }
        } else if staged < *size {
            Step::Fetch {
                from: staged / CHUNK_GROUP_BYTES * CHUNK_GROUP_BYTES,
            }
        } else {
            Step::Fetch { from: 0 }
        };
        plan.push(step);
    }
    Ok(plan)
}

pub(crate) const HASH_BUFFER: usize = 256 * 1024;

/// Hashes the file at `path` using `buf`, giving up between reads once `stop` is set.
pub(crate) fn hash_file_into(
    path: &Path,
    buf: &mut [u8],
    stop: &AtomicBool,
) -> anyhow::Result<Hash> {
    let mut file =
        std::fs::File::open(path).with_context(|| format!("cannot open {}", path.display()))?;
    let mut hasher = bao_tree::blake3::Hasher::new();
    loop {
        anyhow::ensure!(!stop.load(Ordering::Relaxed), "cancelled");
        let n = file.read(buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(Hash::from_bytes(*hasher.finalize().as_bytes()))
}

/// Checks resumed files against their hashes and deletes one that does not
/// match, failing the receive; the next attempt fetches it again. A check cut
/// short by `stop` deletes nothing, so the next attempt checks the file again.
fn verify_resumed(files: &[(PathBuf, Hash)], stop: &AtomicBool) -> anyhow::Result<()> {
    let mut buf = vec![0u8; HASH_BUFFER];
    for (path, hash) in files {
        if hash_file_into(path, &mut buf, stop)? != *hash {
            let _ = std::fs::remove_file(path);
            anyhow::bail!("a resumed file did not match its hash; retry the transfer");
        }
    }
    Ok(())
}

enum WriteOp {
    /// Verify whether `staging` already holds the complete collection `root`.
    /// Run on the writer thread so [`StagingWriter::abort`] stops hashing
    /// immediately and [`StagingWriter::finish`] joins it before returning.
    ReadStaged {
        staging: PathBuf,
        root: Hash,
        placed: Placed,
        done: oneshot::Sender<Option<(Collection, u64)>>,
    },
    /// Inspect `staging` and decide which blobs to skip, resume, or fetch.
    /// Run on the writer thread so [`StagingWriter::abort`] stops hashing
    /// immediately and [`StagingWriter::finish`] joins it before returning.
    Plan {
        staging: PathBuf,
        blobs: Vec<(Hash, u64)>,
        placed: Placed,
        done: oneshot::Sender<anyhow::Result<Vec<Step>>>,
    },
    /// Make `path` the current file, keeping its first `at` bytes.
    Open {
        path: PathBuf,
        at: u64,
    },
    Write {
        offset: u64,
        data: Bytes,
    },
    /// Answered once every earlier operation is on disk (in the page cache).
    Flush(oneshot::Sender<()>),
    /// Hash the files and delete the first that does not match (see
    /// [`verify_resumed`]). Done here rather than on a blocking task of its
    /// own so that [`StagingWriter::finish`] waits for it: a cancelled attempt
    /// must not delete a file once a later attempt writes it.
    Verify {
        files: Vec<(PathBuf, Hash)>,
        done: oneshot::Sender<anyhow::Result<()>>,
    },
}

/// A thread that performs the staging writes in order, so the network side
/// never blocks on the disk unless the queue is full.
pub struct StagingWriter {
    tx: mpsc::Sender<WriteOp>,
    task: tokio::task::JoinHandle<()>,
    /// Why the writer stopped early, for whoever finds its queue closed.
    failure: Arc<Mutex<Option<String>>>,
    /// Set by [`abort`](Self::abort) to cut a running verification short.
    stop: Arc<AtomicBool>,
}

impl StagingWriter {
    pub fn spawn() -> Self {
        let (tx, rx) = mpsc::channel(WRITE_QUEUE);
        let failure = Arc::new(Mutex::new(None));
        let stop = Arc::new(AtomicBool::new(false));
        let slot = failure.clone();
        let stopping = stop.clone();
        let task = tokio::task::spawn_blocking(move || {
            let mut rx = rx;
            if let Err(e) = write_loop(&mut rx, &stopping) {
                *slot.lock().unwrap() = Some(e.to_string());
            }
            // Closing the queue only now guarantees senders find the cause.
            drop(rx);
        });
        Self {
            tx,
            task,
            failure,
            stop,
        }
    }

    /// For a cancelled receive: a verification in progress stops at its next
    /// read, so [`finish`](Self::finish) does not wait for a whole file.
    pub fn abort(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    fn failed(&self) -> anyhow::Error {
        match self.failure.lock().unwrap().as_deref() {
            Some(cause) => anyhow::anyhow!("writing a received file failed: {cause}"),
            None => anyhow::anyhow!("writing a received file failed"),
        }
    }

    async fn send(&self, op: WriteOp) -> anyhow::Result<()> {
        // A closed queue means the writer stopped on an error.
        self.tx.send(op).await.map_err(|_| self.failed())
    }

    async fn flush(&self) -> anyhow::Result<()> {
        let (done_tx, done_rx) = oneshot::channel();
        self.send(WriteOp::Flush(done_tx)).await?;
        done_rx.await.map_err(|_| self.failed())
    }

    async fn read_staged(
        &self,
        staging: PathBuf,
        root: Hash,
        placed: Placed,
    ) -> anyhow::Result<Option<(Collection, u64)>> {
        let (done, result) = oneshot::channel();
        self.send(WriteOp::ReadStaged {
            staging,
            root,
            placed,
            done,
        })
        .await?;
        result.await.map_err(|_| self.failed())
    }

    async fn plan(
        &self,
        staging: PathBuf,
        blobs: Vec<(Hash, u64)>,
        placed: Placed,
    ) -> anyhow::Result<Vec<Step>> {
        let (done, result) = oneshot::channel();
        self.send(WriteOp::Plan {
            staging,
            blobs,
            placed,
            done,
        })
        .await?;
        result.await.map_err(|_| self.failed())?
    }

    async fn verify(&self, files: Vec<(PathBuf, Hash)>) -> anyhow::Result<()> {
        let (done, result) = oneshot::channel();
        self.send(WriteOp::Verify { files, done }).await?;
        result.await.map_err(|_| self.failed())?
    }

    /// Queues `path` to be replaced by `data`.
    async fn write_file(&self, path: PathBuf, data: Bytes) -> anyhow::Result<()> {
        self.send(WriteOp::Open { path, at: 0 }).await?;
        self.send(WriteOp::Write { offset: 0, data }).await
    }

    /// Waits for every queued operation; afterwards nothing touches the
    /// staging dir.
    pub async fn finish(self) -> anyhow::Result<()> {
        drop(self.tx);
        self.task.await.context("staging writer panicked")?;
        match self.failure.lock().unwrap().take() {
            Some(cause) => Err(anyhow::anyhow!("writing a received file failed: {cause}")),
            None => Ok(()),
        }
    }
}

/// Leaves arrive one chunk group (16 KiB) at a time; buffering them cuts the
/// write calls per MiB from 64 to one.
const WRITE_BUFFER: usize = 1024 * 1024;

/// The file currently open in [`write_loop`], its path, and its logical cursor
/// (including bytes still buffered in the writer's reusable buffer).
struct OpenFile {
    file: std::fs::File,
    path: PathBuf,
    cursor: u64,
}

fn with_path(path: &Path, e: std::io::Error) -> std::io::Error {
    std::io::Error::new(e.kind(), format!("{}: {e}", path.display()))
}

fn flush_buf(current: &mut OpenFile, buf: &mut Vec<u8>) -> std::io::Result<()> {
    if buf.is_empty() {
        return Ok(());
    }
    let res = current.file.write_all(buf);
    buf.clear();
    res.map_err(|e| with_path(&current.path, e))
}

/// Writes out what `current` still buffers and closes it.
/// Skipping `fsync` here is deliberate; see the module doc.
fn close(current: &mut Option<OpenFile>, buf: &mut Vec<u8>) -> std::io::Result<()> {
    match current.take() {
        Some(mut open) => flush_buf(&mut open, buf),
        None => Ok(()),
    }
}

fn write_loop(rx: &mut mpsc::Receiver<WriteOp>, stop: &AtomicBool) -> std::io::Result<()> {
    let mut current: Option<OpenFile> = None;
    // One reusable write buffer for the whole transfer so many small files do
    // not allocate and drop a 1 MiB `BufWriter` per file.
    let mut buf = Vec::with_capacity(WRITE_BUFFER);
    while let Some(op) = rx.blocking_recv() {
        match op {
            WriteOp::ReadStaged {
                staging,
                root,
                placed,
                done,
            } => {
                close(&mut current, &mut buf)?;
                let _ = done.send(read_staged(&staging, root, &placed, stop));
            }
            WriteOp::Plan {
                staging,
                blobs,
                placed,
                done,
            } => {
                close(&mut current, &mut buf)?;
                let _ = done.send(plan_resume(&staging, &blobs, &placed, stop));
            }
            WriteOp::Open { path, at } => {
                close(&mut current, &mut buf)?;
                let open = || -> std::io::Result<std::fs::File> {
                    let mut file = std::fs::OpenOptions::new()
                        .create(true)
                        .write(true)
                        .truncate(at == 0)
                        .open(&path)?;
                    if at > 0 {
                        file.set_len(at)?;
                        file.seek(SeekFrom::Start(at))?;
                    }
                    Ok(file)
                };
                let file = open().map_err(|e| with_path(&path, e))?;
                current = Some(OpenFile {
                    file,
                    path,
                    cursor: at,
                });
            }
            WriteOp::Write { offset, data } => {
                let Some(open) = current.as_mut() else {
                    return Err(std::io::Error::other("write before open"));
                };
                if open.cursor != offset {
                    flush_buf(open, &mut buf)?;
                    open.file
                        .seek(SeekFrom::Start(offset))
                        .map_err(|e| with_path(&open.path, e))?;
                }
                if buf.len() + data.len() > WRITE_BUFFER {
                    flush_buf(open, &mut buf)?;
                }
                if data.len() >= WRITE_BUFFER {
                    open.file
                        .write_all(&data)
                        .map_err(|e| with_path(&open.path, e))?;
                } else {
                    buf.extend_from_slice(&data);
                }
                open.cursor = offset + data.len() as u64;
            }
            WriteOp::Flush(done) => {
                close(&mut current, &mut buf)?;
                let _ = done.send(());
            }
            WriteOp::Verify { files, done } => {
                close(&mut current, &mut buf)?;
                let _ = done.send(verify_resumed(&files, stop));
            }
        }
    }
    close(&mut current, &mut buf)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(dir: &Path, data: &[u8]) -> Hash {
        let hash = Hash::new(data);
        std::fs::write(staged_path(dir, &hash), data).unwrap();
        hash
    }

    #[test]
    fn plan_keeps_verified_files_and_resumes_partial_ones() {
        let dir = tempfile::tempdir().unwrap();
        let meta = (Hash::new(b"meta"), 4);
        let done = vec![7u8; 40_000];
        let done_hash = write(dir.path(), &done);
        let big = vec![9u8; 100_000];
        let big_hash = Hash::new(&big);
        std::fs::write(staged_path(dir.path(), &big_hash), &big[..40_000]).unwrap();
        let fresh = Hash::new(b"fresh");

        let plan = plan_resume(
            dir.path(),
            &[
                meta,
                (done_hash, done.len() as u64),
                (big_hash, big.len() as u64),
                (fresh, 5),
                (done_hash, done.len() as u64),
                (fresh, 5),
            ],
            &Placed::new(),
            &AtomicBool::new(false),
        )
        .unwrap();

        assert_eq!(
            plan,
            vec![
                Step::Skip,
                Step::Fetch { from: 32 * 1024 },
                Step::Fetch { from: 0 },
                Step::Repeat { of: 0 },
                Step::Repeat { of: 2 },
            ]
        );
    }

    #[test]
    fn plan_refetches_a_complete_looking_file_that_does_not_hash() {
        let dir = tempfile::tempdir().unwrap();
        let hash = Hash::new(b"right");
        std::fs::write(staged_path(dir.path(), &hash), b"wrong").unwrap();

        let plan = plan_resume(
            dir.path(),
            &[(Hash::new(b"m"), 1), (hash, 5)],
            &Placed::new(),
            &AtomicBool::new(false),
        )
        .unwrap();

        assert_eq!(plan, vec![Step::Fetch { from: 0 }]);
    }

    #[test]
    fn plan_skips_a_blob_only_placed_entries_need() {
        let dir = tempfile::tempdir().unwrap();
        let (gone, kept) = (Hash::new(b"gone"), Hash::new(b"kept"));
        let blobs = [(Hash::new(b"m"), 1), (gone, 4), (kept, 4), (kept, 4)];
        // Entry 1 is placed but entry 2 still needs the same staged file.
        let placed = placed_entries(&[(0, 4, gone), (1, 4, kept)]);

        let plan = plan_resume(dir.path(), &blobs, &placed, &AtomicBool::new(false)).unwrap();

        assert_eq!(
            plan,
            vec![Step::Skip, Step::Fetch { from: 0 }, Step::Repeat { of: 1 }]
        );
    }

    #[test]
    fn a_cancelled_check_keeps_the_resumed_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("resumed");
        std::fs::write(&path, b"not what was promised").unwrap();

        let checked = verify_resumed(&[(path.clone(), Hash::new(b"x"))], &AtomicBool::new(true));

        assert!(checked.is_err());
        assert!(path.exists(), "an unfinished check deletes nothing");
    }

    fn meta_with_names(names: &[&str]) -> Vec<u8> {
        let mut meta = CollectionMeta::default();
        meta.names_mut().extend(names.iter().map(|n| n.to_string()));
        postcard::to_stdvec(&meta).unwrap()
    }

    #[test]
    fn a_collection_with_more_names_than_files_is_rejected() {
        let meta = meta_with_names(&["a", "b"]);
        let links: HashSeq = [Hash::new(&meta), Hash::new(b"a")].into_iter().collect();

        assert!(parse_collection(&links, &meta).is_err());
    }

    #[test]
    fn a_collection_pairs_each_name_with_its_file() {
        let meta = meta_with_names(&["a", "b"]);
        let links: HashSeq = [Hash::new(&meta), Hash::new(b"a"), Hash::new(b"b")]
            .into_iter()
            .collect();

        let collection = parse_collection(&links, &meta).unwrap();

        let entries: Vec<_> = collection.iter().cloned().collect();
        assert_eq!(
            entries,
            vec![
                ("a".to_string(), Hash::new(b"a")),
                ("b".to_string(), Hash::new(b"b"))
            ]
        );
    }

    /// Stages `collection` in full, as a finished download leaves it.
    fn stage_collection(dir: &Path, collection: &Collection, files: &[&[u8]]) -> Hash {
        for data in files {
            write(dir, data);
        }
        let mut blobs = collection.to_blobs();
        let meta = blobs.next().unwrap();
        let root = blobs.next().unwrap();
        std::fs::write(dir.join(NAMES_FILE), &meta).unwrap();
        std::fs::write(dir.join(ROOT_FILE), &root).unwrap();
        Hash::new(&root)
    }

    fn placed_entries(entries: &[(usize, u64, Hash)]) -> Placed {
        entries
            .iter()
            .map(|&(index, size, hash)| {
                let entry = crate::export::PlacedEntry {
                    size,
                    hash,
                    relative_target: format!("entry-{index}"),
                    conflict: None,
                };
                (index, entry)
            })
            .collect()
    }

    /// A file may hold exactly the collection's serialized names; placing it
    /// must leave the collection readable for the entries still staged.
    #[test]
    fn a_file_shaped_like_the_names_does_not_take_them_when_placed() {
        let dir = tempfile::tempdir().unwrap();
        let names = meta_with_names(&["a", "b"]);
        let collection: Collection = [("a", Hash::new(&names)), ("b", Hash::new(b"b"))]
            .into_iter()
            .collect();
        let root = stage_collection(dir.path(), &collection, &[&names, b"b"]);
        assert_eq!(std::fs::read(dir.path().join(NAMES_FILE)).unwrap(), names);
        // Placement of entry 0 renames its staged file away.
        std::fs::remove_file(staged_path(dir.path(), &Hash::new(&names))).unwrap();

        let staged = read_staged(
            dir.path(),
            root,
            &placed_entries(&[(0, names.len() as u64, Hash::new(&names))]),
            &AtomicBool::new(false),
        );

        assert!(staged.is_some(), "the collection is still staged");
    }

    #[test]
    fn a_fully_staged_collection_is_read_back_without_the_sender() {
        let dir = tempfile::tempdir().unwrap();
        let collection: Collection = [
            ("a", Hash::new(b"same")),
            ("b", Hash::new(b"same")),
            ("c", Hash::new(b"other")),
        ]
        .into_iter()
        .collect();
        let root = stage_collection(dir.path(), &collection, &[b"same", b"other"]);

        let (read, payload_size) =
            read_staged(dir.path(), root, &Placed::new(), &AtomicBool::new(false))
                .expect("complete");

        assert_eq!(read, collection);
        assert_eq!(payload_size, 4 + 4 + 5);
    }

    #[test]
    fn a_staged_collection_missing_a_file_is_fetched_again() {
        let dir = tempfile::tempdir().unwrap();
        let collection: Collection = [("a", Hash::new(b"a")), ("b", Hash::new(b"b"))]
            .into_iter()
            .collect();
        let root = stage_collection(dir.path(), &collection, &[b"a", b"b"]);
        std::fs::write(staged_path(dir.path(), &Hash::new(b"b")), b"x").unwrap();

        assert!(read_staged(dir.path(), root, &Placed::new(), &AtomicBool::new(false)).is_none());

        std::fs::remove_file(staged_path(dir.path(), &Hash::new(b"b"))).unwrap();
        assert!(read_staged(dir.path(), root, &Placed::new(), &AtomicBool::new(false)).is_none());
    }

    #[test]
    fn files_an_earlier_attempt_placed_need_not_be_staged() {
        let dir = tempfile::tempdir().unwrap();
        let collection: Collection = [("a", Hash::new(b"a")), ("b", Hash::new(b"bb"))]
            .into_iter()
            .collect();
        let root = stage_collection(dir.path(), &collection, &[b"bb"]);

        let (_, payload_size) = read_staged(
            dir.path(),
            root,
            &placed_entries(&[(0, 1, Hash::new(b"a"))]),
            &AtomicBool::new(false),
        )
        .expect("complete");

        assert_eq!(payload_size, 1 + 2);
    }

    #[test]
    fn a_cancelled_staged_scan_stops_immediately() {
        let dir = tempfile::tempdir().unwrap();
        let collection: Collection = [("a", Hash::new(b"a"))].into_iter().collect();
        let root = stage_collection(dir.path(), &collection, &[b"a"]);

        assert!(read_staged(dir.path(), root, &Placed::new(), &AtomicBool::new(true)).is_none());
    }

    #[test]
    fn initial_progress_counts_placed_entry_whose_hash_is_still_needed() {
        let same = Hash::new(b"same");
        let blobs = [
            (Hash::new(b"m"), 1),
            (same, 100),
            (same, 100),
            (same, 100),
        ];
        let plan = vec![
            Step::Fetch { from: 16 },
            Step::Repeat { of: 0 },
            Step::Repeat { of: 0 },
        ];

        // Entry 0 already placed, entry 1 pending (claims wire copy), entry 2 pending (repeat).
        let placed = placed_entries(&[(0, 100, same)]);
        let (already, repeats) = initial_progress(&plan, &blobs, &placed);
        assert_eq!(already, 116);
        assert_eq!(repeats, vec![100, 0, 0]);

        // Only entry 0 placed and entry 1 pending: no extra repeat credit on top of wire bytes.
        let two_blobs = [(Hash::new(b"m"), 1), (same, 100), (same, 100)];
        let two_plan = vec![Step::Fetch { from: 0 }, Step::Repeat { of: 0 }];
        let (already, repeats) = initial_progress(&two_plan, &two_blobs, &placed);
        assert_eq!(already, 100);
        assert_eq!(repeats, vec![0, 0]);
    }
}
