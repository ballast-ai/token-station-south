//! Host-configured proxies: every connection goes through the configured proxy, and a
//! [`ProxyAttemptV1`] reports exactly the failures that happened while connecting through it.

use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

use south_contracts::{
    BearerAuthV1, CredentialSlotV1, JsonBodyV1, JsonPostRequestV1, ProviderEndpointV1,
    RelativePathV1, SafeHeaders, StreamTransportConfigV1, TransportErrorV1,
};
use south_core::{
    CredentialResolutionFuture, CredentialResolver, ProviderBindingV1, ProviderCallErrorV1,
    SecretValue, execute_provider_call_v1, open_streaming_provider_call_v1,
};
use south_transport_reqwest::{
    ProxyAttemptV1, ProxyConfigV1, ProxyFailureV1, ProxySchemeV1, ReqwestStreamingTransportV1,
    ReqwestTransportConfigV1, ReqwestTransportV1, TransportPairV1,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
};
use tokio_util::sync::CancellationToken;
use zeroize::Zeroizing;

const SECRET: &str = "proxy-test-upstream-secret";
const PROXY_PASSWORD: &str = "proxy-test-password";

struct StaticResolver;

impl CredentialResolver for StaticResolver {
    fn resolve<'a>(&'a self, _slot: &'a CredentialSlotV1) -> CredentialResolutionFuture<'a> {
        Box::pin(async { Ok(SecretValue::new(SECRET.to_owned())) })
    }
}

fn config(connect: Duration) -> ReqwestTransportConfigV1 {
    ReqwestTransportConfigV1::try_new(Duration::from_secs(10), connect, Duration::from_secs(10))
        .expect("fixture timeouts should be valid")
}

fn request() -> JsonPostRequestV1 {
    JsonPostRequestV1::new(
        RelativePathV1::parse("v1/call").expect("fixture path should be valid"),
        SafeHeaders::try_from_iter([("content-type", "application/json")])
            .expect("fixture headers should be valid"),
        JsonBodyV1::parse(r#"{"value":1}"#).expect("fixture body should be valid"),
        BearerAuthV1::new(CredentialSlotV1::parse("primary").expect("fixture slot")),
    )
}

fn binding(endpoint: &str) -> ProviderBindingV1 {
    ProviderBindingV1::new(
        ProviderEndpointV1::parse(endpoint).expect("fixture endpoint should be valid"),
        CredentialSlotV1::parse("primary").expect("fixture slot should be valid"),
    )
}

fn proxy(scheme: ProxySchemeV1, address: std::net::SocketAddr) -> ProxyConfigV1 {
    ProxyConfigV1::try_new("fixture-proxy", scheme, address.ip().to_string(), address.port())
        .expect("fixture proxy should be valid")
}

fn with_password(proxy: ProxyConfigV1, password: &str) -> ProxyConfigV1 {
    proxy
        .with_credentials("operator", Zeroizing::new(password.to_owned()))
        .expect("fixture credentials should be valid")
}

async fn call_buffered<T: south_core::AsyncHttpTransport>(
    endpoint: &str,
    transport: &T,
) -> Result<south_contracts::BufferedHttpResponseV1, ProviderCallErrorV1> {
    execute_provider_call_v1(
        &binding(endpoint),
        &request(),
        &StaticResolver,
        transport,
        tokio::time::Instant::now() + Duration::from_secs(10),
        &CancellationToken::new(),
    )
    .await
}

async fn read_head(stream: &mut TcpStream) -> String {
    let mut head = Vec::new();
    let mut byte = [0_u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        if stream.read(&mut byte).await.expect("fixture read") == 0 {
            break;
        }
        head.push(byte[0]);
    }
    String::from_utf8_lossy(&head).into_owned()
}

/// A plain HTTP upstream that answers every request with `200 {"ok":true}`.
async fn upstream() -> std::net::SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("upstream should bind");
    let address = listener.local_addr().expect("upstream address");
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            tokio::spawn(async move {
                let head = read_head(&mut stream).await;
                let length = head
                    .lines()
                    .find_map(|line| {
                        line.to_ascii_lowercase()
                            .strip_prefix("content-length:")
                            .map(|v| v.trim().to_owned())
                    })
                    .and_then(|value| value.parse::<usize>().ok())
                    .unwrap_or(0);
                let mut body = vec![0_u8; length];
                stream.read_exact(&mut body).await.expect("fixture body");
                let reply = b"HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: 11\r\nconnection: close\r\n\r\n{\"ok\":true}";
                let _ = stream.write_all(reply).await;
                let _ = stream.shutdown().await;
            });
        }
    });
    address
}

