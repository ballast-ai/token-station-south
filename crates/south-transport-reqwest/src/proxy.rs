//! Explicit, host-configured upstream proxies.
//!
//! A transport built without a [`ProxyConfigV1`] behaves exactly as before: `no_proxy()`, so the
//! process environment's proxy variables are never read. A transport built with one routes every
//! connection through that single proxy and still never reads the environment. Which proxy a call
//! uses, the order in which several proxies are tried, and whether a failed attempt may be retried
//! through the next one are host policy; this module only reports, per attempt, whether the
//! failure happened while the connection was being established through the proxy
//! ([`ProxyAttemptV1`]).
//!
//! Only the label the host chose ever leaves this module in `Debug` output: the proxy's host,
//! port and credentials do not.

use std::{error::Error as StdError, fmt, sync::Mutex, time::Duration};

use south_contracts::{BufferedBinaryResponseV1, BufferedHttpResponseV1, TransportErrorV1};
use south_core::{
    AsyncBinaryHttpTransport, AsyncHttpTransport, AsyncStreamingTransport, BinaryTransportFutureV1,
    PreparedHttpRequestV1, StreamingOpenFutureV1, TransportFuture,
};
use zeroize::Zeroizing;

use crate::{ReqwestStreamingTransportV1, ReqwestTransportV1};

/// Longest accepted proxy label; the same bound the transport observer applies to request IDs.
pub const MAX_PROXY_LABEL_BYTES: usize = 128;

/// The proxy protocol.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ProxySchemeV1 {
    /// HTTP proxy; HTTPS destinations are reached through a `CONNECT` tunnel.
    Http,
    /// HTTP proxy reached over TLS; HTTPS destinations are reached through a `CONNECT` tunnel.
    Https,
    /// SOCKS5 with destination names resolved by this process.
    Socks5,
    /// SOCKS5 with destination names resolved by the proxy.
    Socks5h,
}

impl ProxySchemeV1 {
    /// The URL scheme spelling.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Http => "http",
            Self::Https => "https",
            Self::Socks5 => "socks5",
            Self::Socks5h => "socks5h",
        }
    }

    /// Parses the URL scheme spelling (lower case only).
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "http" => Some(Self::Http),
            "https" => Some(Self::Https),
            "socks5" => Some(Self::Socks5),
            "socks5h" => Some(Self::Socks5h),
            _ => None,
        }
    }
}

/// One proxy a transport routes every connection through.
#[derive(Clone)]
pub struct ProxyConfigV1 {
    label: String,
    scheme: ProxySchemeV1,
    host: String,
    port: u16,
    credentials: Option<(String, Zeroizing<String>)>,
}

impl ProxyConfigV1 {
    /// Validates one proxy.
    ///
    /// `label` is the host's opaque identifier for the proxy (ASCII letters, digits, `_` and `-`,
    /// at most [`MAX_PROXY_LABEL_BYTES`]); it is the only thing `Debug` shows. `host` is a DNS name
    /// or an IP literal (IPv6 without brackets); it may not carry userinfo, a path or a port.
    pub fn try_new(
        label: impl Into<String>,
        scheme: ProxySchemeV1,
        host: impl Into<String>,
        port: u16,
    ) -> Result<Self, TransportErrorV1> {
        let label = label.into();
        let host = host.into();
        if !valid_label(&label) || !valid_host(&host) || port == 0 {
            return Err(TransportErrorV1::ClientBuildFailed);
        }
        Ok(Self { label, scheme, host, port, credentials: None })
    }

    /// Adds the username and password the proxy requires (HTTP `Proxy-Authorization: Basic`, or
    /// SOCKS5 username/password authentication).
    pub fn with_credentials(
        mut self,
        username: impl Into<String>,
        password: Zeroizing<String>,
    ) -> Result<Self, TransportErrorV1> {
        let username = username.into();
        if username.is_empty()
            || username.len() > 255
            || password.len() > 255
            || username.chars().any(char::is_control)
            || password.chars().any(char::is_control)
        {
            return Err(TransportErrorV1::ClientBuildFailed);
        }
        self.credentials = Some((username, password));
        Ok(self)
    }

    /// The host's label for this proxy.
    #[must_use]
    pub fn label(&self) -> &str {
        &self.label
    }

    /// The proxy protocol.
    #[must_use]
    pub const fn scheme(&self) -> ProxySchemeV1 {
        self.scheme
    }

