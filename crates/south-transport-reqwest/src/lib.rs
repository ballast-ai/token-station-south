#![cfg_attr(not(test), deny(clippy::expect_used, clippy::unwrap_used))]

//! Asynchronous provider transport boundary for reqwest hosts.

use std::{fmt, sync::Arc, time::Duration};

use bytes::Bytes;
use http::{HeaderMap, HeaderName, HeaderValue, header};
use south_contracts::{
    BufferedBinaryResponseV1, BufferedHttpResponseV1, MAX_BINARY_RESPONSE_BODY_BYTES,
    MAX_PROVIDER_QUOTA_METADATA_VALUE_BYTES, MAX_RESPONSE_BODY_BYTES,
    MAX_RESPONSE_CONTENT_TYPE_BYTES, MAX_RESPONSE_DIAGNOSTIC_VALUE_BYTES,
    MAX_RESPONSE_RETRY_AFTER_BYTES, MAX_STREAM_CHUNK_BYTES, MAX_STREAM_ERROR_BODY_BYTES,
    ProviderQuotaHeaderMapV1, ProviderQuotaMetadataV1, ResponseDiagnosticFieldV1,
    ResponseDiagnosticsV1, ResponseTranscriptV1, StreamChunkV1, StreamReadErrorV1,
    StreamRejectedV1, StreamTransportConfigV1, StreamingResponseHeadV1, TransportErrorV1,
};
use south_core::{
    AsyncBinaryHttpTransport, AsyncHttpTransport, AsyncStreamingTransport, BinaryTransportFutureV1,
    OpenedByteStreamV1, PreparedHttpRequestV1, RequestBodyRefV1, StreamByteSourceV1,
    StreamChunkFutureV1, StreamOpenErrorV1, StreamingOpenFutureV1, TransportFuture,
};
use zeroize::Zeroizing;

mod observation;
mod proxy;
pub use observation::TransportObserver;
use observation::{ConnectionTracker, ObserveContext, ObservedBody};
use proxy::ProxyReport;
pub use proxy::{
    MAX_PROXY_LABEL_BYTES, ProxyAttemptV1, ProxyConfigV1, ProxyFailureV1, ProxySchemeV1,
};
pub use south_contracts::MAX_TRANSPORT_TIMEOUT;

/// Explicit bounded timeouts for one dedicated reqwest transport.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct ReqwestTransportConfigV1 {
    total: Duration,
    connect: Duration,
    read: Duration,
}

impl ReqwestTransportConfigV1 {
    /// Validates explicit total, connect, and per-read timeouts.
    pub fn try_new(
        total_timeout: Duration,
        connect_timeout: Duration,
        read_timeout: Duration,
    ) -> Result<Self, TransportErrorV1> {
        if total_timeout.is_zero()
            || total_timeout > MAX_TRANSPORT_TIMEOUT
            || connect_timeout.is_zero()
            || connect_timeout > total_timeout
            || read_timeout.is_zero()
            || read_timeout > total_timeout
        {
            return Err(TransportErrorV1::ClientBuildFailed);
        }

        Ok(Self { total: total_timeout, connect: connect_timeout, read: read_timeout })
    }

    /// Returns the transport-wide request timeout.
    #[must_use]
    pub const fn total_timeout(self) -> Duration {
        self.total
    }

    /// Returns the TCP connect timeout.
    #[must_use]
    pub const fn connect_timeout(self) -> Duration {
        self.connect
    }

    /// Returns the timeout reset for each response read.
    #[must_use]
    pub const fn read_timeout(self) -> Duration {
        self.read
    }
}

impl fmt::Debug for ReqwestTransportConfigV1 {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ReqwestTransportConfigV1")
            .field("total_timeout", &self.total)
            .field("connect_timeout", &self.connect)
            .field("read_timeout", &self.read)
            .finish()
    }
}

/// A dedicated asynchronous client with provider-call policy fixed at construction.
pub struct ReqwestTransportV1 {
    client: reqwest::Client,
    total_timeout: Duration,
    quota_headers: ProviderQuotaHeaderMapV1,
    observer: Option<Arc<dyn TransportObserver>>,
    connections: ConnectionTracker,
    /// Built with a [`ProxyConfigV1`]: send failures are classified for [`ProxyAttemptV1`].
    proxied: bool,
}

impl ReqwestTransportV1 {
    /// Builds one transport with proxies, redirects, retries, referers, and decoding disabled.
    pub fn new(config: ReqwestTransportConfigV1) -> Result<Self, TransportErrorV1> {
        Self::build_observed(config, None, None)
    }

    /// Builds one transport that routes every connection through `proxy`.
    ///
    /// Everything else is hardened exactly as [`Self::new`]; the process environment's proxy
    /// variables are still never read.
    pub fn new_with_proxy(
        config: ReqwestTransportConfigV1,
        proxy: &ProxyConfigV1,
    ) -> Result<Self, TransportErrorV1> {
        Self::build_observed(config, None, Some(proxy))
    }