/// A destination that is not a TLS server: it writes plain text as soon as it is connected.
async fn not_tls_upstream() -> std::net::SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("upstream should bind");
    let address = listener.local_addr().expect("upstream address");
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let _ =
                stream.write_all(b"HTTP/1.1 400 Bad Request\r\ncontent-length: 0\r\n\r\n").await;
            let _ = stream.shutdown().await;
        }
    });
    address
}

/// An upstream that reads the whole request and then hangs up without answering.
async fn hang_up_upstream() -> std::net::SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("upstream should bind");
    let address = listener.local_addr().expect("upstream address");
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let _ = read_head(&mut stream).await;
            drop(stream);
        }
    });
    address
}

#[derive(Clone, Copy)]
enum HttpProxyMode {
    /// Forward absolute-form requests and open `CONNECT` tunnels to the requested target.
    Pass,
    /// Answer `407` unless the expected Basic credentials are presented.
    RequireAuth,
    /// Refuse every `CONNECT` with `502`.
    RefuseConnect,
    /// Accept the connection and never answer.
    Blackhole,
}

/// A minimal HTTP proxy; records each request line and its `Proxy-Authorization` header.
async fn http_proxy(mode: HttpProxyMode) -> (std::net::SocketAddr, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("proxy should bind");
    let address = listener.local_addr().expect("proxy address");
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    tokio::spawn(async move {
        while let Ok((mut client, _)) = listener.accept().await {
            let log = log.clone();
            tokio::spawn(async move {
                if matches!(mode, HttpProxyMode::Blackhole) {
                    tokio::time::sleep(Duration::from_secs(30)).await;
                    drop(client);
                    return;
                }
                let head = read_head(&mut client).await;
                let line = head.lines().next().unwrap_or_default().to_owned();
                let auth = head
                    .lines()
                    .find_map(|l| {
                        l.to_ascii_lowercase()
                            .starts_with("proxy-authorization:")
                            .then(|| l.to_owned())
                    })
                    .unwrap_or_default();
                log.lock().expect("log").push(format!("{line} | {auth}"));
                if matches!(mode, HttpProxyMode::RequireAuth) && auth.is_empty() {
                    let _ = client.write_all(b"HTTP/1.1 407 Proxy Authentication Required\r\ncontent-length: 0\r\n\r\n").await;
                    return;
                }
                let mut parts = line.split_whitespace();
                let (method, target) =
                    (parts.next().unwrap_or_default(), parts.next().unwrap_or_default());
                if method == "CONNECT" {
                    if matches!(mode, HttpProxyMode::RefuseConnect) {
                        let _ = client
                            .write_all(b"HTTP/1.1 502 Bad Gateway\r\ncontent-length: 0\r\n\r\n")
                            .await;
                        return;
                    }
                    let Ok(mut upstream) = TcpStream::connect(target).await else {
                        let _ = client
                            .write_all(b"HTTP/1.1 502 Bad Gateway\r\ncontent-length: 0\r\n\r\n")
                            .await;
                        return;
                    };
                    let _ = client.write_all(b"HTTP/1.1 200 Connection established\r\n\r\n").await;
                    let _ = tokio::io::copy_bidirectional(&mut client, &mut upstream).await;
                } else {
                    // Absolute-form: forward the head (rewritten to origin-form) and splice the rest.
                    let url = target.strip_prefix("http://").unwrap_or(target);
                    let (authority, path) = url.split_at(url.find('/').unwrap_or(url.len()));
                    let mut upstream = TcpStream::connect(authority).await.expect("forward target");
                    let rewritten =
                        head.replacen(target, if path.is_empty() { "/" } else { path }, 1);
                    upstream.write_all(rewritten.as_bytes()).await.expect("forward head");
                    let _ = tokio::io::copy_bidirectional(&mut client, &mut upstream).await;
                }
            });
        }
    });
    (address, seen)
}

