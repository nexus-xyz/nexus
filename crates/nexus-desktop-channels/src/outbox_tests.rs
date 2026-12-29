use super::*;
use nexus_board_client::Place;

fn target(path: &str, root: Option<&str>) -> Destination {
    Destination {
        path: Some(path.into()),
        root: root.map(String::from),
    }
}

fn file() -> Attachment {
    Attachment {
        id: "attachment-17".into(),
        name: "notes.txt".into(),
        content_type: "text/plain".into(),
        size: 123,
    }
}

#[test]
fn retry_keeps_the_original_reply_files_and_key_and_cannot_run_twice() {
    let thread = target("team", Some("42"));
    let mut outbox = Outbox::default();
    let first = Outgoing::new(
        &thread,
        "me",
        "@nexus please read".into(),
        vec![file()],
        Some(ThreadAgent::Codex),
    );
    let request = first.request();
    let id = first.message.id.clone();
    assert_eq!(request.place, Place::Reply("42".into()));
    assert_eq!(request.attachments, ["attachment-17"]);
    assert_eq!(request.id.as_ref(), Some(&id));
    assert_eq!(request.labels[CLIENT_ID], id);
    outbox.push(thread.clone(), first);
    assert!(outbox.retry(&thread, &id).is_none());
    outbox.fail(&thread, &id, "Offline");
    let other = target("team", Some("43"));
    assert!(outbox.at(&other).is_empty());
    assert!(outbox.retry(&other, &id).is_none());
    let retry = outbox.retry(&thread, &id).expect("failed post");
    assert_eq!(retry.plan, Some(ThreadAgent::Codex));
    assert_eq!(retry.request(), request);
    assert!(outbox.retry(&thread, &id).is_none());
    assert!(outbox.remove(&thread, &id));
    assert!(outbox.at(&thread).is_empty());
}

#[test]
fn an_early_echo_confirms_only_its_own_send_even_when_board_rewrites_mentions() {
    let channel = target("team", None);
    let mut outbox = Outbox::default();
    let first = Outgoing::new(&channel, "me", "Hi @ada".into(), vec![], None);
    let second = Outgoing::new(&channel, "me", "Hi @ada".into(), vec![], None);
    let keep = first.message.id.clone();
    let accepted = second.message.id.clone();
    let mut saved = second.message.clone();
    saved.id = "416".into();
    saved.text = "Hi @[nexus:user:ada]".into();
    saved.labels = second.request().labels;
    outbox.push(channel.clone(), first);
    outbox.push(channel.clone(), second);
    outbox.acknowledge(&channel, std::iter::empty());
    assert_eq!(outbox.at(&channel).len(), 2);
    for mismatch in ["author", "channel", "thread", "label"] {
        let mut other = saved.clone();
        match mismatch {
            "author" => other.by.actor = "someone else".into(),
            "channel" => other.channel = "another".into(),
            "thread" => other.re = Some("42".into()),
            _ => other.labels.clear(),
        }
        outbox.acknowledge(&channel, std::iter::once(&other));
        assert_eq!(outbox.at(&channel).len(), 2);
    }
    outbox.acknowledge(&channel, std::iter::once(&saved));
    outbox.fail(&channel, &accepted, "Lost response");
    assert!(!outbox.remove(&channel, &accepted));
    assert_eq!(outbox.at(&channel).len(), 1);
    assert_eq!(outbox.at(&channel)[0].message.id, keep);
    assert!(outbox.at(&channel)[0].delivery == Delivery::Sending);
}

#[test]
fn a_late_echo_clears_a_failed_file_only_dm_without_touching_another_draft() {
    let dm = target("dm/room", None);
    let mut outbox = Outbox::default();
    let post = Outgoing::new(&dm, "me", String::new(), vec![file()], None);
    let mut saved = post.message.clone();
    saved.labels = post.request().labels;
    let id = post.message.id.clone();
    outbox.push(dm.clone(), post);
    outbox.fail(&dm, &id, "Offline");
    assert_eq!(outbox.at(&dm)[0].message.attachments, [file()]);
    let next = Outgoing::new(&dm, "me", "Next".into(), vec![], None);
    outbox.push(dm.clone(), next);
    outbox.acknowledge(&dm, std::iter::once(&saved));
    assert_eq!(outbox.at(&dm).len(), 1);
    assert_eq!(outbox.at(&dm)[0].message.text, "Next");
    assert!(outbox.retry(&dm, &id).is_none());
}