    fn build_observed(
        config: ReqwestTransportConfigV1,
        observer: Option<Arc<dyn TransportObserver>>,
        proxy: Option<&ProxyConfigV1>,
    ) -> Result<Self, TransportErrorV1> {
        let builder = with_proxy(reqwest::Client::builder(), proxy)?
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            .referer(false)
            .no_gzip()
            .no_brotli()
            .no_deflate()
            .no_zstd()
            .timeout(config.total)
            .connect_timeout(config.connect)
            .read_timeout(config.read);
        let client = builder.build().map_err(|_| TransportErrorV1::ClientBuildFailed)?;

        Ok(Self {
            client,
            total_timeout: config.total,
            quota_headers: ProviderQuotaHeaderMapV1::canonical(),
            observer,
            connections: ConnectionTracker::default(),
            proxied: proxy.is_some(),
        })
    }

    /// Installs bounded, nonblocking host observation without replacing the client or pool.
    #[must_use]
    pub fn with_observer(mut self, observer: Arc<dyn TransportObserver>) -> Self {
        self.observer = Some(observer);
        self
    }

    /// Returns a transport for one package's quota header declaration (B7a).
    ///
    /// The returned transport shares this one's client and connection pool and differs only in
    /// which response headers it captures as quota metadata. A transport built by [`Self::new`]
    /// captures [`ProviderQuotaHeaderMapV1::canonical`], which is what a package that declares no
    /// `quota_headers` gets.
    #[must_use]
    pub fn with_quota_headers(&self, quota_headers: ProviderQuotaHeaderMapV1) -> Self {
        Self {
            client: self.client.clone(),
            total_timeout: self.total_timeout,
            quota_headers,
            observer: self.observer.clone(),
            connections: self.connections.clone(),
            proxied: self.proxied,
        }
    }
}

impl fmt::Debug for ReqwestTransportV1 {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("ReqwestTransportV1").finish_non_exhaustive()
    }
}

impl AsyncHttpTransport for ReqwestTransportV1 {
    fn execute<'a>(
        &'a self,
        request: &'a PreparedHttpRequestV1<'_>,
        remaining_timeout: Duration,
    ) -> TransportFuture<'a> {
        Box::pin(async move { self.execute_one(request, remaining_timeout).await })
    }
}

