//! How two devices talk over one connection.
//!
//! - The first frame, in the clear, says who is calling and whether to sync
//!   or to pair. It holds no data.
//! - Pairing: both sides run SPAKE2 with the one-time code. A wrong code
//!   gives a different key and the next step fails; someone watching the
//!   network learns nothing they could use to guess the code offline.
//! - Everything after that runs inside Noise (NNpsk0, X25519, ChaCha20-Poly1305,
//!   BLAKE2s) keyed with the pair's key: only the two paired devices can
//!   finish the handshake, and each connection has fresh session keys.
//!
//! Any byte stream works (TCP today), so another transport can reuse this.

use std::io::{Read, Write};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use snow::TransportState;
use spake2::{Ed25519Group, Identity, Password, Spake2};

use crate::error::{AppError, AppResult};

/// Version of the messages; both sides must match.
pub const PROTOCOL: u32 = 1;
const NOISE: &str = "Noise_NNpsk0_25519_ChaChaPoly_BLAKE2s";
const PAKE_ID: &[u8] = b"nextaskspace pair v1";
/// Largest Noise message.
const MAX_FRAME: usize = 65535;
/// Plain bytes per Noise message, leaving room for the 16-byte tag.
const CHUNK: usize = 65000;
/// Largest message after joining its chunks.
pub const MAX_MESSAGE: usize = 64 * 1024 * 1024;

fn net(e: impl std::fmt::Display) -> AppError {
    AppError::Internal(format!("sync connection: {e}"))
}

fn write_frame(w: &mut impl Write, bytes: &[u8]) -> AppResult<()> {
    if bytes.len() > MAX_FRAME {
        return Err(net("frame too large"));
    }
    let len = u32::try_from(bytes.len()).map_err(net)?;
    w.write_all(&len.to_be_bytes())?;
    w.write_all(bytes)?;
    w.flush()?;
    Ok(())
}

fn read_frame(r: &mut impl Read) -> AppResult<Vec<u8>> {
    let mut len = [0u8; 4];
    r.read_exact(&mut len)?;
    let len = usize::try_from(u32::from_be_bytes(len)).map_err(net)?;
    if len > MAX_FRAME {
        return Err(net("frame too large"));
    }
    let mut buf = vec![0u8; len];
    r.read_exact(&mut buf)?;
    Ok(buf)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IntroKind {
    Sync,
    Pair,
}

/// The first frame.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Intro {
    pub kind: IntroKind,
    pub device_id: String,
    pub protocol: u32,
}

pub fn send_intro(w: &mut impl Write, intro: &Intro) -> AppResult<()> {
    write_frame(w, &serde_json::to_vec(intro)?)
}

pub fn read_intro(r: &mut impl Read) -> AppResult<Intro> {
    let bytes = read_frame(r)?;
    if bytes.len() > 512 {
        return Err(net("intro too large"));
    }
    Ok(serde_json::from_slice(&bytes)?)
}

/// Turns the one-time code into a shared key. Both sides call this with
/// their code; the keys match only if the codes did.
pub fn pake(stream: &mut (impl Read + Write), code: &str) -> AppResult<[u8; 32]> {
    let (state, msg) = Spake2::<Ed25519Group>::start_symmetric(
        &Password::new(code.as_bytes()),
        &Identity::new(PAKE_ID),
    );
    write_frame(stream, &msg)?;
    let theirs = read_frame(stream)?;
    let key = state.finish(&theirs).map_err(|e| net(format!("{e:?}")))?;
    key.try_into().map_err(|_| net("unexpected key size"))
}

/// An encrypted connection.
pub struct Channel<S> {
    stream: S,
    noise: TransportState,
    buf: Vec<u8>,
}

/// Runs the Noise handshake with the pair's key.
pub fn handshake<S: Read + Write>(
    mut stream: S,
    key: &[u8; 32],
    initiator: bool,
) -> AppResult<Channel<S>> {
    let params = NOISE.parse().map_err(net)?;
    let builder = snow::Builder::new(params).psk(0, key).map_err(net)?;
    let mut hs = if initiator {
        builder.build_initiator()
    } else {
        builder.build_responder()
    }
    .map_err(net)?;
    let mut buf = vec![0u8; MAX_FRAME];
    let mut scratch = vec![0u8; MAX_FRAME];
    if initiator {
        let n = hs.write_message(&[], &mut buf).map_err(net)?;
        write_frame(&mut stream, &buf[..n])?;
        let msg = read_frame(&mut stream)?;
        hs.read_message(&msg, &mut scratch)
            .map_err(|_| net("the other device did not accept the key"))?;
    } else {
        let msg = read_frame(&mut stream)?;
        hs.read_message(&msg, &mut scratch)
            .map_err(|_| net("the other device did not accept the key"))?;
        let n = hs.write_message(&[], &mut buf).map_err(net)?;
        write_frame(&mut stream, &buf[..n])?;
    }
    let noise = hs.into_transport_mode().map_err(net)?;
    Ok(Channel { stream, noise, buf })
}

