//! What Settings shows: the status and the diagnostics text.

use super::*;

impl SyncService {
    pub fn status(&self) -> AppResult<SyncStatus> {
        let peers = self.db.read(engine::peers)?;
        let enabled = self.is_enabled();
        let fixed_port = self.fixed_port();
        let my_name = self.my_name();
        self.with(|i| {
            let now = now_ms();
            if i.pairing.as_ref().is_some_and(|(_, until)| *until <= now) {
                i.pairing = None;
            }
            // A device that is away (off, asleep, on another network) is
            // normal, not a problem: only failed tries are.
            let mut devices: Vec<SyncDevice> = peers
                .iter()
                .map(|p| {
                    let online = i.nearby.contains_key(&p.id);
                    let problem = i.problems.get(&p.id).cloned();
                    SyncDevice {
                        id: p.id.clone(),
                        name: p.alias.clone().unwrap_or_else(|| p.name.clone()),
                        own_name: p.name.clone(),
                        renamed: p.alias.is_some(),
                        platform: p.platform.clone(),
                        online,
                        paired_at: p.paired_at,
                        last_sync_at: p.last_sync_at,
                        address: p.address.clone(),
                        problem,
                        clock_off_ms: i
                            .clock_off
                            .get(&p.id)
                            .copied()
                            .filter(|d| d.abs() > CLOCK_WARN_MS),
                    }
                })
                .collect();
            // Devices here first, then the most recently synced.
            devices.sort_by(|a, b| {
                b.online
                    .cmp(&a.online)
                    .then(b.last_sync_at.cmp(&a.last_sync_at))
                    .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
            });
            let mut nearby: Vec<NearbyDevice> = i
                .nearby
                .iter()
                .filter(|(id, _)| !peers.iter().any(|p| &p.id == *id))
                .map(|(id, n)| NearbyDevice {
                    id: id.clone(),
                    name: n.name.clone(),
                    platform: n.platform.clone(),
                    pairing: n.pairing,
                })
                .collect();
            nearby.sort_by(|a, b| a.name.cmp(&b.name));
            SyncStatus {
                enabled,
                device_name: my_name,
                devices,
                nearby,
                pairing: i.pairing.as_ref().map(|(c, until)| PairingCode {
                    code: format!("{} {}", &c[..4], &c[4..]),
                    expires_at: *until,
                }),
                paired_with: i.paired_with.clone(),
                last: i.last.clone(),
                error: i.error.clone(),
                syncing: !i.busy.is_empty(),
                port: i.run.as_ref().map(|r| r.port),
                fixed_port,
                addresses: match &i.run {
                    Some(r) => local_ips()
                        .into_iter()
                        .map(|ip| format!("{ip}:{}", r.port))
                        .collect(),
                    None => Vec::new(),
                },
            }
        })
    }

    /// A plain-text report for when sync does not work, to copy into a
    /// message. Holds no keys, codes or task data.
    pub fn diagnostics(&self) -> AppResult<String> {
        let s = self.status()?;
        let mut out = vec![
            format!("NexTaskSpace {} sync report", env!("CARGO_PKG_VERSION")),
            format!("Made: {}", chrono::Utc::now().to_rfc3339()),
            format!(
                "This device: {} ({}, id {})",
                s.device_name,
                platform(),
                short(self.db.device_id())
            ),
            format!("Sync: {}", if s.enabled { "on" } else { "off" }),
            format!(
                "Listening: {}",
                s.port.map_or("no".into(), |p| format!(
                    "port {p}{}",
                    if s.fixed_port.is_some() {
                        " (fixed)"
                    } else {
                        ""
                    }
                ))
            ),
            format!(
                "Addresses: {}",
                if s.addresses.is_empty() {
                    "none".into()
                } else {
                    s.addresses.join(", ")
                }
            ),
            format!(
                "Device discovery: {}",
                if self.with(|i| i.run.as_ref().is_some_and(|r| r.mdns.is_some()))? {
                    "on"
                } else {
                    "off"
                }
            ),
            format!("Protocol: {PROTOCOL}"),
        ];
        if let Some(e) = &s.error {
            out.push(format!("Last error: {e}"));
        }
        out.push(format!("Paired devices: {}", s.devices.len()));
        let nearby = self.with(|i| i.nearby.clone())?;
        for d in &s.devices {
            out.push(format!(
                "- {} ({}, id {})",
                d.name,
                d.platform,
                short(&d.id)
            ));
            out.push(format!(
                "  seen on network: {}",
                nearby.get(&d.id).map_or("no".into(), |n| {
                    n.addrs
                        .iter()
                        .map(ToString::to_string)
                        .collect::<Vec<_>>()
                        .join(", ")
                })
            ));
            if let Some(a) = &d.address {
                out.push(format!("  typed address: {a}"));
            }
            out.push(format!(
                "  last sync: {}",
                d.last_sync_at.map_or("never".into(), |t| {
                    chrono::DateTime::from_timestamp_millis(t)
                        .map_or(t.to_string(), |d| d.to_rfc3339())
                })
            ));
            if let Some(off) = d.clock_off_ms {
                out.push(format!("  clock differs by {}s", off / 1000));
            }
            if let Some(p) = &d.problem {
                out.push(format!("  problem: {p}"));
            }
        }
        out.push(format!("Other devices on this network: {}", s.nearby.len()));
        for n in &s.nearby {
            out.push(format!(
                "- {} ({}){}",
                n.name,
                n.platform,
                if n.pairing { ", showing a code" } else { "" }
            ));
        }
        let pending: i64 = self
            .db
            .read(|c| Ok(c.query_row("SELECT COUNT(*) FROM sync_pending", [], |r| r.get(0))?))?;
        let log: i64 = self
            .db
            .read(|c| Ok(c.query_row("SELECT COUNT(*) FROM change_log", [], |r| r.get(0))?))?;
        out.push(format!("Waiting rows: {pending}; change log rows: {log}"));
        Ok(out.join("\n"))
    }
}