impl AsyncBinaryHttpTransport for ReqwestTransportV1 {
    fn execute_binary<'a>(
        &'a self,
        request: &'a PreparedHttpRequestV1<'_>,
        remaining_timeout: Duration,
    ) -> BinaryTransportFutureV1<'a> {
        Box::pin(async move {
            let parts = self
                .fetch_buffered(request, remaining_timeout, MAX_BINARY_RESPONSE_BODY_BYTES, None)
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

/// One buffered exchange's validated parts, before a contract type is chosen for them.
///
/// The UTF-8 and binary arms differ only in which type they hand these to and which cap bounds
/// the body, so everything up to that point — hardening, the `content-length` pre-check, the
/// ordered header reads, the streamed body read — is written once in
/// [`ReqwestTransportV1::fetch_buffered`].
pub(crate) struct BufferedPartsV1 {
    pub(crate) status: http::StatusCode,
    pub(crate) body: Vec<u8>,
    pub(crate) content_type: Option<String>,
    pub(crate) retry_after: Option<String>,
    pub(crate) provider_quota_metadata: ProviderQuotaMetadataV1,
    pub(crate) response_diagnostics: ResponseDiagnosticsV1,
    pub(crate) response_transcript: ResponseTranscriptV1,
}

impl ReqwestTransportV1 {
    async fn execute_one(
        &self,
        request: &PreparedHttpRequestV1<'_>,
        remaining_timeout: Duration,
    ) -> Result<BufferedHttpResponseV1, TransportErrorV1> {
        let parts =
            self.fetch_buffered(request, remaining_timeout, MAX_RESPONSE_BODY_BYTES, None).await?;

        BufferedHttpResponseV1::try_from_parts_with_response_metadata(
            parts.status,
            parts.body,
            parts.content_type,
            parts.retry_after,
            parts.provider_quota_metadata,
            parts.response_diagnostics,
            parts.response_transcript,
        )
    }

    /// Performs one buffered exchange and returns its validated parts.
    ///
    /// `body_cap` is the only thing the two buffered arms disagree about: the UTF-8 arm bounds a
    /// body at [`MAX_RESPONSE_BODY_BYTES`] and the binary arm at
    /// [`MAX_BINARY_RESPONSE_BODY_BYTES`]. It bounds both the declared `content-length` pre-check
    /// and the streamed read, so an oversized body is refused before it is buffered whenever the
    /// upstream declares its length, and mid-read otherwise.
    pub(crate) async fn fetch_buffered(
        &self,
        request: &PreparedHttpRequestV1<'_>,
        remaining_timeout: Duration,
        body_cap: usize,
        report: Option<&ProxyReport>,
    ) -> Result<BufferedPartsV1, TransportErrorV1> {
        let headers = assemble_headers(request)?;
        let observation = self.observer.as_ref().and_then(|observer| {
            headers
                .get("x-request-id")
                .and_then(|value| value.to_str().ok())
                .filter(|value| observation::observable_id(value))
                .map(|id| {
                    ObserveContext::new(id.to_owned(), observer.clone())
                        .with_tracker(self.connections.clone())
                })
        });
        let builder = self
            .client
            .request(request.method().clone(), request.url().clone())
            .headers(headers)
            .timeout(effective_timeout(remaining_timeout, self.total_timeout));
        let builder = if let Some(context) = observation.as_ref() {
            match request.body() {
                Some(RequestBodyRefV1::Json(body)) => builder.body(reqwest::Body::wrap(
                    ObservedBody::new(request_body(body.shared_owner()), context.clone()),
                )),
                Some(RequestBodyRefV1::Text(body)) => builder.body(reqwest::Body::wrap(
                    ObservedBody::new(request_body(body.shared_owner()), context.clone()),
                )),
                Some(RequestBodyRefV1::Multipart(body)) => builder.body(reqwest::Body::wrap(
                    ObservedBody::new(multipart_request_body(body.shared_owner()), context.clone()),
                )),
                None => builder,
            }
        } else {
            attach_body(builder, request)
        };
        let response =
            send_observed(builder, observation.clone(), report.filter(|_| self.proxied)).await?;

        if response.status().is_redirection() {
            return Err(TransportErrorV1::RedirectDenied);
        }
        if response.content_length().is_some_and(|declared| declared > body_cap as u64) {
            return Err(TransportErrorV1::ResponseBodyTooLarge);
        }

        let status = response.status();
        let content_type = response_metadata(
            response.headers(),
            header::CONTENT_TYPE,
            MAX_RESPONSE_CONTENT_TYPE_BYTES,
        )?;
        let retry_after = response_metadata(
            response.headers(),
            header::RETRY_AFTER,
            MAX_RESPONSE_RETRY_AFTER_BYTES,
        )?;
        let provider_quota_metadata =
            provider_quota_metadata(response.headers(), &self.quota_headers, request)?;
        // Every response-header read must happen before `read_bounded_body` consumes `response`:
        // past this point the upstream's `HeaderMap` is gone.
        let response_diagnostics = response_diagnostics(response.headers())?;
        let response_transcript = response_transcript(response.headers(), request);
        let body = match observation {
            Some(context) => read_bounded_body_observed(response, body_cap, Some(context)).await?,
            None => read_bounded_body(response, body_cap).await?,
        };

        Ok(BufferedPartsV1 {
            status,
            body,
            content_type,
            retry_after,
            provider_quota_metadata,
            response_diagnostics,
            response_transcript,
        })
    }
}

/// A dedicated asynchronous streaming client with provider-call policy fixed at construction.
///
/// Hardening matches the buffered transport: no proxy, no redirects, no retries, no referer, and
/// **all decompression disabled** — byte transparency is part of the streaming contract, because
/// host-side frame decoding (for example eventstream CRC checks) would break under transparent
/// decompression. The `accept` header is a host obligation through the normal `SafeHeaders`
/// path; this transport does not guess it.
///
/// Timeout wiring: the connect guard lives on the client builder; the idle guard is reqwest's
/// per-read timeout, which covers every body read await and doubles as the time-to-first-byte
/// bound during the header wait; the optional total is an outer per-request bound. A transport
/// timer that fires before headers-ready keeps the pre-stream `TRANSPORT_TIMEOUT` code. The
/// frozen mid-stream taxonomy owns no transport-timeout code, so any transport timer expiring
/// mid-stream — the idle guard, or the optional total bound — surfaces as `STREAM_IDLE_TIMEOUT`;
/// only the caller's own deadline maps to `STREAM_DEADLINE_EXCEEDED`.
///
/// The auth header value — `Authorization` for the Bearer arm, one sanctioned secret header for
/// the header-secret arm — shares one South-owned allocation that zeroizes its plaintext bytes
/// when the exchange releases its last clone, with the same coverage caveats as the buffered
/// transport.
pub struct ReqwestStreamingTransportV1 {
    client: reqwest::Client,
    total_timeout: Option<Duration>,
    quota_headers: ProviderQuotaHeaderMapV1,
    /// Built with a [`ProxyConfigV1`]: open failures are classified for [`ProxyAttemptV1`].
    proxied: bool,
}

impl ReqwestStreamingTransportV1 {
    /// Builds one streaming transport from validated stream timeouts.
    pub fn new(config: StreamTransportConfigV1) -> Result<Self, TransportErrorV1> {
        Self::build(config, None)
    }

    /// Builds one streaming transport that routes every connection through `proxy`.
    pub fn new_with_proxy(
        config: StreamTransportConfigV1,
        proxy: &ProxyConfigV1,
    ) -> Result<Self, TransportErrorV1> {
        Self::build(config, Some(proxy))
    }

    fn build(
        config: StreamTransportConfigV1,
        proxy: Option<&ProxyConfigV1>,
    ) -> Result<Self, TransportErrorV1> {
        let client = with_proxy(reqwest::Client::builder(), proxy)?
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            .referer(false)
            .no_gzip()
            .no_brotli()
            .no_deflate()
            .no_zstd()
            .connect_timeout(config.connect_timeout())
            .read_timeout(config.idle_timeout())
            .build()
            .map_err(|_| TransportErrorV1::ClientBuildFailed)?;

        Ok(Self {
            client,
            total_timeout: config.total_timeout(),
            quota_headers: ProviderQuotaHeaderMapV1::canonical(),
            proxied: proxy.is_some(),
        })
    }

    /// Returns a streaming transport for one package's quota header declaration (B7a).
    ///
    /// Shares this one's client, exactly as [`ReqwestTransportV1::with_quota_headers`] does.
    #[must_use]
    pub fn with_quota_headers(&self, quota_headers: ProviderQuotaHeaderMapV1) -> Self {
        Self {
            client: self.client.clone(),
            total_timeout: self.total_timeout,
            quota_headers,
            proxied: self.proxied,
        }
    }

    pub(crate) async fn open_one(
        &self,
        request: &PreparedHttpRequestV1<'_>,
        report: Option<&ProxyReport>,
    ) -> Result<OpenedByteStreamV1, StreamOpenErrorV1> {
        let headers = assemble_headers(request)?;
        let mut builder = attach_body(
            self.client.request(request.method().clone(), request.url().clone()).headers(headers),
            request,
        );
        if let Some(total) = self.total_timeout {
            builder = builder.timeout(total);
        }
        let response = builder.send().await.map_err(|error| {
            if let Some(report) = report.filter(|_| self.proxied)
                && let Some(failure) = proxy::classify_send_error(&error)
            {
                report.record(failure);
            }
            classify_send_error(&error)
        })?;

        if response.status().is_redirection() {
            return Err(TransportErrorV1::RedirectDenied.into());
        }
        let status = response.status();
        let content_type = response_metadata(
            response.headers(),
            header::CONTENT_TYPE,
            MAX_RESPONSE_CONTENT_TYPE_BYTES,
        )?;
        let retry_after = response_metadata(
            response.headers(),
            header::RETRY_AFTER,
            MAX_RESPONSE_RETRY_AFTER_BYTES,
        )?;
        let provider_quota_metadata =
            provider_quota_metadata(response.headers(), &self.quota_headers, request)?;
        // As in the buffered arm: read the headers while `response` still owns them, because both
        // the success and the rejection path below move it away.
        let response_diagnostics = response_diagnostics(response.headers())?;
        let response_transcript = response_transcript(response.headers(), request);
        let head = StreamingResponseHeadV1::try_from_parts_with_response_metadata(
            status,
            content_type,
            retry_after,
            provider_quota_metadata,
            response_diagnostics,
            response_transcript,
        )?;

        if status.is_success() {
            let source = ReqwestStreamSource { response, pending: Bytes::new() };
            Ok(OpenedByteStreamV1::try_new(head, Box::new(source))?)
        } else {
            let body = read_bounded_error_body(response).await;
            Err(StreamOpenErrorV1::Rejected(StreamRejectedV1::new(head, body)))
        }
    }
}

impl fmt::Debug for ReqwestStreamingTransportV1 {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("ReqwestStreamingTransportV1").finish_non_exhaustive()
    }
}

impl AsyncStreamingTransport for ReqwestStreamingTransportV1 {
    fn open<'a>(&'a self, request: &'a PreparedHttpRequestV1<'_>) -> StreamingOpenFutureV1<'a> {
        Box::pin(async move { self.open_one(request, None).await })
    }
}

