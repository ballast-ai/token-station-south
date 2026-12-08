# Release index

This page is the concise index from repository releases to their authoritative design records.
Release records preserve historical detail; [compatibility.json](../compatibility.json), not a tag
or this index, is the authority for host adoption and verification status.

The current repository release is `0.93.1`. Records may describe a prepared but unpublished tag;
their status line remains authoritative for publication state.

## Current releases

| Release | Current capability | Records |
|---|---|---|
| `0.93.1` | Tag releases reuse the WASM archives and Gate ② reports from successful main CI on the tagged commit. Component identities and host compatibility are unchanged | [release](design/2026-12-08-release-0.93.1.md) |
| `0.93.0` | `provider-gemini` 1.8.3 and `provider-vertex` 1.5.3 read a blocked prompt (`promptFeedback.blockReason`, no candidate) instead of refusing it as a protocol error: with token counts it is an ordinary response with one empty choice finishing `content_filter`, billed from those counts; without any count it is refused as `content_policy` 400, never a zero. `provider-adapter.wit` `parse-response` states the rule; `south-component-conformance` 0.82.5, `south-provider-api` 0.66.1, and every other package takes the Q47 patch | [release](design/2026-12-07-release-0.93.0.md), [design](design/2026-12-07-gemini-blocked-prompt.md) |
| `0.92.0` | The component runtime moves to wasmtime 51.0.1 and the toolchain to rustc 1.97 (MSRV 1.97), which clears the 14 wasmtime 49 advisories (RUSTSEC-2026-0633 to 0648) and, with zstd 0.14 in the compilation cache, the three zstd advisories; no behaviour changes; `south-component-conformance` 0.82.4, and every package takes the Q47 patch because rustc writes its version into each component | [release](design/2026-12-05-release-0.92.0.md) |
| `0.91.0` | `provider-gemini` 1.8.1 and `provider-vertex` 1.5.1 send each tool's parameters schema as `parameters` when every keyword fits the typed `Schema` and as `parametersJsonSchema`, unchanged, otherwise (`exclusiveMinimum`, `$ref`, `const` and the like no longer fail the whole request), and refuse a tool whose parameters is not a JSON object; `south-component-conformance` 0.82.3, and every other package takes the Q47 patch | [release](design/2026-12-04-release-0.91.0.md), [design](design/2026-12-04-gemini-tool-parameter-schemas.md) |
| `0.90.0` | `south-transport-reqwest` builds a transport, streaming transport or transport pair through one host-configured proxy (`http`, `https`, `socks5`, `socks5h`; `ProxyConfigV1`), and `ProxyAttemptV1` reports a failure that happened while connecting through the proxy (`PROXY_CONNECT_FAILED`, `PROXY_AUTH_FAILED`) so a host can move to its next proxy; no package changes identity | [release](design/2026-12-03-release-0.90.0.md) |
| `0.89.0` | `provider-gemini` 1.8.0 and `provider-vertex` 1.5.0 declare `json_schema`: Chat `json_object` and `json_schema` response formats reach the upstream as `responseMimeType` and `responseJsonSchema`, and a `json_schema` format without an object schema is refused; `south-component-conformance` 0.82.2, and every other package takes the Q47 patch | [release](design/2026-11-30-release-0.89.0.md), [design](design/2026-11-30-gemini-structured-output.md) |
| `0.88.1` | `reference_openai_responses::usage_of` and `reference_gemini::usage_of` are public, so a host's own component applies South's usage rule rather than a copy; `south-component-conformance` 0.82.1, and every package takes the Q47 patch | [release](design/2026-11-26-release-0.88.1.md), [design](design/2026-11-26-public-usage-rules.md) |
| `0.88.0` | The Messages north codec renders each interleaved thinking block as its own stream block with its own signature (`AnthropicSseState`; `thinking_index` removed), and decodes Claude replay markers when the host opts in (`chat_request_from_anthropic_messages_with`); no package changes identity | [release](design/2026-11-25-release-0.88.0.md), [design](design/2026-11-25-messages-codec-thinking-blocks-and-replay-markers.md) |
| `0.87.1` | The family catalog covers every world: entries for the 13 speech, 13 image and 4 embeddings families (still optional in `south.family-catalog.v1`); data only, no package changes identity | [release](design/2026-11-25-release-0.87.1.md), [design](design/2026-11-24-family-catalog.md) |
| `0.87.0` | `served_models` takes `exclude_suffixes` (`south-provider-api` 0.66.0) and `speech-qwen` 1.4.0 excludes Model Studio's `*-realtime` ids; `speech-qwen` serves `qwen-audio-3.1-tts-flash` billed by tokens; `speech-vertex` 1.3.0 serves Gemini 3.8 Flash and Flash-Lite TTS and the `us` / `eu` multi-region hosts; every other package takes the Q47 patch; component lockfiles take `url` 2.5.9 | [release](design/2026-11-24-release-0.87.0.md), [design](design/2026-11-24-tts-flash-gemini38-exclusions.md) |
| `0.86.0` | The family catalog (`south.family-catalog.v1`, `family-catalog-<tag>.json`): a zh-CN / en display name, description, group and (task families) modality for every provider and task v2 family, read by `south_core::FamilyCatalogV1`; the release refuses a catalog that disagrees with its packages; no package changes identity | [release](design/2026-11-24-release-0.86.0.md), [design](design/2026-11-24-family-catalog.md) |
| `0.85.1` | A tool call the output cap cut off reaches a Chat client with its partial arguments under `length`: the Chat codec renders them only under that reason, and `provider-openai-responses` 1.7.0 keeps `length` on an `incomplete` answer; every other package takes the Q47 patch | [release](design/2026-11-19-release-0.85.1.md), [design](design/2026-11-19-truncated-tool-call-arguments.md) |
| `0.85.0` | Host-side provider quota metadata normalization: `south-core` turns a package's quota metadata into limit, remaining and reset instant (`normalize_provider_quota_v1`); no package changes identity | [release](design/2026-11-16-release-0.85.0.md), [design](design/2026-11-16-provider-quota-normalization.md) |
| `0.84.0` | Model Studio speech: `speech-qwen` 1.3.0 adds the SpeechSynthesizer family (Qwen-Audio-TTS and CosyVoice) and `speech-minimax` 1.2.0 the Model Studio-hosted MiniMax family; it also carries 0.83.1, which was never tagged | [release](design/2026-11-12-release-0.84.0.md), [design](design/2026-11-10-speech-bailian-synthesizer-and-minimax.md) |
| `0.83.1` | The SSE stream parsers (`provider-openai-compatible`, `provider-anthropic`, `provider-gemini`, `provider-vertex`, `provider-openai-responses`) report the first error of a stream in byte order, whatever the chunking (`SseSplitterV1::push` returns the frames before a refusal); the fuzz job reports every finding and a failing scheduled run opens an issue; merged but never tagged; carried by 0.84.0 | [Release 0.83.1](design/2026-11-04-release-0.83.1.md), [stream parser first error](design/2026-11-04-stream-parser-first-error.md) |
| `0.83.0` | A family can declare client headers whose meaning does not depend on the body (`forwarded_client_policy_headers`), so a host forwards them on rebuilt requests too; `bailian-openai-compatible` declares its content inspection header; prepared as recorded, with publication and host re-pin not recorded here | [Release 0.83.0](design/2026-11-01-release-0.83.0.md), [client policy headers](design/2026-10-31-client-policy-headers.md) |
| `0.82.0` | The SSE-bodied provider parsers (`provider-openai-compatible`, `provider-anthropic`, `provider-gemini`, `provider-vertex`) split frames with `SseSplitterV1`, so a frame closed on a lone-CR blank line is read at once instead of dropped at the end of the stream; the messages pass-through suite moves to version 4; prepared as recorded, with publication and host re-pin separate | [release](design/2026-10-31-release-0.82.0.md) |
| `0.81.0` | Every task, image and speech family declares the upstream models it serves (`served_models`), the Veo and Vertex Omni families the request fields a host must pre-fetch (`required_prefetch`), and `task-veo-v2` reports a `content_policy` failure category (task contract 9); prepared as recorded, with publication and host re-pin separate | [release](design/2026-10-29-release-0.81.0.md), [design](design/2026-10-28-served-models-prefetch-and-failure-category.md) |
| `0.80.0` | `task-veo-v2` reports the client's resolution spelling, `speech-openai-compatible` and `speech-xai` ask for `verbose_json` on durationless transcription formats so the host bills measured seconds, and `host_signed` `emits` is documented as a ceiling; prepared as recorded, with publication and host re-pin separate | [release](design/2026-10-28-release-0.80.0.md) |
| `0.79.0` | `image-qwen` reports a resolution tier word so the host prices Qwen-Image input images from the tier price table, and `provider-openai-responses` refuses a non-empty `stop` instead of dropping it; prepared as recorded, with publication and host re-pin separate | [release](design/2026-10-28-release-0.79.0.md) |
| `0.78.0` | A placeholder signature on a replayed Gemini tool call that carries none, so clients that cannot carry the signature still work on Gemini 3; prepared as recorded, with publication and host re-pin separate | [release](design/2026-10-27-release-0.78.0.md), [design](design/2026-10-27-gemini-placeholder-signature.md) |
| `0.77.0` | Gemini 3 tool-call signatures through the canonical IR (kernel protocol 0.7.0) and the Chat Completions wire, and parallel Gemini tool results in one turn; prepared as recorded, with publication and host re-pin separate | [release](design/2026-10-26-release-0.77.0.md), [design](design/2026-10-26-gemini-tool-call-signatures.md) |
| `0.76.0` | Bailian bounded reasoning caps, Qwen ASR, and Wan media tasks; prepared as recorded, with publication and host re-pin separate | [release](design/2026-10-21-release-0.76.0.md), [reasoning cap](design/2026-10-21-bailian-thinking-cap.md), [Qwen ASR](design/2026-10-21-speech-qwen-asr.md), [Wan media](design/2026-10-21-bailian-wan-media.md) |
| `0.75.0` | Kiro inline image input; publication and host re-pin remain separate as recorded | [release](design/2026-10-19-release-0.75.0.md), [design](design/2026-10-19-kiro-image-input.md) |
| `0.74.0` | Family model parameters, credential attributes, and the task-v2 value channel | [release](design/2026-10-18-release-0.74.0.md), [model parameters](design/2026-10-18-family-model-parameters.md), [value channel](design/2026-10-18-section-attributes-and-task-values.md) |
| `0.73.1` | Messages pass-through delivery-suite correction | [release](design/2026-10-18-release-0.73.1.md) |
| `0.73.0` | Messages pass-through, forwarded client headers, and count-tokens declarations | [release](design/2026-10-17-release-0.73.0.md), [design](design/2026-10-17-messages-passthrough-and-count-tokens.md) |
| `0.72.0` | Explicit Bailian cache-read accounting | [release](design/2026-10-17-release-0.72.0.md), [design](design/2026-10-17-explicit-cache-reads.md) |
| `0.71.0` | Vertex credentials declared by task packages | [release](design/2026-10-16-release-0.71.0.md), [design](design/2026-10-16-task-vertex-credentials.md) |
| `0.70.0` | Kimi Code provider family and OpenAI-compatible image package | [release](design/2026-10-16-release-0.70.0.md) |
| `0.69.0` | GLM Coding Messages behavior and shared component build target | [release](design/2026-10-16-release-0.69.0.md) |
| `0.68.0` | OpenAI-compatible T9 request follow-ups | [release](design/2026-10-16-release-0.68.0.md) |
| `0.67.0` | Azure speech families, Vertex polling correction, and immutable request headers | [release](design/2026-10-15-release-0.67.0.md) |
| `0.66.0` | Additional provider, task, image, and speech packages migrated from native hosts | [release](design/2026-10-15-release-0.66.0.md) |
| `0.65.0` | Speech packages and speech/media contract completion | [release](design/2026-10-15-release-0.65.0.md) |
| `0.64.0` | Speech world groundwork and task immutable paths | [release](design/2026-10-14-release-0.64.0.md) |
| `0.63.0` | Vertex image package and task poll-interval declaration | [release](design/2026-10-14-release-0.63.0.md) |
| `0.62.0` | Kiro provider and Gemini Omni task packages | [release](design/2026-10-14-release-0.62.0.md) |
| `0.61.0` | Ideogram image package and north-codec stream rendering | [release](design/2026-10-13-release-0.61.0.md) |
| `0.60.0` | Stability image package and GenerateContent pass-through | [release](design/2026-10-13-release-0.60.0.md) |
| `0.59.0` | Gemini image package and media contract 2 | [release](design/2026-10-13-release-0.59.0.md) |
| `0.58.0` | MiniMax and Qwen image packages | [release](design/2026-10-13-release-0.58.0.md) |
| `0.57.0` | Kernel canonical-IR update and provider request coverage | [release](design/2026-10-12-release-0.57.0.md), [kernel design](design/2026-10-12-kc1-canonical-ir-4-south.md) |
| `0.56.0` | Responses Codex family and request fields | [release](design/2026-10-12-release-0.56.0.md), [request design](design/2026-10-12-responses-r3-codex-and-request-fields.md) |
| `0.55.0` | Responses reasoning replay and pass-through delivery | [release](design/2026-10-12-release-0.55.0.md) |
| `0.54.0` | OpenAI Responses component and host credential-arm evidence | [release](design/2026-10-10-release-0.54.0.md) |
| `0.53.0` | Host-only bounded SSE grammar | [release](design/2026-10-10-release-0.53.0.md) |
| `0.52.0` | Image and media worlds | [release](design/2026-10-10-release-0.52.0.md) |
| `0.51.1` | Runtime recovery after guest traps | [release](design/2026-10-09-release-0.51.1.md) |
| `0.51.0` | Inline media for embeddings | [release](design/2026-10-09-release-0.51.0.md) |
| `0.50.0` | Model catalog and independent guest-linked crate versions | [release](design/2026-10-08-release-0.50.0.md) |
| `0.49.0` | Terminal-chunk Gemini stream usage | [release](design/2026-10-08-release-0.49.0.md) |
| `0.48.0` | Embeddings value channel and Vertex embeddings | [release](design/2026-10-08-release-0.48.0.md) |
| `0.47.0` | Embeddings adapter world | [release](design/2026-10-08-release-0.47.0.md) |
| `0.46.0` | Kernel re-pin, combined auth, and declared value channel | [kernel record](design/2026-10-08-kernel-repin-protocol-0.5.0.md) |
| `0.43.0`–`0.45.0` | Host-zero-vendor package, credential, runtime-floor, signing, and framing boundaries | [boundary record](design/2026-09-30-host-zero-vendor-boundary.md) |
| `0.40.0`–`0.42.0` | Usage partitioning and Claude model dialect refinements | [Claude dialect](design/2026-09-29-claude-model-dialect.md) |
| `0.39.0` | Claude reasoning replay | [release](design/2026-09-29-release-0.39.0.md) |
| `0.37.0` | Responses north codec | [release](design/2026-09-28-release-0.37.0.md), [design](design/2026-09-28-responses-north-codec.md), [validation](design/2026-09-28-responses-north-codec-validation.md) |
| `0.32.0`–`0.36.0` | Runtime and package behavior updates without a new world | [task artifact role](design/2026-09-28-task-contract-v7-artifact-role.md), [task facts](design/2026-09-27-task-contract-v6-facts.md) |
| `0.31.0` | Bailian task component | [release](design/2026-09-20-release-0.31.0.md), [component](design/2026-09-20-bailian-video-task-component.md) |
| `0.30.0` | MiniMax task component and estimate facts | [release](design/2026-09-20-release-0.30.0-minimax.md), [component](design/2026-09-20-minimax-v1-task-component.md), [facts](design/2026-09-20-minimax-h3-estimate-facts.md) |
| `0.29.0` | Task adapter v2 and request estimates | [release](design/2026-09-20-release-0.29.0.md), [candidate](design/2026-09-20-task-adapter-v2-candidate.md), [estimate](design/2026-09-20-task-request-estimate.md) |

