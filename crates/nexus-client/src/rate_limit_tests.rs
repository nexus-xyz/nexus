use super::*;

fn headers(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    pairs
        .iter()
        .map(|(name, value)| (name.to_string(), value.to_string()))
        .collect()
}

#[test]
fn a_429_holds_for_its_retry_after() {
    let refused = headers(&[
        ("Retry-After", "7"),
        ("RateLimit-Reset", "9"),
        ("RateLimit-Remaining", "0"),
    ]);
    assert_eq!(hold_for(429, &refused), Some(Duration::from_secs(7)));
}

#[test]
fn a_429_without_retry_after_holds_until_the_reset_or_a_second() {
    assert_eq!(
        hold_for(429, &headers(&[("ratelimit-reset", "12")])),
        Some(Duration::from_secs(12))
    );
    assert_eq!(hold_for(429, &[]), Some(DEFAULT_HOLD));
    // A date is not seconds: the reset, else the default.
    let dated = headers(&[("retry-after", "Wed, 21 Oct 2026 07:28:00 GMT")]);
    assert_eq!(hold_for(429, &dated), Some(DEFAULT_HOLD));
}

#[test]
fn the_last_call_in_a_window_holds_the_next_until_the_reset() {
    let last = headers(&[("RateLimit-Remaining", "0"), ("RateLimit-Reset", "20")]);
    assert_eq!(hold_for(200, &last), Some(Duration::from_secs(20)));
    let left = headers(&[("RateLimit-Remaining", "3"), ("RateLimit-Reset", "20")]);
    assert_eq!(hold_for(200, &left), None, "calls are left");
    assert_eq!(hold_for(200, &[]), None, "a Gateway without the headers holds nothing");
    assert_eq!(
        hold_for(503, &headers(&[("Retry-After", "5")])),
        None,
        "only a 429 names a hold"
    );
}

fn paused_hold() -> Hold {
    Hold {
        now: || tokio::time::Instant::now().into_std(),
        ..Hold::default()
    }
}

#[tokio::test(start_paused = true)]
async fn each_response_can_hold_calls_for_another_minute() {
    let hold = paused_hold();
    let refused = headers(&[("Retry-After", "3600")]);
    hold.learn(429, &refused);
    assert_eq!(hold.left(), Some(Duration::from_secs(60)));
    tokio::time::advance(Duration::from_secs(30)).await;
    hold.learn(429, &refused);
    assert_eq!(hold.left(), Some(Duration::from_secs(60)));
}

#[test]
fn one_credential_on_one_gateway_shares_one_hold() {
    let base = "http://hold.test:1";
    Hold::of(base, Some("nx_a")).extend(Duration::from_secs(30));
    assert!(
        Hold::of(base, Some("nx_a")).left().is_some(),
        "another client of the same key waits"
    );
    assert_eq!(
        Hold::of(base, Some("nx_b")).left(),
        None,
        "another key has its own window"
    );
    assert_eq!(Hold::of("http://other.test:1", Some("nx_a")).left(), None);
    assert_eq!(Hold::of(base, None).left(), None, "no credential, no shared hold");
}

#[tokio::test(start_paused = true)]
async fn clones_share_one_hold_and_a_longer_one_wins() {
    let hold = paused_hold();
    assert_eq!(hold.left(), None);
    let clone = hold.clone();
    clone.extend(Duration::from_secs(30));
    assert_eq!(hold.left(), Some(Duration::from_secs(30)));
    hold.extend(Duration::from_secs(1));
    assert_eq!(
        clone.left(),
        Some(Duration::from_secs(30)),
        "a shorter hold does not cut a longer one"
    );
}

#[tokio::test(start_paused = true)]
async fn async_wait_observes_a_later_reset() {
    let hold = paused_hold();
    let other = hold.clone();
    hold.extend(Duration::from_millis(100));
    let mut waiting = std::pin::pin!(hold.wait());
    assert!(futures::poll!(&mut waiting).is_pending());

    other.learn(429, &headers(&[("Retry-After", "1")]));
    tokio::time::advance(Duration::from_millis(100)).await;
    assert!(
        futures::poll!(&mut waiting).is_pending(),
        "waiter returned at the first deadline"
    );
    tokio::time::advance(Duration::from_millis(900)).await;
    assert!(futures::poll!(&mut waiting).is_ready());
    assert_eq!(hold.left(), None, "async waiter returned during the extended hold");
}

#[cfg(feature = "blocking")]
mod blocking {
    use super::*;
    use crate::{ClientOptions, Method, blocking::Client};
    use axum::{Router, routing::get};
    use std::sync::mpsc;

    #[derive(Debug, PartialEq)]
    enum Event {
        Sleep(Duration),
        Request(Option<Duration>),
    }

    const TIMEOUT: Duration = Duration::from_secs(10);

    #[tokio::test(start_paused = true)]
    async fn blocking_request_observes_a_later_reset() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let url = format!("http://{}", listener.local_addr().expect("address"));
        let mut options = ClientOptions::new(&url);
        options.retry = false;
        options.timeout = TIMEOUT;

        let (events, mut observed) = tokio::sync::mpsc::unbounded_channel();
        let (resume, wake) = mpsc::channel();
        let requests = events.clone();
        let hold = paused_hold();
        hold.extend(Duration::from_millis(100));

        let server_hold = hold.clone();
        let app = Router::new().route(
            "/v1/other",
            get(move || async move {
                requests
                    .send(Event::Request(server_hold.left()))
                    .expect("report request");
                "{}"
            }),
        );
        let server = tokio::spawn(async move { axum::serve(listener, app).await.expect("serve") });
        let client_hold = hold.clone();
        let client = tokio::task::spawn_blocking(move || {
            let client = Client::new(options).with_hold(client_hold);
            let sleep = |left| {
                events.send(Event::Sleep(left)).expect("report sleep");
                // An assertion failure drops resume and releases the client.
                wake.recv_timeout(TIMEOUT).expect("wake client");
            };
            client
                .exchange(Method::GET, "/v1/other", None, sleep)
                .expect("response")
        });

        let mut next = async || {
            tokio::time::timeout(TIMEOUT, observed.recv())
                .await
                .expect("timeout")
                .expect("sleep or request")
        };
        assert_eq!(next().await, Event::Sleep(Duration::from_millis(100)));
        hold.learn(429, &headers(&[("Retry-After", "1")]));
        tokio::time::advance(Duration::from_millis(100)).await;
        resume.send(()).expect("wake at first deadline");
        assert_eq!(next().await, Event::Sleep(Duration::from_millis(900)));
        tokio::time::advance(Duration::from_millis(900)).await;
        resume.send(()).expect("wake at extended deadline");
        assert_eq!(next().await, Event::Request(None));
        let (status, _, _) = client.await.expect("client");
        assert_eq!(status, reqwest::StatusCode::OK);
        server.abort();
        assert!(observed.is_empty(), "expected exactly one request");
    }
}