/// A buffered and streaming transport pair built from one timeout configuration.
///
/// Both adopting hosts build both transports from one timeout source; this constructor removes
/// that duplication (host-prelude D3). Process-singleton policy — whether construction failure is
/// memoized as a permanent fallback — stays host-side: the hosts have genuinely different rulings
/// there, which is the signal that `OnceLock` wiring is policy, not scaffolding.
pub struct TransportPairV1 {
    /// The buffered transport, configured verbatim from the supplied timeouts.
    pub buffered: ReqwestTransportV1,
    /// The streaming transport, derived from the same timeouts (see [`Self::try_new`]).
    pub streaming: ReqwestStreamingTransportV1,
}

impl TransportPairV1 {
    /// Builds both hardened transports from one buffered timeout configuration.
    ///
    /// The buffered transport takes the configuration verbatim. The streaming transport is the
    /// production streaming shape derived from it: no total bound (a long generation is
    /// legitimate wall-clock work; legal only because the idle guard is mandatory), the same
    /// connect timeout, and the read timeout as the idle guard. A host that needs a bounded
    /// streaming total constructs [`ReqwestStreamingTransportV1`] directly instead.
    pub fn try_new(config: ReqwestTransportConfigV1) -> Result<Self, TransportErrorV1> {
        Self::build_observed(config, None, None)
    }
    /// Builds both transports routing every connection through `proxy`, otherwise as
    /// [`Self::try_new`].
    pub fn try_new_with_proxy(
        config: ReqwestTransportConfigV1,
        proxy: &ProxyConfigV1,
    ) -> Result<Self, TransportErrorV1> {
        Self::build_observed(config, None, Some(proxy))
    }
    /// Builds one pair with explicit buffered observation and unchanged client policy.
    pub fn try_new_observed(
        config: ReqwestTransportConfigV1,
        observer: Arc<dyn TransportObserver>,
    ) -> Result<Self, TransportErrorV1> {
        Self::build_observed(config, Some(observer), None)
    }
    fn build_observed(
        config: ReqwestTransportConfigV1,
        observer: Option<Arc<dyn TransportObserver>>,
        proxy: Option<&ProxyConfigV1>,
    ) -> Result<Self, TransportErrorV1> {
        let buffered = ReqwestTransportV1::build_observed(config, observer, proxy)?;
        let stream_config = StreamTransportConfigV1::try_new(
            None,
            config.connect_timeout(),
            config.read_timeout(),
        )?;
        let streaming = ReqwestStreamingTransportV1::build(stream_config, proxy)?;
        Ok(Self { buffered, streaming })
    }
}

impl fmt::Debug for TransportPairV1 {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("TransportPairV1")
            .field("buffered", &self.buffered)
            .field("streaming", &self.streaming)
            .finish()
    }
}

