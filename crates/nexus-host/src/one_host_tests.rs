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
    assert_eq!(replaced(&hosts, 1, Path::new("/home/u/.nexus/host"), LIVE), vec![2]);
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
fn the_folder_is_nexus_host_dir_else_under_home_and_a_relative_one_starts_at_pwd() {
    let now = Path::new("/var/retired/home/u");
    assert_eq!(
        folder(b"HOME=/home/u\0NEXUS_HOST_DIR=/srv/h\0", now),
        Some(PathBuf::from("/srv/h"))
    );
    assert_eq!(
        folder(b"NEXUS_HOST_DIR=\0HOME=/home/u\0", now),
        Some(PathBuf::from("/home/u/.nexus/host"))
    );
    // The folder it started in, though its working folder was renamed since.
    assert_eq!(
        folder(b"NEXUS_HOST_DIR=h\0PWD=/home/u\0", now),
        Some(PathBuf::from("/home/u/h"))
    );
    assert_eq!(folder(b"NEXUS_HOST_DIR=h\0", now), Some(now.join("h")));
    assert_eq!(folder(b"PATH=/bin\0", now), None);
}

#[test]
fn a_relative_folder_or_a_link_resolves_to_the_folder_itself() {
    let root = tempfile::tempdir().expect("root");
    let (a, b) = (root.path().join("a"), root.path().join("b"));
    for dir in [&a, &b] {
        std::fs::create_dir_all(dir.join("host")).expect("folder");
    }
    std::os::unix::fs::symlink(a.join("host"), root.path().join("link")).expect("link");
    let a_host = resolved(Path::new("/"), &a.join("host"));
    assert_ne!(resolved(&a, Path::new("host")), resolved(&b, Path::new("host")));
    assert_eq!(resolved(&a, Path::new("host")), a_host);
    assert_eq!(resolved(root.path(), Path::new("link")), a_host);
}

#[test]
fn only_an_exclusive_lock_of_another_live_process_is_a_holder() {
    let folder = tempfile::tempdir().expect("folder");
    let path = folder.path().join("host.lock");
    let other = nix::unistd::getppid().as_raw();
    // A probe holds a shared lock, and the file names a live process.
    std::fs::write(&path, format!("{other}\n")).expect("file");
    let probe = File::open(&path).expect("open");
    probe.lock_shared().expect("shared lock");
    assert_eq!(holder(&path), None, "a probe");
    drop(probe);

    let lock = crate::files::Lock::take(&path).expect("lock");
    assert_eq!(holder(&path), None, "this process");
    std::fs::write(&path, format!("{other}\n")).expect("another host's id");
    let meta = std::fs::metadata(&path).expect("metadata");
    assert_eq!(holder(&path), Some((other, (meta.dev(), meta.ino()))));
    drop(lock);
}
