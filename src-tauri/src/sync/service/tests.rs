#![allow(clippy::unwrap_used)]
use super::*;

#[test]
fn addresses_need_a_port_and_a_local_network() {
    assert_eq!(
        parse_address(" 192.168.1.20:23645 ").unwrap(),
        vec!["192.168.1.20:23645".parse::<SocketAddr>().unwrap()]
    );
    assert!(parse_address("192.168.1.20").is_err());
    assert!(parse_address("192.168.1.20:0").is_err());
    assert!(parse_address(":23645").is_err());
    // Internet addresses are refused: sync stays inside the network.
    assert!(parse_address("8.8.8.8:23645").is_err());
}

#[test]
fn problems_read_as_something_to_do() {
    let refused = AppError::Io(std::io::Error::from(std::io::ErrorKind::ConnectionRefused));
    assert!(plain_problem(Stage::Connect, &refused).contains("NexTaskSpace is open"));
    let timeout = AppError::Io(std::io::Error::from(std::io::ErrorKind::TimedOut));
    assert!(plain_problem(Stage::Connect, &timeout).contains("firewall"));
    assert!(plain_problem(Stage::Secure, &AppError::Internal("x".into())).contains("pair again"));
}

#[test]
fn fixed_ports_stay_clear_of_the_system_and_common_programs() {
    assert_eq!(port_problem(SUGGESTED_PORT), None);
    assert_eq!(port_problem(20000), None);
    // System ports, and the ranges Windows and Linux hand out.
    for p in [80, 1023, 32768, 49152, 50000, 65535] {
        assert!(port_problem(p).unwrap().contains("1024 to 32767"), "{p}");
    }
    assert!(port_problem(3389).unwrap().contains("Remote Desktop"));
    assert!(port_problem(5353).unwrap().contains("mDNS"));
}

#[test]
fn virtual_adapters_are_not_offered_as_addresses() {
    for n in [
        "vEthernet (WSL)",
        "vEthernet (Default Switch)",
        "VirtualBox Host-Only Network",
        "docker0",
        "virbr0",
        "veth3a1f",
        "br-9c2d",
    ] {
        assert!(is_virtual_adapter(n), "{n}");
    }
    for n in [
        "Wi-Fi",
        "Ethernet",
        "Ethernet 2",
        "wlp2s0",
        "enp3s0",
        "eth0",
        "wlan0",
    ] {
        assert!(!is_virtual_adapter(n), "{n}");
    }
    let mut ips: Vec<IpAddr> = ["172.30.112.1", "10.0.0.4", "192.168.1.9"]
        .iter()
        .map(|s| s.parse().unwrap())
        .collect();
    ips.sort_by_key(|ip| (address_rank(ip), *ip));
    assert_eq!(ips[0].to_string(), "192.168.1.9");
}

#[test]
fn only_a_few_connections_are_answered_at_once() {
    let active = Arc::new(AtomicUsize::new(0));
    let slots: Vec<Slot> = (0..MAX_ANSWERS)
        .map(|_| Slot::take(&active).unwrap())
        .collect();
    assert!(Slot::take(&active).is_none(), "the next one is turned away");
    assert_eq!(active.load(Ordering::SeqCst), MAX_ANSWERS);
    drop(slots);
    assert_eq!(active.load(Ordering::SeqCst), 0);
    assert!(Slot::take(&active).is_some(), "places free up");
}

#[test]
fn a_pairing_code_takes_a_few_wrong_tries_one_at_a_time() {
    let mut t = Tries::default();
    assert!(t.begin());
    assert!(!t.begin(), "one device at a time");
    // Wrong tries up to the limit use the code up, and not before.
    for n in 1..=MAX_PAIR_TRIES {
        assert_eq!(t.miss(), n == MAX_PAIR_TRIES);
        if n < MAX_PAIR_TRIES {
            assert!(t.begin(), "the code still works after {n} wrong tries");
        }
    }
    // A success frees the place for the next try.
    let mut t = Tries::default();
    assert!(t.begin());
    t.done();
    assert!(t.begin());
}

#[test]
fn a_sync_blob_can_be_as_large_as_an_attachment() {
    assert_eq!(
        super::session::MAX_BLOB,
        crate::commands::files::MAX_ATTACHMENT_BYTES
    );
}

#[test]
fn names_are_trimmed_and_kept_short() {
    assert_eq!(
        clean_name("  Fedora laptop \n"),
        Some("Fedora laptop".into())
    );
    assert_eq!(clean_name("   "), None);
    assert_eq!(clean_name(&"x".repeat(90)).unwrap().len(), MAX_NAME);
}

/// A sync service over a fresh database, with sync off: nothing listens.
fn offline_service() -> (Arc<SyncService>, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let db = Arc::new(Db::open_in_memory().unwrap());
    let blobs: Arc<dyn BlobStore> =
        Arc::new(crate::blob::LocalFsBlobStore::new(dir.path().join("blobs")).unwrap());
    (SyncService::new(db, blobs, dir.path().to_path_buf()), dir)
}

#[test]
fn this_device_can_be_renamed_and_reset() {
    let (svc, _dir) = offline_service();
    assert_eq!(svc.my_name(), device_name());
    svc.set_device_name(Some("  Studio PC  ")).unwrap();
    assert_eq!(svc.my_name(), "Studio PC");
    assert!(svc.set_device_name(Some("   ")).is_err());
    assert_eq!(
        svc.my_name(),
        "Studio PC",
        "a failed rename changes nothing"
    );
    svc.set_device_name(None).unwrap();
    assert_eq!(svc.my_name(), device_name());
}

#[test]
fn renaming_an_unknown_device_is_refused() {
    let (svc, _dir) = offline_service();
    assert!(matches!(
        svc.rename_device("no-such-device", Some("Laptop")),
        Err(AppError::NotFound(_))
    ));
    assert!(svc.rename_device("no-such-device", Some(" ")).is_err());
}

#[test]
fn a_bad_fixed_port_is_refused_and_none_clears_it() {
    let (svc, _dir) = offline_service();
    assert_eq!(svc.fixed_port(), None);
    assert!(svc.set_port(Some(80)).is_err());
    assert!(svc.set_port(Some(3389)).is_err());
    assert_eq!(svc.fixed_port(), None);
    svc.set_port(None).unwrap();
    assert_eq!(svc.fixed_port(), None);
}

#[test]
fn sync_off_reports_no_backend_and_a_readable_report() {
    let (svc, _dir) = offline_service();
    svc.set_enabled(false).unwrap();
    assert_eq!(svc.backend_name(), "none");
    assert!(!svc.is_enabled());
    let report = svc.diagnostics().unwrap();
    assert!(report.contains("Sync: off"), "{report}");
    assert!(report.contains(&svc.my_name()), "{report}");
    // Joining needs sync on first.
    assert!(
        svc.join_address("192.168.1.20:23645", "1234-5678", JoinMode::Merge)
            .is_err()
    );
}

#[test]
fn clock_offsets_are_kept_per_device_and_cleared() {
    let (svc, _dir) = offline_service();
    svc.saw_clock("peer-a", Some(90_000));
    svc.saw_clock("peer-b", Some(-5_000));
    assert_eq!(
        svc.with(|i| i.clock_off.get("peer-a").copied()).unwrap(),
        Some(90_000)
    );
    svc.saw_clock("peer-a", None);
    assert_eq!(svc.with(|i| i.clock_off.len()).unwrap(), 1);
}