/// A live reqwest body wrapped as a delivery-bounded pull source.
///
/// Oversized network reads are split at [`MAX_STREAM_CHUNK_BYTES`]; the remainder stays buffered
/// in `pending`, so dropping a pull future between chunks loses nothing. Dropping the source
/// drops the reqwest response and aborts the connection.
struct ReqwestStreamSource {
    response: reqwest::Response,
    pending: Bytes,
}

impl StreamByteSourceV1 for ReqwestStreamSource {
    fn next_chunk(&mut self) -> StreamChunkFutureV1<'_> {
        Box::pin(async move {
            while self.pending.is_empty() {
                match self.response.chunk().await {
                    Ok(Some(bytes)) => self.pending = bytes,
                    Ok(None) => return None,
                    Err(error) => return Some(Err(classify_stream_read_error(&error))),
                }
            }
            let bounded = self.pending.split_to(self.pending.len().min(MAX_STREAM_CHUNK_BYTES));
            Some(StreamChunkV1::try_new(bounded))
        })
    }
}

/// Buffers a rejected exchange's error body up to [`MAX_STREAM_ERROR_BODY_BYTES`].
///
/// The body is best-effort classifier input: the head already carries the load-bearing status,
/// so a read failure or stall while draining the error body returns the bytes collected so far
/// instead of discarding the rejection.
async fn read_bounded_error_body(mut response: reqwest::Response) -> Vec<u8> {
    let mut body = Vec::new();
    while body.len() <= MAX_STREAM_ERROR_BODY_BYTES {
        match response.chunk().await {
            Ok(Some(chunk)) => body.extend_from_slice(&chunk),
            Ok(None) | Err(_) => break,
        }
    }
    body.truncate(MAX_STREAM_ERROR_BODY_BYTES);
    body
}

fn classify_stream_read_error(error: &reqwest::Error) -> StreamReadErrorV1 {
    if error.is_timeout() {
        StreamReadErrorV1::StreamIdleTimeout
    } else {
        StreamReadErrorV1::StreamReadFailed
    }
}

fn effective_timeout(remaining_timeout: Duration, total_timeout: Duration) -> Duration {
    remaining_timeout.min(total_timeout)
}

struct JsonBodyOwner(Arc<str>);

impl AsRef<[u8]> for JsonBodyOwner {
    fn as_ref(&self) -> &[u8] {
        self.0.as_bytes()
    }
}

fn request_body(owner: Arc<str>) -> Bytes {
    Bytes::from_owner(JsonBodyOwner(owner))
}

struct MultipartBodyOwner(Arc<[u8]>);

impl AsRef<[u8]> for MultipartBodyOwner {
    fn as_ref(&self) -> &[u8] {
        &self.0
    }
}

/// Shares a multipart body's contract allocation with the wire, as `request_body` does for JSON.
///
/// The sharing is what makes a 100 MiB upload affordable: the contract validated those bytes
/// once, and the transport sends the same allocation rather than a copy of it.
fn multipart_request_body(owner: Arc<[u8]>) -> Bytes {
    Bytes::from_owner(MultipartBodyOwner(owner))
}

/// Attaches the prepared request's body exactly when it has one.
///
/// A body-less GET (HTTP contract version six) has no body slot at all: nothing is attached, so
/// `reqwest` sends neither a payload nor a `content-length`, and `TRANSPORT_ADDED_HEADERS_V1`'s
/// second name is absent from that wire by construction rather than set to zero.
fn attach_body(
    builder: reqwest::RequestBuilder,
    request: &PreparedHttpRequestV1<'_>,
) -> reqwest::RequestBuilder {
    match request.body() {
        Some(RequestBodyRefV1::Json(body)) => builder.body(request_body(body.shared_owner())),
        Some(RequestBodyRefV1::Multipart(body)) => {
            builder.body(multipart_request_body(body.shared_owner()))
        }
        // A text body (HTTP contract version twelve) is held in the same `Arc<str>` owner a JSON
        // body is, so it goes to the wire through the same zero-copy path: the bytes the contract
        // bounded are the bytes sent.
        Some(RequestBodyRefV1::Text(body)) => builder.body(request_body(body.shared_owner())),
        None => builder,
    }
}

/// Every header name this transport puts on the wire that the request did not declare.
///
/// The host-signed arm makes this list load-bearing: a finalizer signs the request it was shown,
/// so anything the transport adds afterwards is a byte outside the signature. Two of the three
/// are pure functions of what the finalizer *did* see — `host` of the URL, `content-length` of
/// the body — which is why a finalizer may legally include `host` in its signed-headers list.
/// `content-length` is the one name that is conditional: a body-less GET (HTTP contract version
/// six) carries no body, so the transport attaches none and the client emits no length for it.
///
/// `accept` is the third, and it was not in the design record's promise: it arrived as a
/// `reqwest` client default, invisible until the host-signed wire fixture counted the headers on
/// a real socket. It is set explicitly here rather than left to the client so it is South's
/// constant and not a dependency's, and it is listed here so a signer can account for it. A
/// scheme that must sign the *complete* header set — rather than a chosen subset, as `SigV4`
/// does — needs this name in its calculation.
///
/// `content-type` is deliberately **not** on this list even though a multipart request puts one
/// on the wire (HTTP contract version seven), and so does a text request (version twelve). The
/// distinction this list draws is between what the
/// transport adds on its own behalf and what it emits because a request declared it: an auth
/// header is not listed either, for the same reason. A signer that must account for the complete
/// header set reads the prepared request — `content_type()` and `auth_headers()` — rather than
/// this constant, which answers only "what did the transport add that nobody asked for".
///
/// Adding a name to this list is a contract change. The wire fixture compares against it exactly,
/// so a fourth header cannot arrive quietly.
pub const TRANSPORT_ADDED_HEADERS_V1: [&str; 3] = ["accept", "content-length", "host"];

