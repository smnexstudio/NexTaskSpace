//! One sync between two connected devices. The caller pulls the other's new
//! changes and missing attachment files, then hands over and serves the
//! same in return:
//!
//! caller: Pull → Batch … → WantBlobs → Blob … BlobsDone → YourTurn
//! other:  Pull → Batch … → WantBlobs → Blob … BlobsDone → Bye

use std::collections::BTreeSet;
use std::io::{Read, Write};

use serde::{Deserialize, Serialize};

use super::engine::{self, BATCH, Change};
use super::wire::Channel;
use crate::blob::BlobStore;
use crate::db::Db;
use crate::error::{AppError, AppResult};

/// Attachment files asked for in one message.
const BLOBS_PER_ASK: usize = 100;
/// Larger files are not sent (they stay on the device that has them). This is
/// the attachment limit, so every file added in the app can be synced; only a
/// larger file restored from a backup stays where it is.
pub(super) const MAX_BLOB: usize = crate::commands::files::MAX_ATTACHMENT_BYTES;
// A file travels hex-encoded (twice its size) inside one message.
const _: () = assert!(MAX_BLOB * 2 + 4096 <= super::wire::MAX_MESSAGE);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum Msg {
    Hello {
        device_id: String,
        name: String,
        platform: String,
        /// The sender's clock (ms), to warn when two clocks disagree. Older
        /// versions leave it out.
        #[serde(default)]
        time: i64,
    },
    Pull {
        after: i64,
    },
    Batch {
        changes: Vec<Change>,
        last: i64,
        more: bool,
    },
    WantBlobs {
        shas: Vec<String>,
    },
    Blob {
        sha: String,
        data: String,
    },
    BlobsDone,
    YourTurn,
    Bye,
}

/// What one sync moved.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Tally {
    pub received: usize,
    pub sent: usize,
    pub files: usize,
    pub notes: Vec<String>,
    pub notes_changed: bool,
    /// Rows the received changes were for: (table, row id).
    pub rows: BTreeSet<(String, String)>,
}

/// The other device, as its hello says.
#[derive(Debug, Clone, PartialEq)]
pub struct Hi {
    pub device_id: String,
    pub name: String,
    pub platform: String,
    /// Their clock minus this one, in ms; None from older versions.
    pub clock_off: Option<i64>,
}

pub struct Ctx<'a> {
    pub db: &'a Db,
    pub blobs: &'a dyn BlobStore,
    /// The other device.
    pub peer: &'a str,
}

fn unexpected(m: &Msg) -> AppError {
    AppError::Internal(format!("sync: unexpected message {m:?}"))
}

/// Says hello and checks the other device is the one expected.
pub fn hello<S: Read + Write>(ch: &mut Channel<S>, me: (&str, &str, &str)) -> AppResult<Hi> {
    ch.send(&Msg::Hello {
        device_id: me.0.into(),
        name: me.1.into(),
        platform: me.2.into(),
        time: crate::db::now_ms(),
    })?;
    match ch.recv()? {
        Msg::Hello {
            device_id,
            name,
            platform,
            time,
        } => Ok(Hi {
            device_id,
            name: name.chars().take(80).collect(),
            platform: platform.chars().take(20).collect(),
            clock_off: (time > 0).then(|| time - crate::db::now_ms()),
        }),
        m => Err(unexpected(&m)),
    }
}

fn pull<S: Read + Write>(ch: &mut Channel<S>, ctx: &Ctx<'_>, tally: &mut Tally) -> AppResult<()> {
    let mut after = ctx
        .db
        .read(|c| engine::peer(c, ctx.peer))?
        .map_or(0, |p| p.cursor);
    let local = ctx.db.device_id().to_string();
    loop {
        ch.send(&Msg::Pull { after })?;
        match ch.recv()? {
            Msg::Batch {
                changes,
                last,
                more,
            } => {
                if changes.iter().any(|c| c.table_name == "notes") {
                    tally.notes_changed = true;
                }
                let applied = ctx.db.sync_write(|tx, now| {
                    let a = engine::apply(tx, &local, now, &changes)?;
                    engine::set_cursor(tx, ctx.peer, last)?;
                    Ok(a)
                })?;
                ctx.db.observe_time(applied.newest);
                tally.received += applied.received;
                tally.notes.extend(applied.notes);
                tally.rows.extend(applied.rows);
                if applied.refused > 0 {
                    log::warn!(
                        "sync: refused {} invalid changes from {}",
                        applied.refused,
                        ctx.peer
                    );
                }
                after = last;
                if !more {
                    break;
                }
            }
            m => return Err(unexpected(&m)),
        }
    }
    let missing = ctx.db.read(|c| engine::missing_blobs(c, ctx.blobs))?;
    for ask in missing.chunks(BLOBS_PER_ASK) {
        ch.send(&Msg::WantBlobs { shas: ask.to_vec() })?;
        loop {
            match ch.recv()? {
                Msg::Blob { sha, data } => {
                    let Ok(bytes) = hex::decode(&data) else {
                        continue;
                    };
                    if crate::blob::sha256_hex(&bytes) == sha {
                        ctx.blobs.put(&bytes)?;
                        tally.files += 1;
                    }
                }
                Msg::BlobsDone => break,
                m => return Err(unexpected(&m)),
            }
        }
    }
    Ok(())
}

/// Answers the other device until it hands over (YourTurn) or ends (Bye).
fn serve<S: Read + Write>(ch: &mut Channel<S>, ctx: &Ctx<'_>, tally: &mut Tally) -> AppResult<Msg> {
    loop {
        match ch.recv()? {
            Msg::Pull { after } => {
                let (changes, last, more) = ctx
                    .db
                    .read(|c| engine::changes_after(c, after, ctx.peer, BATCH))?;
                tally.sent += changes.len();
                ch.send(&Msg::Batch {
                    changes,
                    last,
                    more,
                })?;
            }
            Msg::WantBlobs { shas } => {
                for sha in shas.iter().take(BLOBS_PER_ASK) {
                    if !ctx.blobs.exists(sha).unwrap_or(false) {
                        continue;
                    }
                    let Ok(bytes) = ctx.blobs.get(sha) else {
                        continue;
                    };
                    if bytes.len() > MAX_BLOB {
                        log::warn!("sync: {sha} is too large to send ({} bytes)", bytes.len());
                        continue;
                    }
                    ch.send(&Msg::Blob {
                        sha: sha.clone(),
                        data: hex::encode(bytes),
                    })?;
                }
                ch.send(&Msg::BlobsDone)?;
            }
            m @ (Msg::YourTurn | Msg::Bye) => return Ok(m),
            m => return Err(unexpected(&m)),
        }
    }
}

/// The device that opened the connection.
pub fn run_caller<S: Read + Write>(ch: &mut Channel<S>, ctx: &Ctx<'_>) -> AppResult<Tally> {
    let mut tally = Tally::default();
    pull(ch, ctx, &mut tally)?;
    ch.send(&Msg::YourTurn)?;
    match serve(ch, ctx, &mut tally)? {
        Msg::Bye => Ok(tally),
        m => Err(unexpected(&m)),
    }
}

/// The device that accepted it.
pub fn run_answer<S: Read + Write>(ch: &mut Channel<S>, ctx: &Ctx<'_>) -> AppResult<Tally> {
    let mut tally = Tally::default();
    match serve(ch, ctx, &mut tally)? {
        Msg::YourTurn => {}
        m => return Err(unexpected(&m)),
    }
    pull(ch, ctx, &mut tally)?;
    ch.send(&Msg::Bye)?;
    Ok(tally)
}
