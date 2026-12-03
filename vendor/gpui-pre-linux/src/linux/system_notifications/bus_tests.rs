//! Nexus: Exercise connection reuse and signal routing on an isolated D-Bus daemon.

use std::{
    collections::{HashMap, HashSet},
    fs,
    io::{self, BufRead, BufReader},
    process::{Child, Command as ProcessCommand, Stdio},
    time::Duration,
};

use ashpd::zbus::{self, Connection, connection::Builder, fdo::DBusProxy, zvariant::OwnedValue};
use futures::{Stream, StreamExt as _, channel::mpsc};
use gpui::{SystemNotification, SystemNotificationAction, SystemNotificationResponse};

use super::bus::{Command, NotificationBus, PATH, SERVICE};

const TEST_TIMEOUT: Duration = Duration::from_secs(10);

struct Daemon(Child);

impl Daemon {
    fn start() -> Option<(Self, String)> {
        let child = ProcessCommand::new("dbus-daemon")
            .args(["--session", "--print-address", "--nofork"])
            .stdout(Stdio::piped())
            .spawn();
        let mut daemon = match child {
            Ok(child) => Self(child),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                eprintln!("Skipping private D-Bus test: dbus-daemon is not on PATH");
                return None;
            }
            Err(error) => panic!("failed to start private dbus-daemon: {error}"),
        };
        let mut address = String::new();
        BufReader::new(daemon.0.stdout.take().unwrap())
            .read_line(&mut address)
            .unwrap();
        assert!(!address.trim().is_empty(), "dbus-daemon did not print its address");
        Some((daemon, address.trim().to_owned()))
    }
}

impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Call {
    Notify { replaces_id: u32, id: u32 },
    Close(u32),
}

struct Notifications {
    next_id: u32,
    calls: mpsc::UnboundedSender<Call>,
}

#[zbus::interface(name = "org.freedesktop.Notifications", crate = "ashpd::zbus")]
impl Notifications {
    fn notify(
        &mut self,
        app_name: &str,
        replaces_id: u32,
        icon: &str,
        summary: &str,
        body: &str,
        actions: Vec<&str>,
        hints: HashMap<String, OwnedValue>,
        expire_timeout: i32,
    ) -> u32 {
        assert_eq!(app_name, "Test App");
        assert_eq!(icon, "");
        assert_eq!(summary, "Title");
        assert_eq!(body, "Body");
        assert_eq!(actions, ["default", "default", "gpui-action-0", "Open"]);
        assert!(hints.is_empty());
        assert_eq!(expire_timeout, -1);
        let id = self.next_id;
        self.next_id += 1;
        self.calls.unbounded_send(Call::Notify { replaces_id, id }).unwrap();
        id
    }

    fn close_notification(&self, id: u32) {
        self.calls.unbounded_send(Call::Close(id)).unwrap();
    }
}

fn show(commands: &mpsc::UnboundedSender<Command>, tag: impl Into<gpui::SharedString>) {
    commands
        .unbounded_send(Command::Show {
            app_name: Some("Test App".into()),
            notification: SystemNotification {
                tag: tag.into(),
                title: "Title".into(),
                body: "Body".into(),
                actions: vec![SystemNotificationAction {
                    id: "open".into(),
                    label: "Open".into(),
                }],
            },
        })
        .unwrap();
}

async fn action(server: &Connection, id: u32, action_id: &str) {
    server
        .emit_signal(None::<&str>, PATH, SERVICE, "ActionInvoked", &(id, action_id))
        .await
        .unwrap();
}

async fn next<S: Stream + Unpin>(stream: &mut S) -> S::Item {
    smol::future::race(
        async { stream.next().await.expect("test channel or stream closed") },
        async {
            smol::Timer::after(TEST_TIMEOUT).await;
            panic!("timed out waiting for a notification bus event");
        },
    )
    .await
}

async fn names(dbus: &DBusProxy<'_>) -> HashSet<String> {
    dbus.list_names()
        .await
        .unwrap()
        .into_iter()
        .filter(|name| name.as_str().starts_with(':'))
        .map(|name| name.as_str().to_owned())
        .collect()
}

