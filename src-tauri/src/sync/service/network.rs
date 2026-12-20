//! The running threads: finding devices, answering calls and syncing on a schedule.

use super::*;

impl SyncService {
    pub(super) fn discover(&self, rx: &mdns_sd::Receiver<ServiceEvent>, stop: &AtomicBool) {
        let me = self.db.device_id().to_string();
        while !stop.load(Ordering::SeqCst) {
            match rx.recv_timeout(Duration::from_millis(500)) {
                Ok(ServiceEvent::ServiceResolved(s)) => {
                    let Some(id) = s.get_property_val_str("id").map(str::to_string) else {
                        continue;
                    };
                    if id == me || s.get_property_val_str("v") != Some(&PROTOCOL.to_string()) {
                        continue;
                    }
                    let addrs: Vec<SocketAddr> = s
                        .get_addresses_v4()
                        .into_iter()
                        .filter(|ip| is_private(IpAddr::V4(*ip)))
                        .map(|ip| SocketAddr::new(IpAddr::V4(ip), s.get_port()))
                        .collect();
                    if addrs.is_empty() {
                        continue;
                    }
                    let found = Nearby {
                        name: s
                            .get_property_val_str("name")
                            .unwrap_or("Device")
                            .chars()
                            .take(60)
                            .collect(),
                        platform: s
                            .get_property_val_str("os")
                            .unwrap_or("")
                            .chars()
                            .take(20)
                            .collect(),
                        addrs,
                        pairing: s.get_property_val_str("pair") == Some("1"),
                        fullname: s.get_fullname().to_string(),
                    };
                    let _ = self.with(|i| i.nearby.insert(id, found));
                    self.notify(false);
                }
                Ok(ServiceEvent::ServiceRemoved(_, full)) => {
                    let _ = self.with(|i| i.nearby.retain(|_, n| n.fullname != full));
                    self.notify(false);
                }
                Ok(_) => {}
                Err(mdns_sd::RecvTimeoutError::Timeout) => {}
                Err(_) => break,
            }
        }
    }