fn assemble_headers(request: &PreparedHttpRequestV1<'_>) -> Result<HeaderMap, TransportErrorV1> {
    let mut headers = HeaderMap::with_capacity(request.headers().len() + 3);

    // Explicit, not the client default: see `TRANSPORT_ADDED_HEADERS_V1`.
    headers.insert(header::ACCEPT, HeaderValue::from_static("*/*"));
    for (name, value) in request.headers().iter() {
        let name =
            HeaderName::from_bytes(name.as_bytes()).map_err(|_| TransportErrorV1::RequestFailed)?;
        let value = HeaderValue::from_str(value).map_err(|_| TransportErrorV1::RequestFailed)?;
        headers.insert(name, value);
    }

    // A body that carries its own media type is the single source of `content-type`: the
    // multipart and text request shapes refuse to carry that name in their ordinary headers, so
    // inserting the rendered value here is what puts it on the wire exactly once, and it cannot
    // disagree with the bytes because both come from what the contract validated — the boundary
    // for multipart, the closed media type for text (version twelve). The JSON and GET shapes
    // report `None` and are assembled exactly as they were before version seven — their
    // `content-type`, if any, is an ordinary header the host declared. The value is rendered
    // from a validated boundary or a closed spelling, so encoding it cannot fail; the error arm
    // exists because `HeaderValue::from_str` is fallible.
    if let Some(content_type) = request.content_type() {
        let value =
            HeaderValue::from_str(content_type).map_err(|_| TransportErrorV1::RequestFailed)?;
        headers.insert(header::CONTENT_TYPE, value);
    }

    // The sanctioned user-agent declaration is the single source of this header: the ordinary
    // channel cannot carry the name (reserved) and the client sets no default, so inserting it
    // here is what puts it on the wire exactly once. The value grammar admits only printable
    // ASCII, so encoding it cannot fail; the error arm exists because `HeaderValue::from_str` is
    // fallible, not because an accepted value can reach it.
    if let Some(user_agent) = request.user_agent() {
        let value = HeaderValue::from_str(user_agent.as_str())
            .map_err(|_| TransportErrorV1::RequestFailed)?;
        headers.insert(HeaderName::from_static("user-agent"), value);
    }

    // The Bearer and header-secret arms carry exactly one auth header: `authorization` with its
    // `Bearer ` prefix, or one sanctioned secret header with the verbatim secret; the combined
    // arm carries both. The host-signed arm carries the finalizer's diffed set — one to four.
    // Injecting only what the prepared request hands over keeps `Authorization` off the wire for
    // header-secret exchanges, and keeps a signature's headers exactly as the signer emitted
    // them.
    //
    // Every value is marked sensitive. A signature is not a credential, but it is derived from
    // one and it is the thing a log-scraping attacker would replay.
    for (auth_name, auth_value) in request.auth_headers() {
        let auth_name = HeaderName::from_bytes(auth_name.as_bytes())
            .map_err(|_| TransportErrorV1::RequestFailed)?;
        headers.insert(auth_name, auth_header_value(auth_value)?);
    }
    Ok(headers)
}

/// A South-owned auth header allocation that zeroizes its plaintext bytes on drop.
///
/// Clones made by `Bytes` and `HeaderValue` share this owner. The guarantee ends at this
/// allocation and does not cover plaintext copies inside HTTP, TLS, operating-system, or provider
/// infrastructure buffers.
struct AuthHeaderOwner {
    value: Zeroizing<Vec<u8>>,
    #[cfg(test)]
    drop_probe: Option<Arc<std::sync::atomic::AtomicBool>>,
}

impl AuthHeaderOwner {
    fn new(value: &[u8]) -> Self {
        Self {
            value: Zeroizing::new(value.to_vec()),
            #[cfg(test)]
            drop_probe: None,
        }
    }

    #[cfg(test)]
    fn new_with_drop_probe(value: &[u8], drop_probe: Arc<std::sync::atomic::AtomicBool>) -> Self {
        let mut owner = Self::new(value);
        owner.drop_probe = Some(drop_probe);
        owner
    }
}

impl AsRef<[u8]> for AuthHeaderOwner {
    fn as_ref(&self) -> &[u8] {
        self.value.as_slice()
    }
}

#[cfg(test)]
impl Drop for AuthHeaderOwner {
    fn drop(&mut self) {
        if let Some(drop_probe) = &self.drop_probe {
            drop_probe.store(true, std::sync::atomic::Ordering::SeqCst);
        }
    }
}

fn auth_header_value(value: &[u8]) -> Result<HeaderValue, TransportErrorV1> {
    auth_header_value_from_owner(AuthHeaderOwner::new(value))
}

