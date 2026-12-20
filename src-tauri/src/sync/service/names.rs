//! This device's name and the names of paired devices.

use super::*;

impl SyncService {
    /// This computer's name as other devices see it: the one set in
    /// Settings, else the system's computer name.
    pub fn my_name(&self) -> String {
        self.db
            .read(|c| settings::get_raw(c, NAME_KEY))
            .ok()
            .flatten()
            .and_then(|v| v.as_str().and_then(clean_name))
            .unwrap_or_else(device_name)
    }

    /// Renames this computer (None: back to the system's name). Other
    /// devices pick the new name up at their next sync.
    pub fn set_device_name(&self, name: Option<&str>) -> AppResult<()> {
        let name = match name {
            Some(n) => Some(clean_name(n).ok_or_else(|| AppError::validation("Type a name"))?),
            None => None,
        };
        self.db.sync_write(|tx, now| {
            settings::set_raw(tx, NAME_KEY, &name.map_or(Value::Null, Value::from), now)
        })?;
        let pairing = self.with(|i| i.pairing.is_some())?;
        self.reannounce(pairing);
        self.with(|i| i.force = true)?;
        self.notify(false);
        Ok(())
    }

    /// Gives a paired device a name shown on this computer only (None: use
    /// the name it gives itself).
    pub fn rename_device(&self, device_id: &str, name: Option<&str>) -> AppResult<()> {
        let alias = match name {
            Some(n) => Some(clean_name(n).ok_or_else(|| AppError::validation("Type a name"))?),
            None => None,
        };
        if self.db.read(|c| engine::peer(c, device_id))?.is_none() {
            return Err(AppError::NotFound("device".into()));
        }
        self.db
            .sync_write(|tx, _| engine::set_alias(tx, device_id, alias.as_deref()))?;
        self.notify(false);
        Ok(())
    }

    /// Keeps the name a paired device gives itself up to date.
    pub(super) fn saw_name(&self, peer: &Peer, name: &str) {
        if !name.is_empty() && name != peer.name {
            let r = self
                .db
                .sync_write(|tx, _| engine::set_peer_name(tx, &peer.id, name));
            if let Err(e) = r {
                log::warn!("sync: could not update the name of {}: {e}", peer.name);
            }
        }
    }
}
