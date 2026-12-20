//! Pairing, joining and removing devices, and syncing now.

use super::*;

impl SyncService {
    /// Sets or clears the typed-in address of a paired device.
    pub fn set_address(&self, device_id: &str, address: Option<&str>) -> AppResult<()> {
        let address = address.map(str::trim).filter(|a| !a.is_empty());
        if let Some(a) = address {
            parse_address(a)?;
        }
        if self.db.read(|c| engine::peer(c, device_id))?.is_none() {
            return Err(AppError::NotFound("device".into()));
        }
        self.db
            .sync_write(|tx, _| engine::set_address(tx, device_id, address))?;
        self.with(|i| {
            i.problems.remove(device_id);
            i.tried.remove(device_id);
            i.force = true;
        })?;
        self.notify(false);
        Ok(())
    }

    /// Shows a new one-time code for another device to join with.
    pub fn start_pairing(&self) -> AppResult<()> {
        if !self.running() {
            return Err(AppError::validation("Turn on sync first"));
        }
        let n = getrandom::u32().map_err(|e| AppError::Internal(e.to_string()))? % 100_000_000;
        self.with(|i| {
            i.pairing = Some((format!("{n:08}"), now_ms() + CODE_LIFE_MS));
            i.tries = Tries::default();
            i.paired_with = None;
            i.error = None;
        })?;
        self.reannounce(true);
        self.notify(false);
        Ok(())
    }

    pub fn cancel_pairing(&self) -> AppResult<()> {
        self.with(|i| {
            i.pairing = None;
            i.paired_with = None;
        })?;
        self.reannounce(false);
        self.notify(false);
        Ok(())
    }

    /// Joins a device that is showing a code. `Replace` backs this device up,
    /// then takes the other device's data in place of its own.
    pub fn join(&self, device_id: &str, code: &str, mode: JoinMode) -> AppResult<()> {
        if !self.running() {
            return Err(AppError::validation("Turn on sync first"));
        }
        let digits = code_digits(code);
        if digits.len() != 8 {
            return Err(AppError::validation("The code has 8 digits"));
        }
        let Some(target) = self.with(|i| i.nearby.get(device_id).cloned())? else {
            return Err(AppError::validation(
                "That device is no longer on this network",
            ));
        };
        if !target.pairing {
            return Err(AppError::validation(
                "That device is not showing a code. Choose Add a device on it first.",
            ));
        }
        self.join_at(&target.addrs, Some(device_id), None, &digits, mode)
    }

    /// Joins a device showing a code, by the address it shows, for
    /// networks where devices can't find each other.
    pub fn join_address(&self, address: &str, code: &str, mode: JoinMode) -> AppResult<()> {
        if !self.running() {
            return Err(AppError::validation("Turn on sync first"));
        }
        let digits = code_digits(code);
        if digits.len() != 8 {
            return Err(AppError::validation("The code has 8 digits"));
        }
        let addrs = parse_address(address)?;
        self.join_at(&addrs, None, Some(address.trim()), &digits, mode)
    }

    pub(super) fn join_at(
        &self,
        addrs: &[SocketAddr],
        expect: Option<&str>,
        address: Option<&str>,
        digits: &str,
        mode: JoinMode,
    ) -> AppResult<()> {
        let mut s =
            connect(addrs).map_err(|e| AppError::validation(plain_problem(Stage::Connect, &e)))?;
        let (id, name, os) = self.me();
        wire::send_intro(
            &mut s,
            &Intro {
                kind: IntroKind::Pair,
                device_id: id.clone(),
                protocol: PROTOCOL,
            },
        )?;
        let key = wire::pake(&mut s, digits).map_err(|_| {
            AppError::validation(
                "That device is not showing a code, or runs a different version. Choose Add a device on it first.",
            )
        })?;
        let mut ch = wire::handshake(s, &key, true).map_err(|_| {
            AppError::validation(
                "The code did not match. Show a new code on the other device and try again.",
            )
        })?;
        let hi = session::hello(&mut ch, (&id, &name, &os))?;
        if expect.is_some_and(|d| d != hi.device_id) {
            return Err(AppError::Internal(
                "sync: a different device answered".into(),
            ));
        }
        if hi.device_id == id {
            return Err(AppError::validation(
                "That address is this device. Type the other device's address.",
            ));
        }
        self.saw_clock(&hi.device_id, hi.clock_off);
        let (their, their_name, their_os) = (hi.device_id, hi.name, hi.platform);
        if mode == JoinMode::Replace {
            let dir = backup::backup_dir(&self.db, &self.data_dir)?;
            // Files stay in the attachments folder, so the database is enough,
            // and it is quick while the other device waits.
            backup::create(&self.db, &*self.blobs, &dir, BackupKind::Safety, false)?;
            self.db.sync_write(|tx, _| engine::clear_synced(tx))?;
            self.with(|i| i.synced_top.clear())?;
        }
        self.db.sync_write(|tx, now| {
            engine::save_peer(tx, &their, &their_name, &their_os, &key, now)?;
            if address.is_some() {
                engine::set_address(tx, &their, address)?;
            }
            Ok(())
        })?;
        self.with(|i| {
            i.busy.insert(their.clone());
            i.problems.remove(&their);
            i.error = None;
        })?;
        let ctx = Ctx {
            db: &self.db,
            blobs: &*self.blobs,
            peer: &their,
        };
        let r = session::run_caller(&mut ch, &ctx);
        let _ = self.with(|i| i.busy.remove(&their));
        self.finish(&their, &their_name, r?)
    }

    pub fn remove(&self, device_id: &str) -> AppResult<()> {
        self.db
            .sync_write(|tx, _| engine::remove_peer(tx, device_id))?;
        self.with(|i| {
            i.synced_top.remove(device_id);
        })?;
        self.notify(false);
        Ok(())
    }

    pub fn sync_now(&self) -> AppResult<()> {
        if !self.running() {
            return Err(AppError::validation("Turn on sync first"));
        }
        self.with(|i| {
            i.force = true;
            i.tried.clear();
        })
    }

    /// "lan" while on, else "none" (shown in Settings › About).
    pub fn backend_name(&self) -> &'static str {
        if self.running() { "lan" } else { "none" }
    }
}
