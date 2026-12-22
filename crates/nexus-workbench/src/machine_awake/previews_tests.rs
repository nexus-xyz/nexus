use super::*;

const TCP: &str = "  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode
   0: 00000000:1435 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 111 1 0000000000000000 100 0 0 10 0
   1: 0100007F:1435 0100007F:D2F0 01 00000000:00000000 00:00000000 00000000  1000        0 112 1 0000000000000000 20 4 30 10 -1
   2: 00000000:0BB8 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 211 1 0000000000000000 100 0 0 10 0
   3: 00000000:1F90 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 999 1 0000000000000000 100 0 0 10 0
   4: 0100007F:1F90 0100007F:D2F1 01 00000000:00000000 00:00000000 00000000  1000        0 998 1 0000000000000000 20 4 30 10 -1
";

#[test]
fn reads_the_ports_their_state_and_inodes() {
    let rows = rows(TCP);
    assert_eq!(rows.len(), 5);
    assert_eq!(
        rows[0],
        Row {
            port: 5173,
            listens: true,
            open: false,
            inode: 111
        }
    );
    assert!(rows[1].open && rows[1].port == 5173);
    assert_eq!(rows[2].port, 3000);
}

#[test]
fn reads_the_session_past_a_name_with_spaces_and_parentheses() {
    assert_eq!(
        session_of("4321 (node (vite) x) S 4300 4300 4200 34816 4321 4194560"),
        Some(4200)
    );
    assert_eq!(session_of("garbage"), None);
}

/// A fake `/proc`: process `pid` in session `session`, with the socket inodes `inodes`.
fn process(proc: &Path, pid: u32, session: u32, inodes: &[u64]) {
    let dir = proc.join(pid.to_string());
    std::fs::create_dir_all(dir.join("fd")).expect("fd");
    std::fs::write(
        dir.join("stat"),
        format!("{pid} (node) S 1 {session} {session} 0 -1 4194560"),
    )
    .expect("stat");
    for (fd, inode) in inodes.iter().enumerate() {
        std::os::unix::fs::symlink(format!("socket:[{inode}]"), dir.join("fd").join(fd.to_string())).expect("link");
    }
}

#[test]
fn only_a_listening_port_of_the_commands_session_with_a_connection_counts() {
    let dir = tempfile::tempdir().expect("temp dir");
    let proc = dir.path();
    std::fs::create_dir_all(proc.join("net")).expect("net");
    std::fs::write(proc.join("net/tcp"), TCP).expect("tcp");
    // The command's server (session 100) listens on 5173, which has a connection, and on 3000, which has none.
    process(proc, 100, 100, &[]);
    process(proc, 101, 100, &[111, 211]);
    // Another program listens on 8080 with a connection: it is not the command's.
    process(proc, 200, 200, &[999]);
    let ports = connected_ports(proc, &[100].into_iter().collect());
    assert_eq!(ports, [(100, vec![5173])].into_iter().collect());
    assert!(connected_ports(proc, &[300].into_iter().collect()).is_empty());
}

#[test]
fn a_previewed_server_stays_previewed_a_while_after_its_last_connection() {
    let dir = tempfile::tempdir().expect("temp dir");
    let proc = dir.path();
    std::fs::create_dir_all(proc.join("net")).expect("net");
    std::fs::write(proc.join("net/tcp"), TCP).expect("tcp");
    process(proc, 100, 100, &[111]);
    let previews = Previews::reading(proc);
    let servers = [Serving {
        thread: "s1".into(),
        title: "npm run dev".into(),
        pid: 100,
        started_at: Some(5),
    }];
    let claims = previews.claims(&servers);
    assert_eq!(claims.len(), 1);
    assert_eq!(
        (
            &claims[0].thread,
            claims[0].work,
            claims[0].title.as_str(),
            claims[0].since
        ),
        (&"s1".to_string(), Work::Preview, "npm run dev on port 5173", Some(5))
    );
    // The page closed its connection: the preview still counts for a while.
    let closed: String = TCP
        .lines()
        .filter(|line| !line.contains(" 01 "))
        .collect::<Vec<_>>()
        .join("\n");
    std::fs::write(proc.join("net/tcp"), closed).expect("tcp");
    assert_eq!(previews.claims(&servers).len(), 1);
    // A server nobody connected to is not previewed.
    let other = [Serving {
        pid: 200,
        ..servers[0].clone()
    }];
    assert!(previews.claims(&other).is_empty());
}