    pub(super) fn listen(self: &Arc<Self>, listener: &TcpListener, stop: &AtomicBool) {
        let active = Arc::new(AtomicUsize::new(0));
        while !stop.load(Ordering::SeqCst) {
            match listener.accept() {
                Ok((stream, addr)) => {
                    if !is_private(addr.ip()) {
                        log::warn!("sync: refused a connection from outside this network");
                        continue;
                    }
                    let Some(slot) = Slot::take(&active) else {
                        log::warn!("sync: too many connections at once; closed one");
                        continue;
                    };
                    let me = Arc::clone(self);
                    spawn("sync-answer", move || {
                        let _slot = slot;
                        if let Err(e) = me.answer(stream) {
                            log::warn!("sync: {e}");
                        }
                    });
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(200));
                }
                Err(e) => {
                    log::warn!("sync: {e}");
                    std::thread::sleep(Duration::from_secs(1));
                }
            }
        }
    }

    pub(super) fn schedule(self: &Arc<Self>, stop: &AtomicBool) {
        while !stop.load(Ordering::SeqCst) {
            std::thread::sleep(TICK);
            if stop.load(Ordering::SeqCst) {
                break;
            }
            let peers = self.db.read(engine::peers).unwrap_or_default();
            let top = self.db.read(engine::top).unwrap_or(0);
            let force = self.with(|i| std::mem::take(&mut i.force)).unwrap_or(false);
            for p in peers {
                let go = self.with(|i| {
                    if i.busy.contains(&p.id) {
                        return None;
                    }
                    let changed = top > i.synced_top.get(&p.id).copied().unwrap_or(-1);
                    let stale = i.tried.get(&p.id).is_none_or(|t| t.elapsed() >= EVERY);
                    let found = i.nearby.get(&p.id).map(|n| n.addrs.clone());
                    // A typed-in address is tried only now and then: if the
                    // device is off, each try waits for the connect timeout.
                    let go = if found.is_some() {
                        force || changed || stale
                    } else {
                        force || stale
                    };
                    if !go || (found.is_none() && p.address.is_none()) {
                        return None;
                    }
                    i.busy.insert(p.id.clone());
                    i.tried.insert(p.id.clone(), Instant::now());
                    Some(found)
                });
                let Ok(Some(found)) = go else { continue };
                let me = Arc::clone(self);
                spawn("sync-call", move || {
                    let r = match found {
                        Some(addrs) => me.call(&p, &addrs),
                        None => match p.address.as_deref().map(parse_address) {
                            Some(Ok(addrs)) => me.call(&p, &addrs),
                            Some(Err(e)) => Err((Stage::Connect, e)),
                            None => Ok(()),
                        },
                    };
                    let _ = me.with(|i| i.busy.remove(&p.id));
                    if let Err((stage, e)) = r {
                        log::warn!("sync with {}: {e}", p.name);
                        let _ =
                            me.with(|i| i.problems.insert(p.id.clone(), plain_problem(stage, &e)));
                        me.notify(false);
                    }
                });
            }
        }
    }

    pub(super) fn me(&self) -> (String, String, String) {
        (self.db.device_id().to_string(), self.my_name(), platform())
    }

    /// Syncs with a paired device. On failure, says where it stopped.
    pub(super) fn call(&self, peer: &Peer, addrs: &[SocketAddr]) -> Result<(), (Stage, AppError)> {
        let at = |stage: Stage| move |e: AppError| (stage, e);
        let mut s = connect(addrs).map_err(at(Stage::Connect))?;
        let (id, name, os) = self.me();
        wire::send_intro(
            &mut s,
            &Intro {
                kind: IntroKind::Sync,
                device_id: id.clone(),
                protocol: PROTOCOL,
            },
        )
        .map_err(at(Stage::Connect))?;
        let mut ch = wire::handshake(s, &peer.key, true).map_err(at(Stage::Secure))?;
        let hi = session::hello(&mut ch, (&id, &name, &os)).map_err(at(Stage::Secure))?;
        if hi.device_id != peer.id {
            return Err((
                Stage::Connect,
                AppError::validation(
                    "A different device answered at that address. Check the address.",
                ),
            ));
        }
        self.saw_clock(&peer.id, hi.clock_off);
        self.saw_name(peer, &hi.name);
        let ctx = Ctx {
            db: &self.db,
            blobs: &*self.blobs,
            peer: &peer.id,
        };
        let tally = session::run_caller(&mut ch, &ctx).map_err(at(Stage::Exchange))?;
        self.finish(&peer.id, peer.alias.as_deref().unwrap_or(&hi.name), tally)
            .map_err(at(Stage::Exchange))
    }

    pub(super) fn saw_clock(&self, peer: &str, off: Option<i64>) {
        let _ = self.with(|i| match off {
            Some(off) => i.clock_off.insert(peer.to_string(), off),
            None => i.clock_off.remove(peer),
        });
    }

    /// Answers a connection from another device.
    pub(super) fn answer(&self, mut s: TcpStream) -> AppResult<()> {
        s.set_nonblocking(false)?;
        s.set_read_timeout(Some(INTRO_TIMEOUT))?;
        s.set_write_timeout(Some(IO_TIMEOUT))?;
        let intro = wire::read_intro(&mut s)?;
        s.set_read_timeout(Some(IO_TIMEOUT))?;
        if intro.protocol != PROTOCOL {
            return Err(AppError::Internal(
                "sync: the other device runs a different version".into(),
            ));
        }
        let (id, name, os) = self.me();
        match intro.kind {
            IntroKind::Sync => {
                let Some(peer) = self.db.read(|c| engine::peer(c, &intro.device_id))? else {
                    return Err(AppError::Internal(
                        "sync: a device that is not paired tried to connect".into(),
                    ));
                };
                let mut ch = wire::handshake(s, &peer.key, false)?;
                let hi = session::hello(&mut ch, (&id, &name, &os))?;
                if hi.device_id != peer.id {
                    return Err(AppError::Internal(
                        "sync: the device gave a different id".into(),
                    ));
                }
                self.saw_clock(&peer.id, hi.clock_off);
                self.saw_name(&peer, &hi.name);
                let ctx = Ctx {
                    db: &self.db,
                    blobs: &*self.blobs,
                    peer: &peer.id,
                };
                let tally = session::run_answer(&mut ch, &ctx)?;
                self.finish(&peer.id, peer.alias.as_deref().unwrap_or(&hi.name), tally)
            }
            IntroKind::Pair => {
                // A few wrong tries use the code up; one device at a time.
                let code = self.with(|i| {
                    let c = i
                        .pairing
                        .as_ref()
                        .filter(|(_, until)| *until > now_ms())
                        .map(|(code, _)| code.clone());
                    if c.is_some() && i.tries.begin() {
                        c
                    } else {
                        None
                    }
                })?;
                let Some(code) = code else {
                    return Err(AppError::Internal(
                        "sync: pairing was tried with no code on show, or another device was pairing".into(),
                    ));
                };
                let result = (|| -> AppResult<Paired> {
                    let key = wire::pake(&mut s, &code)?;
                    let mut ch = wire::handshake(s, &key, false)?;
                    let hi = session::hello(&mut ch, (&id, &name, &os))?;
                    self.saw_clock(&hi.device_id, hi.clock_off);
                    Ok((ch, key, hi.device_id, hi.name, hi.platform))
                })();
                let (mut ch, key, their, their_name, their_os) = match result {
                    Ok(v) => {
                        let _ = self.with(|i| {
                            i.pairing = None;
                            i.tries.done();
                        });
                        self.reannounce(false);
                        v
                    }
                    Err(e) => {
                        let spent = self
                            .with(|i| {
                                let spent = i.tries.miss();
                                if spent {
                                    i.pairing = None;
                                }
                                i.error = Some(if spent {
                                    "Devices tried to pair with a wrong code several times. Show a new code and try again.".into()
                                } else {
                                    "A device tried to pair with a wrong code. The code on screen still works.".into()
                                });
                                spent
                            })
                            .unwrap_or(true);
                        if spent {
                            self.reannounce(false);
                        }
                        self.notify(false);
                        return Err(e);
                    }
                };
                if their != intro.device_id {
                    return Err(AppError::Internal(
                        "sync: the device gave a different id".into(),
                    ));
                }
                self.db.sync_write(|tx, now| {
                    engine::save_peer(tx, &their, &their_name, &their_os, &key, now)
                })?;
                self.with(|i| {
                    i.paired_with = Some(their_name.clone());
                    i.error = None;
                    i.busy.insert(their.clone());
                })?;
                self.notify(false);
                let ctx = Ctx {
                    db: &self.db,
                    blobs: &*self.blobs,
                    peer: &their,
                };
                let r = session::run_answer(&mut ch, &ctx);
                let _ = self.with(|i| i.busy.remove(&their));
                self.finish(&their, &their_name, r?)
            }
        }
    }

    pub(super) fn finish(&self, peer: &str, name: &str, tally: Tally) -> AppResult<()> {
        self.db
            .sync_write(|tx, now| engine::set_synced(tx, peer, now))?;
        let top = self.db.read(engine::top)?;
        // The summary is a nicety: a failure to build it does not fail the sync.
        let ((changes, more), clashes) = self
            .db
            .read(|c| {
                Ok((
                    summary::changes(c, &tally.rows)?,
                    summary::clashes(c, &tally.rows)?,
                ))
            })
            .unwrap_or_else(|e| {
                log::warn!("sync: could not list what changed: {e}");
                ((Vec::new(), 0), Vec::new())
            });
        self.with(|i| {
            i.synced_top.insert(peer.to_string(), top);
            i.problems.remove(peer);
            i.error = None;
            let now = now_ms();
            // A sync that brought nothing keeps the last list of changes.
            let (changes, more, clashes, changes_at, changes_from) = match &i.last {
                Some(l) if tally.received == 0 => (
                    l.changes.clone(),
                    l.more,
                    l.clashes.clone(),
                    l.changes_at,
                    l.changes_from.clone(),
                ),
                _ => (changes, more, clashes, now, name.to_string()),
            };
            i.last = Some(LastSync {
                at: now,
                changes_at,
                changes_from,
                device: name.to_string(),
                received: u32::try_from(tally.received).unwrap_or(u32::MAX),
                sent: u32::try_from(tally.sent).unwrap_or(u32::MAX),
                files: u32::try_from(tally.files).unwrap_or(u32::MAX),
                notes: tally.notes.clone(),
                changes,
                more,
                clashes,
            });
        })?;
        self.notify(tally.notes_changed);
        Ok(())
    }
}
