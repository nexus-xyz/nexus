use serde_json::Value;
use tokio::io::{AsyncBufReadExt as _, AsyncReadExt as _, AsyncWriteExt as _, BufReader};
use tokio::net::TcpListener;
use tokio::task::JoinHandle;

type Requests = Vec<(String, Vec<u8>)>;

/// Captures complete request bodies and sends one JSON response per connection.
pub(crate) async fn gateway(
    count: usize,
    response: impl Fn(&str, &str) -> Value + Send + 'static,
) -> (String, JoinHandle<Requests>) {
    nexus_client::install_tls();
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let url = format!("http://{}", listener.local_addr().expect("address"));
    let base = url.clone();
    let task = tokio::spawn(async move {
        let mut seen = Vec::new();
        for _ in 0..count {
            let (stream, _) = listener.accept().await.expect("request");
            let mut stream = BufReader::new(stream);
            let mut line = String::new();
            stream.read_line(&mut line).await.expect("request line");
            let (route, _) = line.rsplit_once(' ').expect("HTTP version");
            let route = route.to_string();
            let mut length = 0;
            loop {
                line.clear();
                let read = stream.read_line(&mut line).await.expect("header");
                assert_ne!(read, 0, "missing end of headers");
                if line == "\r\n" {
                    break;
                }
                if let Some((name, value)) = line.split_once(':')
                    && name.eq_ignore_ascii_case("content-length")
                {
                    length = value.trim().parse().expect("content length");
                }
            }
            let mut body = vec![0; length];
            stream.read_exact(&mut body).await.expect("request body");
            let response = response(&route, &base).to_string();
            let reply = format!(
                "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{response}",
                response.len()
            );
            stream.get_mut().write_all(reply.as_bytes()).await.expect("reply");
            seen.push((route, body));
        }
        seen
    });
    (url, task)
}