fn auth_header_value_from_owner(owner: AuthHeaderOwner) -> Result<HeaderValue, TransportErrorV1> {
    let bytes = Bytes::from_owner(owner);
    let mut value =
        HeaderValue::from_maybe_shared(bytes).map_err(|_| TransportErrorV1::RequestFailed)?;
    value.set_sensitive(true);
    Ok(value)
}

fn response_metadata(
    headers: &HeaderMap,
    name: HeaderName,
    maximum_bytes: usize,
) -> Result<Option<String>, TransportErrorV1> {
    let values = headers.get_all(name);
    let mut values = values.iter();
    let Some(value) = values.next() else {
        return Ok(None);
    };
    if values.next().is_some() || value.as_bytes().len() > maximum_bytes {
        return Err(TransportErrorV1::ResponseMetadataInvalid);
    }
    value
        .to_str()
        .map(str::to_owned)
        .map(Some)
        .map_err(|_| TransportErrorV1::ResponseMetadataInvalid)
}

/// Captures each declared quota header into the field it feeds.
///
/// The declaration maps one header to one field and never reuses a field, so the contract's
/// duplicate check cannot trip on a well-formed map; a value that is repeated, over-long or not
/// text is dropped, as before. A name the request's package declares as a secret header is never
/// read, whatever the map says: gate ① refuses that pairing, and the transport holds it too,
/// because the transcript hides that name and quota metadata must not expose it.
fn provider_quota_metadata(
    headers: &HeaderMap,
    quota_headers: &ProviderQuotaHeaderMapV1,
    request: &PreparedHttpRequestV1<'_>,
) -> Result<ProviderQuotaMetadataV1, TransportErrorV1> {
    let secret_headers = request.headers().secret_headers();
    ProviderQuotaMetadataV1::try_from_iter(
        quota_headers.iter().filter(|(name, _)| !secret_headers.contains(name)).filter_map(
            |(name, field)| optional_quota_metadata(headers, name).map(|value| (field, value)),
        ),
    )
}

/// Collects the closed diagnostic allow-list.
///
/// Iterates [`ResponseDiagnosticFieldV1::ALL`] rather than a hand-written array, so a field added to
/// the contract is collected here without a second edit.
fn response_diagnostics(headers: &HeaderMap) -> Result<ResponseDiagnosticsV1, TransportErrorV1> {
    ResponseDiagnosticsV1::try_from_iter(ResponseDiagnosticFieldV1::ALL.into_iter().filter_map(
        |field| optional_single_header(headers, field.as_header_name()).map(|value| (field, value)),
    ))
}

/// Captures the bounded, display-only transcript of every other response header.
///
/// Deliberately total: [`ResponseTranscriptV1::capture_redacting`] drops what it may not keep and
/// records that it did, so a hostile or merely odd upstream cannot fail an otherwise good response
/// here. The request's package declaration rides along (reserved-header policy version two), so an
/// upstream that echoes a declared secret header never shows it to a reader.
fn response_transcript(
    headers: &HeaderMap,
    request: &PreparedHttpRequestV1<'_>,
) -> ResponseTranscriptV1 {
    ResponseTranscriptV1::capture_redacting(
        headers.iter().map(|(name, value)| (name.as_str(), value.to_str().ok())),
        request.headers().secret_headers(),
    )
}

/// Reads one single-valued header, dropping duplicates and over-long values.
///
/// Mirrors [`optional_quota_metadata`]'s silent-drop policy: optional response metadata degrades,
/// it never fails the exchange.
fn optional_single_header(headers: &HeaderMap, name: &str) -> Option<String> {
    let values = headers.get_all(name);
    let mut values = values.iter();
    let value = values.next()?;
    if values.next().is_some() || value.as_bytes().len() > MAX_RESPONSE_DIAGNOSTIC_VALUE_BYTES {
        return None;
    }
    value.to_str().ok().map(str::to_owned)
}

fn optional_quota_metadata(headers: &HeaderMap, name: &str) -> Option<String> {
    let values = headers.get_all(name);
    let mut values = values.iter();
    let value = values.next()?;
    if values.next().is_some() || value.as_bytes().len() > MAX_PROVIDER_QUOTA_METADATA_VALUE_BYTES {
        return None;
    }
    value.to_str().ok().map(str::to_owned)
}

async fn send_observed(
    builder: reqwest::RequestBuilder,
    observation: Option<ObserveContext>,
    report: Option<&ProxyReport>,
) -> Result<reqwest::Response, TransportErrorV1> {
    if let Some(context) = &observation {
        context.event("south_send_start");
    }
    let result = builder.send().await;
    match result {
        Ok(response) => {
            if let Some(context) = &observation {
                context.event("south_headers_ready");
                context.event("south_upstream_boundaries_unknown");
                context.connection(&response);
            }
            Ok(response)
        }
        Err(error) => {
            if let Some(context) = &observation {
                context.event("south_send_error");
            }
            if let Some(report) = report
                && let Some(failure) = proxy::classify_send_error(&error)
            {
                report.record(failure);
            }
            Err(classify_send_error(&error))
        }
    }
}
async fn read_bounded_body(
    response: reqwest::Response,
    body_cap: usize,
) -> Result<Vec<u8>, TransportErrorV1> {
    read_bounded_body_observed(response, body_cap, None).await
}
async fn read_bounded_body_observed(
    mut response: reqwest::Response,
    body_cap: usize,
    observation: Option<ObserveContext>,
) -> Result<Vec<u8>, TransportErrorV1> {
    let mut body = Vec::new();
    let mut first = true;
    loop {
        let next = response.chunk().await.map_err(|error| {
            if let Some(context) = &observation {
                context.event("south_body_error");
            }
            classify_read_error(&error)
        })?;
        let Some(chunk) = next else {
            break;
        };
        if first {
            if let Some(context) = &observation {
                context.event("south_body_first_chunk");
            }
            first = false;
        }
        let next_length =
            body.len().checked_add(chunk.len()).ok_or(TransportErrorV1::ResponseBodyTooLarge)?;
        if next_length > body_cap {
            if let Some(context) = &observation {
                context.event("south_body_rejected");
            }
            return Err(TransportErrorV1::ResponseBodyTooLarge);
        }
        body.extend_from_slice(&chunk);
    }
    if let Some(context) = &observation {
        context.event("south_body_complete");
    }
    Ok(body)
}

