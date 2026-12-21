use super::*;

fn host(pid: i32, dir: &str, lock: (u64, u64)) -> Serving {
    Serving {
        pid,
        dir: PathBuf::from(dir),
        lock,
    }
}

const LIVE: (u64, u64) = (1, 10);
const RETIRED: (u64, u64) = (1, 20);

#[test]
fn a_host_that_holds_the_live_lock_ends_only_its_folders_replaced_hosts() {
    let hosts = [
        host(1, "/home/u/.nexus/host", LIVE),
        host(2, "/home/u/.nexus/host", RETIRED),
        host(3, "/srv/other", RETIRED),
    ];
    assert_eq!(replaced(&hosts, 1, Path::new("/home/u/.nexus/host/"), LIVE), vec![2]);
}

#[test]
fn a_host_whose_own_folder_was_replaced_ends_no_one() {
    let hosts = [
        host(1, "/home/u/.nexus/host", RETIRED),
        host(2, "/home/u/.nexus/host", LIVE),
    ];
    assert_eq!(
        replaced(&hosts, 1, Path::new("/home/u/.nexus/host"), LIVE),
        Vec::<i32>::new()
    );
}

#[test]
fn the_folder_is_nexus_host_dir_else_under_home() {
    assert_eq!(
        folder(b"HOME=/home/u\0NEXUS_HOST_DIR=/srv/h\0"),
        Some(PathBuf::from("/srv/h"))
    );
    assert_eq!(
        folder(b"NEXUS_HOST_DIR=\0HOME=/home/u\0"),
        Some(PathBuf::from("/home/u/.nexus/host"))
    );
    assert_eq!(folder(b"PATH=/bin\0"), None);
}

#[test]
fn only_a_held_lock_of_a_live_process_is_another_host() {
    let folder = tempfile::tempdir().expect("folder");
    let path = folder.path().join("host.lock");
    // A probe holds a shared lock, and the file names a live process.
    std::fs::write(&path, format!("{}\n", nix::unistd::getppid())).expect("file");
    let probe = nix::fcntl::Flock::lock(
        std::fs::File::open(&path).expect("open"),
        nix::fcntl::FlockArg::LockShared,
    )
    .unwrap_or_else(|(_, e)| panic!("{e}"));
    assert!(!another_serves(&path), "a probe");
    drop(probe);

    let lock = Lock::take(&path).expect("lock");
    assert!(!another_serves(&path), "this process");
    std::fs::write(&path, format!("{}\n", nix::unistd::getppid())).expect("another host's id");
    assert!(another_serves(&path));
    drop(lock);
}