/// A minimal SOCKS5 proxy (`CONNECT` only); records the destination as `ipv4 a:p` / `domain h:p`.
async fn socks5_proxy(
    credentials: Option<(&'static str, &'static str)>,
) -> (std::net::SocketAddr, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("proxy should bind");
    let address = listener.local_addr().expect("proxy address");
    let seen = Arc::new(Mutex::new(Vec::new()));
    let log = seen.clone();
    tokio::spawn(async move {
        while let Ok((mut client, _)) = listener.accept().await {
            let log = log.clone();
            tokio::spawn(async move {
                let mut greeting = [0_u8; 2];
                client.read_exact(&mut greeting).await.expect("greeting");
                let mut methods = vec![0_u8; usize::from(greeting[1])];
                client.read_exact(&mut methods).await.expect("methods");
                if let Some((user, pass)) = credentials {
                    if !methods.contains(&2) {
                        let _ = client.write_all(&[5, 0xff]).await;
                        return;
                    }
                    client.write_all(&[5, 2]).await.expect("method");
                    let mut version_and_len = [0_u8; 2];
                    client.read_exact(&mut version_and_len).await.expect("auth header");
                    let mut name = vec![0_u8; usize::from(version_and_len[1])];
                    client.read_exact(&mut name).await.expect("name");
                    let mut pass_len = [0_u8; 1];
                    client.read_exact(&mut pass_len).await.expect("pass len");
                    let mut password = vec![0_u8; usize::from(pass_len[0])];
                    client.read_exact(&mut password).await.expect("password");
                    if name != user.as_bytes() || password != pass.as_bytes() {
                        let _ = client.write_all(&[1, 1]).await;
                        return;
                    }
                    client.write_all(&[1, 0]).await.expect("auth ok");
                } else {
                    client.write_all(&[5, 0]).await.expect("method");
                }
                let mut request = [0_u8; 4];
                client.read_exact(&mut request).await.expect("request");
                let target = match request[3] {
                    1 => {
                        let mut ip = [0_u8; 4];
                        client.read_exact(&mut ip).await.expect("ipv4");
                        format!("ipv4 {}", std::net::Ipv4Addr::from(ip))
                    }
                    3 => {
                        let mut len = [0_u8; 1];
                        client.read_exact(&mut len).await.expect("len");
                        let mut name = vec![0_u8; usize::from(len[0])];
                        client.read_exact(&mut name).await.expect("name");
                        format!("domain {}", String::from_utf8_lossy(&name))
                    }
                    other => format!("atyp {other}"),
                };
                let mut port = [0_u8; 2];
                client.read_exact(&mut port).await.expect("port");
                let port = u16::from_be_bytes(port);
                log.lock().expect("log").push(format!("{target}:{port}"));
                let host = target.split_once(' ').map(|(_, host)| host).unwrap_or_default();
                let host = if host == "localhost" { "127.0.0.1" } else { host };
                let mut upstream =
                    TcpStream::connect((host, port)).await.expect("socks destination");
                client.write_all(&[5, 0, 0, 1, 0, 0, 0, 0, 0, 0]).await.expect("reply");
                let _ = tokio::io::copy_bidirectional(&mut client, &mut upstream).await;
            });
        }
    });
    (address, seen)
}

#[tokio::test]
async fn a_buffered_call_is_forwarded_through_an_http_proxy() {
    let upstream = upstream().await;
    let (proxy_address, seen) = http_proxy(HttpProxyMode::Pass).await;
    let transport = ReqwestTransportV1::new_with_proxy(
        config(Duration::from_secs(5)),
        &with_password(proxy(ProxySchemeV1::Http, proxy_address), PROXY_PASSWORD),
    )
    .expect("proxied transport should build");
    let attempt = ProxyAttemptV1::new(&transport);

    let response = call_buffered(&format!("http://{upstream}/base"), &attempt)
        .await
        .expect("call through the proxy should succeed");

    assert_eq!(response.status(), 200);
    assert_eq!(attempt.proxy_failure(), None);
    let seen = seen.lock().expect("log").clone();
    assert_eq!(seen.len(), 1, "{seen:?}");
    assert!(seen[0].starts_with(&format!("POST http://{upstream}/base/v1/call ")), "{seen:?}");
    assert!(seen[0].to_ascii_lowercase().contains("proxy-authorization: basic"), "{seen:?}");
}

