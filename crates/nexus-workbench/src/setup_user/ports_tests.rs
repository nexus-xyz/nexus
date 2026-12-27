use std::cell::Cell;
use std::net::{TcpListener, TcpStream};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::time::Duration;

use super::super::{end_all, end_once_and_open, sudo};
use super::open;

/// Says in the clone's `$FILE` whether the script talks to a server of its own, 100 times, and which of others' ports it
/// reaches: on both loopback addresses and on the machine's own.
const LOOK: &str = r#"#!/bin/sh
cd web && python3 - <<'P' > $FILE
import socket
def reaches(host, port):
    try:
        socket.create_connection((host, port), 1).close()
        return True
    except OSError:
        return False
own = socket.create_server(("127.0.0.1", 0))
good = 0
for _ in range(100):
    here = socket.create_connection(own.getsockname(), 2)
    there, _ = own.accept()
    here.sendall(b"x")
    good += there.recv(1) == b"x"
    there.close()
    here.close()
route = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
route.connect(("192.0.2.1", 9))
print("own", good)
print("others", reaches("127.0.0.1", $V4), reaches(route.getsockname()[0], $V4), reaches("::1", $V6))
P
"#;

/// Whether the agent worked beside a run of [`LOOK`], and what that said.
fn look(repo: &Path, home: &Path, path: &str, file: &str) -> (bool, String) {
    let door = |at: &str| TcpListener::bind(at).unwrap_or_else(|e| panic!("{at}: {e}"));
    let (v4, v6) = (door("0.0.0.0:0"), door("[::1]:0"));
    let at = |door: &TcpListener| door.local_addr().unwrap_or_else(|e| panic!("{e}"));
    let script = LOOK
        .replace("$FILE", file)
        .replace("$V4", &at(&v4).port().to_string())
        .replace("$V6", &at(&v6).port().to_string());
    let setup = repo.join(crate::clone::SAVED_SETUP);
    std::fs::write(&setup, script).unwrap_or_else(|e| panic!("{e}"));
    std::fs::set_permissions(&setup, std::fs::Permissions::from_mode(0o755)).unwrap_or_else(|e| panic!("{e}"));
    let worked = Cell::new(false);
    let agent = || {
        // The host's own user reaches what it did before.
        TcpStream::connect_timeout(&([127, 0, 0, 1], at(&v4).port()).into(), Duration::from_secs(2))
            .unwrap_or_else(|e| panic!("the host cannot reach its own port: {e}"));
        worked.set(true);
    };
    let (ran, _) = crate::clone::run_project_setup_early(repo, home, path, Duration::from_secs(30), &agent, end_all);
    ran.unwrap_or_else(|e| panic!("{e}"));
    let said = std::fs::read_to_string(repo.join(file)).unwrap_or_default();
    (worked.get(), said)
}

fn iptables(args: &str) {
    let args: Vec<_> = std::iter::once("iptables")
        .chain(args.split(' '))
        .map(AsRef::as_ref)
        .collect();
    sudo(&args).unwrap_or_else(|e| panic!("{e}"));
}

/// Part of the one test that runs as the setup's user (`setup_user.rs`): two at once would end each other's processes.
pub(in crate::setup_user) fn the_script_reaches_only_its_own_ports_while_an_agent_works(
    repo: &Path,
    home: &Path,
    path: &str,
) {
    assert_eq!(
        look(repo, home, path, "beside.txt"),
        (true, "own 100\nothers False False False\n".into())
    );

    // A machine that cannot set the rules: something else holds the name. The agent waits, no rule stays, and the script
    // runs as it always did.
    iptables("-N NEXUS_SETUP");
    iptables("-A INPUT -j NEXUS_SETUP");
    let waits = look(repo, home, path, "before.txt");
    iptables("-D INPUT -j NEXUS_SETUP");
    open();
    assert_eq!(waits, (false, "own 100\nothers True True True\n".into()));

    // One of its processes lives on after the run: the rules stay until it is gone.
    let script = "#!/bin/sh\nsetsid sleep 38 >/dev/null 2>&1 &\n";
    std::fs::write(repo.join(crate::clone::SAVED_SETUP), script).unwrap_or_else(|e| panic!("{e}"));
    let limit = Duration::from_secs(30);
    let end = || Err("one is still running".into());
    let (ran, _) = crate::clone::run_project_setup_early(repo, home, path, limit, &|| {}, end);
    assert!(ran.is_err_and(|why| why.contains("one is still running")));
    let closed = || sudo(&["iptables", "-S", "NEXUS_SETUP"].map(AsRef::as_ref)).is_ok();
    assert!(closed(), "no rule is left while a process lives");
    let since = std::time::Instant::now();
    while !end_once_and_open() {
        assert!(since.elapsed() < limit, "it lives on");
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(!closed(), "a rule is left");
}