/// Applies the proxy policy: exactly the host's proxy, or none; never the environment's.
fn with_proxy(
    builder: reqwest::ClientBuilder,
    proxy: Option<&ProxyConfigV1>,
) -> Result<reqwest::ClientBuilder, TransportErrorV1> {
    let builder = builder.no_proxy();
    Ok(match proxy {
        Some(proxy) => builder.proxy(proxy.to_reqwest()?),
        None => builder,
    })
}

fn classify_send_error(error: &reqwest::Error) -> TransportErrorV1 {
    if error.is_timeout() {
        TransportErrorV1::TransportTimeout
    } else if error.is_connect() {
        TransportErrorV1::ConnectFailed
    } else {
        TransportErrorV1::RequestFailed
    }
}

fn classify_read_error(error: &reqwest::Error) -> TransportErrorV1 {
    if error.is_timeout() {
        TransportErrorV1::TransportTimeout
    } else {
        TransportErrorV1::ResponseReadFailed
    }
}

#[cfg(test)]
mod tests {
    use std::{
        sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
        },
        time::Duration,
    };

    use south_contracts::{JsonBodyV1, TextBodyV1, TextMediaTypeV1};

    use super::{
        AuthHeaderOwner, auth_header_value, auth_header_value_from_owner, effective_timeout,
        request_body,
    };

    #[test]
    fn auth_header_value_is_sensitive_and_redacted() {
        const SECRET_SENTINEL: &str = "sensitive-header-secret-sentinel";

        let header = auth_header_value(SECRET_SENTINEL.as_bytes())
            .expect("valid credential fixture should produce an auth header value");

        assert!(header.is_sensitive());
        assert!(!format!("{header:?}").contains(SECRET_SENTINEL));
    }

    #[test]
    fn auth_header_value_shares_and_drops_its_zeroizing_owner() {
        let dropped = Arc::new(AtomicBool::new(false));
        let owner = AuthHeaderOwner::new_with_drop_probe(
            b"owner-lifetime-secret-sentinel",
            Arc::clone(&dropped),
        );
        let owner_pointer = owner.as_ref().as_ptr();

        let header = auth_header_value_from_owner(owner)
            .expect("valid credential fixture should produce an auth header value");
        let header_clone = header.clone();

        assert_eq!(header.as_bytes().as_ptr(), owner_pointer);
        assert!(!dropped.load(Ordering::SeqCst));
        drop(header);
        assert!(!dropped.load(Ordering::SeqCst));
        drop(header_clone);
        assert!(dropped.load(Ordering::SeqCst));
    }

    #[test]
    fn effective_timeout_uses_the_smaller_explicit_budget() {
        assert_eq!(
            effective_timeout(Duration::from_secs(3), Duration::from_secs(8)),
            Duration::from_secs(3)
        );
        assert_eq!(
            effective_timeout(Duration::from_secs(8), Duration::from_secs(3)),
            Duration::from_secs(3)
        );
        assert_eq!(
            effective_timeout(Duration::from_secs(5), Duration::from_secs(5)),
            Duration::from_secs(5)
        );
    }

    #[test]
    fn request_body_keeps_the_shared_contract_allocation() {
        let contract_body = JsonBodyV1::parse(r#"{"body":"shared-owner-sentinel"}"#)
            .expect("fixture body should be valid");
        let original_pointer = contract_body.as_str().as_ptr();

        let body = request_body(contract_body.shared_owner());

        assert_eq!(body.as_ptr(), original_pointer);
        drop(contract_body);
        assert_eq!(body.as_ref(), br#"{"body":"shared-owner-sentinel"}"#);
    }

    /// HTTP contract version twelve: a text body travels in the JSON body's owner type, so it
    /// reaches the wire as the contract's own allocation rather than a copy of it.
    #[test]
    fn text_request_body_keeps_the_shared_contract_allocation() {
        const SSML: &str = "<speak>text-shared-owner-sentinel</speak>";
        let contract_body = TextBodyV1::try_new(SSML.to_owned(), TextMediaTypeV1::Ssml)
            .expect("fixture body should be valid");
        let original_pointer = contract_body.as_str().as_ptr();

        let body = request_body(contract_body.shared_owner());

        assert_eq!(body.as_ptr(), original_pointer);
        drop(contract_body);
        assert_eq!(body.as_ref(), SSML.as_bytes());
    }
}

#[cfg(test)]
mod observer_tests;