fn thread_count() -> usize {
    let mut count = 0;
    for task in fs::read_dir("/proc/self/task").unwrap() {
        let name = fs::read_to_string(task.unwrap().path().join("comm")).unwrap();
        assert!(
            !name.starts_with("system-notifica"),
            "found per-notification thread {name}"
        );
        count += 1;
    }
    count
}

#[test]
fn private_bus_reuses_connection_and_routes_signals() {
    let Some((_daemon, address)) = Daemon::start() else {
        return;
    };
    smol::block_on(smol::future::race(exercise_bus(address), async {
        smol::Timer::after(TEST_TIMEOUT).await;
        panic!("private notification bus test timed out");
    }));
}

async fn exercise_bus(address: String) {
    let (calls, mut recorded) = mpsc::unbounded();
    let server = Builder::address(address.as_str())
        .unwrap()
        .name(SERVICE)
        .unwrap()
        .serve_at(PATH, Notifications { next_id: 1, calls })
        .unwrap()
        .build()
        .await
        .unwrap();
    let observer = Builder::address(address.as_str()).unwrap().build().await.unwrap();
    let dbus = DBusProxy::new(&observer).await.unwrap();
    let before = names(&dbus).await;
    let (commands, receiver) = mpsc::unbounded();
    let (responses, mut received) = mpsc::unbounded();
    let executor = smol::LocalExecutor::new();
    let bus = executor.spawn(NotificationBus::run(
        move || Builder::address(address.as_str()),
        receiver,
        responses,
    ));
    executor
        .run(async {
            assert_eq!(names(&dbus).await, before, "the bus connects lazily");
            show(&commands, "first");
            assert_eq!(next(&mut recorded).await, Call::Notify { replaces_id: 0, id: 1 });
            let initial_threads = thread_count();

            for id in 2..=50 {
                show(&commands, format!("tag-{id}"));
                assert_eq!(next(&mut recorded).await, Call::Notify { replaces_id: 0, id });
            }
            let after = names(&dbus).await;
            assert!(before.is_subset(&after));
            let added: Vec<_> = after.difference(&before).collect();
            assert_eq!(added.len(), 1, "extra unique names: {added:?}");
            assert_eq!(thread_count(), initial_threads);

            commands.unbounded_send(Command::Dismiss("tag-50".into())).unwrap();
            assert_eq!(next(&mut recorded).await, Call::Close(50));

            show(&commands, "first");
            assert_eq!(next(&mut recorded).await, Call::Notify { replaces_id: 1, id: 51 });
            action(&server, 1, "default").await;
            action(&server, 51, "gpui-action-0").await;
            assert_eq!(
                next(&mut received).await,
                SystemNotificationResponse {
                    tag: "first".into(),
                    action_id: Some("open".into()),
                }
            );

            server
                .emit_signal(None::<&str>, PATH, SERVICE, "NotificationClosed", &(2_u32, 2_u32))
                .await
                .unwrap();
            action(&server, 2, "default").await;
            action(&server, 51, "default").await;
            action(&server, 3, "default").await;
            assert_eq!(
                next(&mut received).await,
                SystemNotificationResponse {
                    tag: "tag-3".into(),
                    action_id: None,
                }
            );

            assert!(server.release_name(SERVICE).await.unwrap());
            server.request_name(SERVICE).await.unwrap();
            show(&commands, "fresh");
            assert_eq!(next(&mut recorded).await, Call::Notify { replaces_id: 0, id: 52 });
            action(&server, 4, "default").await;
            action(&server, 52, "default").await;
            assert_eq!(
                next(&mut received).await,
                SystemNotificationResponse {
                    tag: "fresh".into(),
                    action_id: None,
                }
            );

            let mut owner_changes = dbus
                .receive_name_owner_changed_with_args(&[(0, added[0])])
                .await
                .unwrap();
            drop(commands);
            bus.await;
            let change = next(&mut owner_changes).await;
            assert!(change.args().unwrap().new_owner().is_none());
            assert_eq!(names(&dbus).await, before);
        })
        .await;
}
