# Host-configured proxies on the reqwest transport

Status: implemented on branch `feat/transport-proxy`; ships with release 0.90.0.

Date: 2026-12-03

Records: [provider-runtime design](2026-08-21-provider-runtime.md),
[host-zero-vendor boundary](2026-09-30-host-zero-vendor-boundary.md).

## 1. Problem

Some upstreams are unreachable, or unreliable, from the network a host runs in, and some require a fixed egress
address per account. A host needs to send selected provider calls through a proxy it chose. Until now both reqwest
transports were built with `no_proxy()` and had no way to take one: a host could only change the whole process
(proxy environment variables), which also captures storage, mail and login traffic and cannot be audited per
provider.

## 2. Decision

A transport may be built with exactly one explicit proxy. Which proxy a call uses, how several are ordered and when
a failed attempt may move to the next one are host policy; South only reports whether a failure happened while
connecting through the proxy.

- `ProxyConfigV1` (`south-transport-reqwest`): a host-chosen label, the scheme (`http`, `https`, `socks5`,
  `socks5h`), host, port and optional username and password. `Debug` shows only the label, the scheme and whether
  credentials are set.
- `ReqwestTransportV1::new_with_proxy`, `ReqwestStreamingTransportV1::new_with_proxy` and
  `TransportPairV1::try_new_with_proxy` build the same hardened transports routed through that proxy. The process
  environment is still never read: the builder clears every proxy, adds only the host's, and a `reqwest::Proxy`
  built from a URL carries no `NO_PROXY` exclusions.
- `ProxyAttemptV1` wraps one transport for one call and implements the same transport traits. After the call,
  `proxy_failure()` is `Some` exactly when the send failed while the connection was being established through the
  proxy: `PROXY_CONNECT_FAILED` (the proxy is unreachable, refused or failed the tunnel or handshake, the connection
  through it to the destination — TLS included — failed, or the connect timeout fired) or `PROXY_AUTH_FAILED` (HTTP
  407, SOCKS5 authentication refused). Every such failure precedes the first request byte, so the request was not
  sent. Any failure after the connection is established reports `None`.
- `TransportErrorV1` is unchanged, so no contract moves and no package changes identity: a proxy-stage failure is
  still `CONNECT_FAILED`, or `TRANSPORT_TIMEOUT` for the connect timeout. The attempt is the channel that tells a
  host it may treat that timeout as unsent.
- reqwest's `socks` feature is enabled. It adds no dependency (`Cargo.lock` is unchanged); hyper-util's SOCKS client
  was already compiled.

## 3. Facts the classification relies on

- reqwest reports every connector failure, including the proxy tunnel, the SOCKS handshake, TLS to the destination
  and the connect timeout, as a connect error.
- The tunnel and SOCKS error types are private to the HTTP stack, so an authentication failure is recognized by its
  error text (`proxy authorization required`, `credentials not accepted`, and the two SOCKS5 method errors). The
  integration test drives a real 407 and a real SOCKS5 refusal through the transport, so a dependency upgrade that
  changes the text fails there instead of silently reporting `PROXY_CONNECT_FAILED`.
- `socks5` resolves the destination in this process (the client's resolver, overrides included) and sends the
  address; `socks5h` and HTTP proxies hand the name to the proxy.

## 4. Known limits

- An `http://` destination behind an HTTP proxy is forwarded rather than tunnelled, so the proxy's own error status
  arrives as an ordinary response and is indistinguishable from the upstream's. Provider endpoints are `https`.
- No host-side address pinning is offered here. Provider endpoints are operator configuration; a host that must pin
  a validated address (fetching an untrusted URL through a proxy) does that on its own client.

## 5. Tests

`crates/south-transport-reqwest/tests/proxy_v1.rs`, against in-process HTTP and SOCKS5 proxies: forwarding with
`Proxy-Authorization`; `socks5` sends the address and `socks5h` the name; a stream opens through SOCKS5 with
credentials; refused credentials are `PROXY_AUTH_FAILED` on both kinds (buffered and streaming); a closed proxy
port, a refused tunnel and a non-TLS destination are `PROXY_CONNECT_FAILED`; a silent proxy times out as
`PROXY_CONNECT_FAILED`; a hang-up after the request was sent reports no proxy failure; an unproxied transport never
reports one.