    pub(crate) fn to_reqwest(&self) -> Result<reqwest::Proxy, TransportErrorV1> {
        let host =
            if self.host.contains(':') { format!("[{}]", self.host) } else { self.host.clone() };
        let url = Zeroizing::new(format!("{}://{host}:{}", self.scheme.as_str(), self.port));
        let proxy =
            reqwest::Proxy::all(url.as_str()).map_err(|_| TransportErrorV1::ClientBuildFailed)?;
        Ok(match &self.credentials {
            Some((username, password)) => proxy.basic_auth(username, password),
            None => proxy,
        })
    }
}

impl fmt::Debug for ProxyConfigV1 {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ProxyConfigV1")
            .field("label", &self.label)
            .field("scheme", &self.scheme)
            .field("credentials", &self.credentials.is_some())
            .finish_non_exhaustive()
    }
}

fn valid_label(label: &str) -> bool {
    !label.is_empty()
        && label.len() <= MAX_PROXY_LABEL_BYTES
        && label.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
}

fn valid_host(host: &str) -> bool {
    if host.is_empty() || host.len() > 253 {
        return false;
    }
    if host.parse::<std::net::IpAddr>().is_ok() {
        return true;
    }
    host.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'.')
        && !host.starts_with('.')
        && !host.ends_with('.')
}

/// Why connecting through the proxy failed. Every such failure happens before any request byte
/// is written to the upstream, so the request was not sent.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ProxyFailureV1 {
    /// The proxy could not be reached, refused the tunnel, failed its handshake, or the
    /// connection through it to the destination (including TLS) could not be established;
    /// includes the connect timeout.
    ConnectFailed,
    /// The proxy refused the credentials (HTTP 407, or SOCKS5 authentication failure).
    AuthFailed,
}

impl ProxyFailureV1 {
    /// Returns the stable machine-readable code.
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::ConnectFailed => "PROXY_CONNECT_FAILED",
            Self::AuthFailed => "PROXY_AUTH_FAILED",
        }
    }
}

/// Error texts the proxy handshakes report for refused credentials.
///
/// The tunnel and SOCKS error types are private to the HTTP stack, so the source chain's text is
/// the only signal; the integration tests pin each marker against a real handshake.
const AUTH_FAILURE_MARKERS: [&str; 4] = [
    "proxy authorization required",
    "credentials not accepted",
    "server does not support user/pass authentication",
    "server implements authentication incorrectly",
];

/// Classifies a send failure of a proxied transport. Only connection-establishment failures
/// (which the HTTP stack reports as connect errors, including the connect timeout) count.
pub fn classify_send_error(error: &reqwest::Error) -> Option<ProxyFailureV1> {
    if !error.is_connect() {
        return None;
    }
    let mut source: Option<&(dyn StdError + 'static)> = Some(error);
    while let Some(current) = source {
        let text = current.to_string();
        if AUTH_FAILURE_MARKERS.iter().any(|marker| text.contains(marker)) {
            return Some(ProxyFailureV1::AuthFailed);
        }
        source = current.source();
    }
    Some(ProxyFailureV1::ConnectFailed)
}

/// Records the proxy-stage failure of one attempt; shared by both transport kinds.
#[derive(Default)]
pub struct ProxyReport(Mutex<Option<ProxyFailureV1>>);

impl ProxyReport {
    pub fn record(&self, failure: ProxyFailureV1) {
        if let Ok(mut slot) = self.0.lock() {
            *slot = Some(failure);
        }
    }

    fn get(&self) -> Option<ProxyFailureV1> {
        self.0.lock().ok().and_then(|slot| *slot)
    }
}

/// One attempt through a transport, reporting whether it failed while connecting through the
/// proxy.
///
/// Pass the attempt wherever the wrapped transport would go; after the call,
/// [`Self::proxy_failure`] says whether the failure was a proxy-stage one. A transport built
/// without a proxy never reports one. A host that fails over to another proxy must do so only
/// when this is `Some`: any other failure may have happened after the request was sent.
pub struct ProxyAttemptV1<'a, T> {
    transport: &'a T,
    report: ProxyReport,
}

impl<'a, T> ProxyAttemptV1<'a, T> {
    /// Starts one attempt through `transport`.
    #[must_use]
    pub fn new(transport: &'a T) -> Self {
        Self { transport, report: ProxyReport::default() }
    }

    /// The proxy-stage failure of the call made through this attempt, if any.
    #[must_use]
    pub fn proxy_failure(&self) -> Option<ProxyFailureV1> {
        self.report.get()
    }
}

impl<T> fmt::Debug for ProxyAttemptV1<'_, T> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ProxyAttemptV1")
            .field("proxy_failure", &self.report.get())
            .finish_non_exhaustive()
    }
}