impl<S: Read + Write> Channel<S> {
    fn send_part(&mut self, plain: &[u8]) -> AppResult<()> {
        let n = self
            .noise
            .write_message(plain, &mut self.buf)
            .map_err(net)?;
        write_frame(&mut self.stream, &self.buf[..n])
    }

    fn recv_part(&mut self) -> AppResult<Vec<u8>> {
        let msg = read_frame(&mut self.stream)?;
        let mut out = vec![0u8; msg.len()];
        let n = self.noise.read_message(&msg, &mut out).map_err(net)?;
        out.truncate(n);
        Ok(out)
    }

    pub fn send<T: Serialize>(&mut self, msg: &T) -> AppResult<()> {
        let bytes = serde_json::to_vec(msg)?;
        if bytes.len() > MAX_MESSAGE {
            return Err(net("message too large"));
        }
        let len = u32::try_from(bytes.len()).map_err(net)?;
        self.send_part(&len.to_be_bytes())?;
        for part in bytes.chunks(CHUNK) {
            self.send_part(part)?;
        }
        Ok(())
    }

    pub fn recv<T: DeserializeOwned>(&mut self) -> AppResult<T> {
        let head = self.recv_part()?;
        let len: [u8; 4] = head
            .as_slice()
            .try_into()
            .map_err(|_| net("bad message header"))?;
        let len = usize::try_from(u32::from_be_bytes(len)).map_err(net)?;
        if len > MAX_MESSAGE {
            return Err(net("message too large"));
        }
        // Grow as the data arrives instead of reserving what the sender claims.
        let mut bytes = Vec::with_capacity(len.min(1024 * 1024));
        while bytes.len() < len {
            let part = self.recv_part()?;
            if part.is_empty() || bytes.len() + part.len() > len {
                return Err(net("bad message"));
            }
            bytes.extend_from_slice(&part);
        }
        Ok(serde_json::from_slice(&bytes)?)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use std::net::{TcpListener, TcpStream};

    fn pair() -> (TcpStream, TcpStream) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let a = TcpStream::connect(l.local_addr().unwrap()).unwrap();
        let (b, _) = l.accept().unwrap();
        (a, b)
    }

    #[test]
    fn same_code_gives_same_key_and_a_working_channel() {
        let (mut a, mut b) = pair();
        let h = std::thread::spawn(move || {
            let k = pake(&mut b, "4821 7730").unwrap();
            let mut ch = handshake(b, &k, false).unwrap();
            let got: String = ch.recv().unwrap();
            ch.send(&format!("{got}!")).unwrap();
            // A large message crosses in many chunks.
            let big: Vec<u8> = ch.recv().unwrap();
            assert_eq!(big.len(), 300_000);
            k
        });
        let k = pake(&mut a, "4821 7730").unwrap();
        let mut ch = handshake(a, &k, true).unwrap();
        ch.send(&"hello").unwrap();
        let back: String = ch.recv().unwrap();
        assert_eq!(back, "hello!");
        ch.send(&vec![7u8; 300_000]).unwrap();
        assert_eq!(h.join().unwrap(), k);
    }

    #[test]
    fn a_wrong_code_fails_the_handshake() {
        let (mut a, mut b) = pair();
        let h = std::thread::spawn(move || {
            let k = pake(&mut b, "1111 1111").unwrap();
            handshake(b, &k, false).is_err()
        });
        let k = pake(&mut a, "2222 2222").unwrap();
        // The initiator's first message goes out; the reply never verifies.
        let mine = handshake(a, &k, true);
        assert!(h.join().unwrap());
        assert!(mine.is_err());
    }

    #[test]
    fn intro_round_trips() {
        let (mut a, mut b) = pair();
        let intro = Intro {
            kind: IntroKind::Pair,
            device_id: "d1".into(),
            protocol: PROTOCOL,
        };
        send_intro(&mut a, &intro).unwrap();
        assert_eq!(read_intro(&mut b).unwrap(), intro);
    }
}