#[tokio::test]
async fn socks5_resolves_locally_and_socks5h_hands_the_name_to_the_proxy() {
    let upstream = upstream().await;
    // `socks5` sends the address this process resolved (an IP literal resolves to itself);
    // `socks5h` sends the name.
    for (scheme, host, expected) in [
        (ProxySchemeV1::Socks5, "127.0.0.1", format!("ipv4 127.0.0.1:{}", upstream.port())),
        (ProxySchemeV1::Socks5h, "localhost", format!("domain localhost:{}", upstream.port())),
    ] {
        let (proxy_address, seen) = socks5_proxy(None).await;
        let transport = ReqwestTransportV1::new_with_proxy(
            config(Duration::from_secs(5)),
            &proxy(scheme, proxy_address),
        )
        .expect("proxied transport should build");
        let attempt = ProxyAttemptV1::new(&transport);
        let response = call_buffered(&format!("http://{host}:{}/base", upstream.port()), &attempt)
            .await
            .expect("call through socks should succeed");
        assert_eq!(response.status(), 200);
        assert_eq!(attempt.proxy_failure(), None);
        assert_eq!(seen.lock().expect("log").clone(), vec![expected]);
    }
}

#[tokio::test]
async fn a_stream_opens_through_a_socks5_proxy_with_credentials() {
    let upstream = upstream().await;
    let (proxy_address, seen) = socks5_proxy(Some(("operator", PROXY_PASSWORD))).await;
    let pair = TransportPairV1::try_new_with_proxy(
        config(Duration::from_secs(5)),
        &with_password(proxy(ProxySchemeV1::Socks5, proxy_address), PROXY_PASSWORD),
    )
    .expect("proxied pair should build");
    let attempt = ProxyAttemptV1::new(&pair.streaming);
    let call = open_streaming_provider_call_v1(
        &binding(&format!("http://{upstream}/base")),
        &request(),
        &StaticResolver,
        &attempt,
        None,
        &CancellationToken::new(),
    )
    .await
    .expect("stream should open through socks");
    assert_eq!(call.head().status(), 200);
    assert_eq!(attempt.proxy_failure(), None);
    assert_eq!(seen.lock().expect("log").len(), 1);
}

#[tokio::test]
async fn refused_proxy_credentials_are_an_auth_failure_on_both_proxy_kinds() {
    let (socks, _) = socks5_proxy(Some(("operator", PROXY_PASSWORD))).await;
    let transport = ReqwestTransportV1::new_with_proxy(
        config(Duration::from_secs(5)),
        &with_password(proxy(ProxySchemeV1::Socks5, socks), "wrong-password"),
    )
    .expect("proxied transport should build");
    let attempt = ProxyAttemptV1::new(&transport);
    let error =
        call_buffered("http://127.0.0.1:9/base", &attempt).await.expect_err("auth must fail");
    assert!(
        matches!(error, ProviderCallErrorV1::Transport(TransportErrorV1::ConnectFailed)),
        "{error:?}"
    );
    assert_eq!(attempt.proxy_failure(), Some(ProxyFailureV1::AuthFailed));

    // HTTP proxies answer the `CONNECT` with 407; the streaming transport reports it the same way.
    let (http, _) = http_proxy(HttpProxyMode::RequireAuth).await;
    let streaming = ReqwestStreamingTransportV1::new_with_proxy(
        StreamTransportConfigV1::try_new(None, Duration::from_secs(5), Duration::from_secs(10))
            .expect("stream config"),
        &proxy(ProxySchemeV1::Http, http),
    )
    .expect("proxied streaming transport should build");
    let attempt = ProxyAttemptV1::new(&streaming);
    let error = open_streaming_provider_call_v1(
        &binding("https://127.0.0.1:9/base"),
        &request(),
        &StaticResolver,
        &attempt,
        None,
        &CancellationToken::new(),
    )
    .await
    .expect_err("407 must fail the open");
    assert!(
        matches!(error, ProviderCallErrorV1::Transport(TransportErrorV1::ConnectFailed)),
        "{error:?}"
    );
    assert_eq!(attempt.proxy_failure(), Some(ProxyFailureV1::AuthFailed));
}