## Design record index

These records were directly referenced by the former landing-page history. They remain the source
for detailed decisions; this index intentionally does not repeat their narratives.

- Foundations: [repository bootstrap](design/2026-08-16-repository-bootstrap.md),
  [minimal provider call](design/2026-08-16-minimal-provider-call.md),
  [streaming](design/2026-08-17-streaming-provider-call.md),
  [community compatibility](design/2026-08-17-community-host-compatibility-release.md), and
  [quota metadata](design/2026-08-17-provider-quota-response-metadata.md).
- Request security: [header-secret auth](design/2026-08-17-header-secret-auth.md),
  [controlled query](design/2026-08-18-controlled-query-support.md),
  [controlled user agent](design/2026-08-20-controlled-user-agent.md),
  [host prelude](design/2026-08-20-host-prelude.md), and
  [host-signed finalizer](design/2026-08-20-host-signed-request-finalizer.md).
- Component platform: [canonical IR inventory](design/2026-08-21-canonical-ir-inventory.md),
  [provider API promotion](design/2026-08-21-provider-api-promotion.md),
  [component conformance](design/2026-08-21-component-conformance.md),
  [provider runtime](design/2026-08-21-provider-runtime.md), and
  [released artifacts](design/2026-09-10-released-component-artifacts.md).
