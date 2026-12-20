//! Turning sync on and off: the port, the listener, mDNS and the threads.

use super::*;

impl SyncService {
    /// The fixed port from Settings, if one is set.
    pub fn fixed_port(&self) -> Option<u16> {
        self.db
            .read(|c| settings::get_raw(c, PORT_KEY))
            .ok()
            .flatten()
            .and_then(|v| v.as_u64())
            .and_then(|n| u16::try_from(n).ok())
            .filter(|n| *n >= 1024)
    }

    /// Sets (or clears) the fixed port, and listens on it now if sync is on.
    pub fn set_port(self: &Arc<Self>, port: Option<u16>) -> AppResult<()> {
        if let Some(why) = port.and_then(port_problem) {
            return Err(AppError::validation(why));
        }
        // A port another program holds can't be taken: the test fails and
        // nothing changes. That program is never disturbed.
        if let Some(p) = port
            && self.with(|i| i.run.as_ref().map(|r| r.port))? != Some(p)
            && let Err(e) = TcpListener::bind(("0.0.0.0", p))
        {
            return Err(AppError::validation(bind_problem(p, &e)));
        }
        self.db.sync_write(|tx, now| {
            settings::set_raw(tx, PORT_KEY, &port.map_or(Value::Null, Value::from), now)
        })?;
        let current = self.with(|i| i.run.as_ref().map(|r| r.port))?;
        if current.is_some() && (port.is_none() || current != port) {
            self.stop();
            // The old listener lets go of its port within a moment.
            std::thread::sleep(Duration::from_millis(400));
            self.start()?;
        }
        self.notify(false);
        Ok(())
    }

    /// At app start.
    pub fn start_if_enabled(self: &Arc<Self>) {
        if self.is_enabled()
            && let Err(e) = self.start()
        {
            log::warn!("sync: could not start: {e}");
            let _ = self.with(|i| i.error = Some(e.to_string()));
        }
    }

    pub fn set_enabled(self: &Arc<Self>, on: bool) -> AppResult<()> {
        self.db
            .sync_write(|tx, now| settings::set_raw(tx, ENABLED_KEY, &Value::from(on), now))?;
        if on {
            self.start()?;
        } else {
            self.stop();
        }
        self.notify(false);
        Ok(())
    }

    pub(super) fn start(self: &Arc<Self>) -> AppResult<()> {
        if self.running() {
            return Ok(());
        }
        let device = self.db.device_id().to_string();
        self.db
            .sync_write(|tx, _| engine::ensure_baseline(tx, &device))?;
        let fixed = self.fixed_port();
        let listener =
            TcpListener::bind(("0.0.0.0", fixed.unwrap_or(0))).map_err(|e| match fixed {
                Some(p) => AppError::validation(format!(
                    "Sync could not start. {} Change it in Settings › Sync › Connection.",
                    bind_problem(p, &e)
                )),
                None => e.into(),
            })?;
        listener.set_nonblocking(true)?;
        let port = listener.local_addr()?.port();
        let stop = Arc::new(AtomicBool::new(false));

        let mdns = match ServiceDaemon::new() {
            Ok(d) => Some(d),
            Err(e) => {
                log::warn!("sync: device discovery is off: {e}");
                None
            }
        };
        if let Some(d) = &mdns {
            if let Err(e) = self.announce(d, port, false) {
                log::warn!("sync: could not announce this device: {e}");
            }
            match d.browse(SERVICE_TYPE) {
                Ok(rx) => {
                    let me = Arc::clone(self);
                    let stop = Arc::clone(&stop);
                    spawn("sync-discovery", move || me.discover(&rx, &stop));
                }
                Err(e) => log::warn!("sync: could not look for devices: {e}"),
            }
        }
        self.with(|i| {
            i.run = Some(Running {
                stop: Arc::clone(&stop),
                port,
                mdns,
            });
            i.error = None;
        })?;

        let me = Arc::clone(self);
        let s = Arc::clone(&stop);
        spawn("sync-listen", move || me.listen(&listener, &s));
        let me = Arc::clone(self);
        spawn("sync-schedule", move || me.schedule(&stop));
        log::info!("sync: on, port {port}");
        Ok(())
    }

    pub(super) fn stop(&self) {
        let run = self
            .with(|i| {
                i.nearby.clear();
                i.pairing = None;
                i.run.take()
            })
            .ok()
            .flatten();
        if let Some(r) = run {
            r.stop.store(true, Ordering::SeqCst);
            if let Some(d) = r.mdns {
                let _ = d.shutdown();
            }
            log::info!("sync: off");
        }
    }

    pub(super) fn announce(
        &self,
        daemon: &ServiceDaemon,
        port: u16,
        pairing: bool,
    ) -> AppResult<()> {
        let id = self.db.device_id().to_string();
        let host = format!("nts-{}.local.", id.chars().take(8).collect::<String>());
        let props: Vec<(&str, String)> = vec![
            ("id", id.clone()),
            ("name", self.my_name()),
            ("os", platform()),
            ("pair", if pairing { "1".into() } else { "0".into() }),
            ("v", PROTOCOL.to_string()),
        ];
        let info = ServiceInfo::new(SERVICE_TYPE, &id, &host, "", port, &props[..])
            .map_err(|e| AppError::Internal(e.to_string()))?
            .enable_addr_auto();
        daemon
            .register(info)
            .map_err(|e| AppError::Internal(e.to_string()))
    }

    pub(super) fn reannounce(&self, pairing: bool) {
        let target = self.with(|i| {
            i.run
                .as_ref()
                .and_then(|r| r.mdns.as_ref().map(|d| (d.clone(), r.port)))
        });
        if let Ok(Some((d, port))) = target
            && let Err(e) = self.announce(&d, port, pairing)
        {
            log::warn!("sync: could not announce this device: {e}");
        }
    }
}