#[tokio::test]
async fn every_connection_stage_failure_is_a_proxy_connect_failure() {
    // Nobody listens on the proxy port.
    let closed = {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        listener.local_addr().expect("address")
    };
    // The proxy refuses the tunnel.
    let (refusing, _) = http_proxy(HttpProxyMode::RefuseConnect).await;
    // The tunnel opens, but the destination does not speak TLS.
    let (passing, _) = http_proxy(HttpProxyMode::Pass).await;
    let plain_upstream = not_tls_upstream().await;

    for (proxy_address, endpoint) in [
        (closed, "https://127.0.0.1:9/base".to_owned()),
        (refusing, "https://127.0.0.1:9/base".to_owned()),
        (passing, format!("https://{plain_upstream}/base")),
    ] {
        let transport = ReqwestTransportV1::new_with_proxy(
            config(Duration::from_secs(5)),
            &proxy(ProxySchemeV1::Http, proxy_address),
        )
        .expect("proxied transport should build");
        let attempt = ProxyAttemptV1::new(&transport);
        let error = call_buffered(&endpoint, &attempt).await.expect_err("connect must fail");
        assert!(
            matches!(error, ProviderCallErrorV1::Transport(TransportErrorV1::ConnectFailed)),
            "{endpoint}: {error:?}"
        );
        assert_eq!(attempt.proxy_failure(), Some(ProxyFailureV1::ConnectFailed), "{endpoint}");
    }
}

#[tokio::test]
async fn a_silent_proxy_times_out_as_a_proxy_connect_failure() {
    let (silent, _) = http_proxy(HttpProxyMode::Blackhole).await;
    let transport = ReqwestTransportV1::new_with_proxy(
        config(Duration::from_millis(300)),
        &proxy(ProxySchemeV1::Http, silent),
    )
    .expect("proxied transport should build");
    let attempt = ProxyAttemptV1::new(&transport);
    let error =
        call_buffered("https://127.0.0.1:9/base", &attempt).await.expect_err("must time out");
    assert!(
        matches!(error, ProviderCallErrorV1::Transport(TransportErrorV1::TransportTimeout)),
        "{error:?}"
    );
    assert_eq!(attempt.proxy_failure(), Some(ProxyFailureV1::ConnectFailed));
}

#[tokio::test]
async fn a_failure_after_the_request_was_sent_is_not_a_proxy_failure() {
    let hang_up = hang_up_upstream().await;
    let (socks, seen) = socks5_proxy(None).await;
    let transport = ReqwestTransportV1::new_with_proxy(
        config(Duration::from_secs(5)),
        &proxy(ProxySchemeV1::Socks5, socks),
    )
    .expect("proxied transport should build");
    let attempt = ProxyAttemptV1::new(&transport);
    let error = call_buffered(&format!("http://{hang_up}/base"), &attempt)
        .await
        .expect_err("the upstream hangs up");
    assert!(
        !matches!(error, ProviderCallErrorV1::Transport(TransportErrorV1::ConnectFailed)),
        "{error:?}"
    );
    assert_eq!(attempt.proxy_failure(), None);
    assert_eq!(seen.lock().expect("log").len(), 1, "the request went through the proxy");
}

#[tokio::test]
async fn an_unproxied_transport_never_reports_a_proxy_failure() {
    let closed = {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        listener.local_addr().expect("address")
    };
    let transport = ReqwestTransportV1::new(config(Duration::from_secs(5))).expect("transport");
    let attempt = ProxyAttemptV1::new(&transport);
    let error =
        call_buffered(&format!("http://{closed}/base"), &attempt).await.expect_err("refused");
    assert!(
        matches!(error, ProviderCallErrorV1::Transport(TransportErrorV1::ConnectFailed)),
        "{error:?}"
    );
    assert_eq!(attempt.proxy_failure(), None);
}