- Provider references: [OpenAI-compatible parity](design/2026-08-21-openai-compat-host-parity.md),
  [Anthropic](design/2026-08-22-anthropic-provider-component.md),
  [Gemini](design/2026-08-22-gemini-provider-component.md),
  [unmappable-block refusal](design/2026-08-23-renderer-refusal-for-unmappable-blocks.md),
  [Responses upstream](design/2026-09-30-openai-responses-upstream-component.md), and
  [Responses replay](design/2026-10-11-responses-reasoning-replay-and-passthrough-suite.md).
- World definitions: [task vocabulary](design/2026-08-27-task-adapter-vocabulary.md),
  [multi-world manifests](design/2026-08-27-manifest-schema-beyond-one-world.md),
  [embeddings](design/2026-09-30-embeddings-contract.md),
  [image](design/2026-09-30-image-world.md),
  [speech](design/2026-09-30-speech-world.md), and
  [shared task core](design/2026-09-20-shared-task-core.md).
- Media packages: [MiniMax and Qwen image](design/2026-10-12-image-i3-1-minimax-and-qwen.md),
  [Gemini image](design/2026-10-13-image-i3-2-gemini.md),
  [Vertex image](design/2026-10-13-image-i3-3-vertex.md),
  [Stability image](design/2026-10-13-image-i3-4-stability.md),
  [Ideogram image](design/2026-10-13-image-i3-5-ideogram.md), and
  [Veo Vertex task](design/2026-10-15-veo-vertex-task-component.md).
- Speech packages: [V3-1](design/2026-10-14-speech-v3-1-tts.md),
  [V3-2](design/2026-10-14-speech-v3-2-tts.md),
  [V3-3](design/2026-10-14-speech-v3-3-asr.md), and
  [V4](design/2026-10-15-speech-v4-tts.md).
- Host and codec details: [north-codec render gaps](design/2026-09-30-north-codec-render-gaps.md),
  [GenerateContent pass-through](design/2026-10-14-generate-content-request-passthrough.md),
  [Kiro provider](design/2026-09-30-kiro-provider-component.md),
  [Omni task](design/2026-10-01-omni-task-component.md),
  [task poll interval](design/2026-10-14-task-min-poll-interval.md), and
  [task immutable paths](design/2026-10-14-task-minimax-immutable-paths.md).