impl AsyncHttpTransport for ProxyAttemptV1<'_, ReqwestTransportV1> {
    fn execute<'a>(
        &'a self,
        request: &'a PreparedHttpRequestV1<'_>,
        remaining_timeout: Duration,
    ) -> TransportFuture<'a> {
        Box::pin(async move {
            let parts = self
                .transport
                .fetch_buffered(
                    request,
                    remaining_timeout,
                    south_contracts::MAX_RESPONSE_BODY_BYTES,
                    Some(&self.report),
                )
                .await?;
            BufferedHttpResponseV1::try_from_parts_with_response_metadata(
                parts.status,
                parts.body,
                parts.content_type,
                parts.retry_after,
                parts.provider_quota_metadata,
                parts.response_diagnostics,
                parts.response_transcript,
            )
        })
    }
}

impl AsyncBinaryHttpTransport for ProxyAttemptV1<'_, ReqwestTransportV1> {
    fn execute_binary<'a>(
        &'a self,
        request: &'a PreparedHttpRequestV1<'_>,
        remaining_timeout: Duration,
    ) -> BinaryTransportFutureV1<'a> {
        Box::pin(async move {
            let parts = self
                .transport
                .fetch_buffered(
                    request,
                    remaining_timeout,
                    south_contracts::MAX_BINARY_RESPONSE_BODY_BYTES,
                    Some(&self.report),
                )
                .await?;
            BufferedBinaryResponseV1::try_from_parts_with_response_metadata(
                parts.status,
                parts.body,
                parts.content_type,
                parts.retry_after,
                parts.provider_quota_metadata,
                parts.response_diagnostics,
                parts.response_transcript,
            )
        })
    }
}

impl AsyncStreamingTransport for ProxyAttemptV1<'_, ReqwestStreamingTransportV1> {
    fn open<'a>(&'a self, request: &'a PreparedHttpRequestV1<'_>) -> StreamingOpenFutureV1<'a> {
        Box::pin(async move { self.transport.open_one(request, Some(&self.report)).await })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_and_hosts_are_validated() {
        assert!(ProxyConfigV1::try_new("p-1", ProxySchemeV1::Http, "proxy.internal", 3128).is_ok());
        assert!(ProxyConfigV1::try_new("p", ProxySchemeV1::Socks5, "10.0.0.7", 1080).is_ok());
        assert!(ProxyConfigV1::try_new("p", ProxySchemeV1::Socks5h, "fd00::7", 1080).is_ok());
        for (label, host, port) in [
            ("", "proxy.internal", 3128),
            ("has space", "proxy.internal", 3128),
            ("p", "", 3128),
            ("p", "user:pw@proxy.internal", 3128),
            ("p", "proxy.internal:3128", 3128),
            ("p", "proxy.internal/x", 3128),
            ("p", "proxy.internal", 0),
        ] {
            assert!(
                ProxyConfigV1::try_new(label, ProxySchemeV1::Http, host, port).is_err(),
                "{label:?} {host:?} {port}"
            );
        }
    }

    #[test]
    fn debug_shows_only_the_label_scheme_and_whether_credentials_are_set() {
        let proxy = ProxyConfigV1::try_new("egress-1", ProxySchemeV1::Http, "proxy.internal", 3128)
            .and_then(|proxy| {
                proxy.with_credentials("operator", Zeroizing::new("hunter2-secret".to_owned()))
            })
            .unwrap_or_else(|error| panic!("valid proxy: {error}"));
        let shown = format!("{proxy:?}");
        assert!(shown.contains("egress-1") && shown.contains("credentials: true"), "{shown}");
        for hidden in ["proxy.internal", "3128", "operator", "hunter2-secret"] {
            assert!(!shown.contains(hidden), "{hidden} leaked: {shown}");
        }
    }

    #[test]
    fn schemes_round_trip_their_spelling() {
        for scheme in [
            ProxySchemeV1::Http,
            ProxySchemeV1::Https,
            ProxySchemeV1::Socks5,
            ProxySchemeV1::Socks5h,
        ] {
            assert_eq!(ProxySchemeV1::parse(scheme.as_str()), Some(scheme));
        }
        assert_eq!(ProxySchemeV1::parse("SOCKS5"), None);
        assert_eq!(ProxySchemeV1::parse("socks4"), None);
    }

    #[test]
    fn failure_codes_are_stable() {
        assert_eq!(ProxyFailureV1::ConnectFailed.code(), "PROXY_CONNECT_FAILED");
        assert_eq!(ProxyFailureV1::AuthFailed.code(), "PROXY_AUTH_FAILED");
    }
}
