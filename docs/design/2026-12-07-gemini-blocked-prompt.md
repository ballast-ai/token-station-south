# A blocked prompt on the Gemini `:generateContent` text wire

Status: Q1–Q3 decided as recommended (lv, 2026-12-07); Q4 raised during implementation, awaiting
confirmation. Phase 1 (non-streaming) implemented on branch `fix/gemini-input-block`. Not released.

Date: 2026-12-07

Baseline: south `origin/main` at v0.92.0 (`037eae53`).

Origin: Token Station production. Between 2026-11-25 15:10 and 17:35 (UTC+8) 23 requests from one user to
`gcp/gemini-3.1-pro-preview` on a `vertex-ai` row were answered HTTP 200 with `promptFeedback.blockReason`
and no candidate. `provider-vertex` refused each as `provider_protocol_error` ("the upstream 2xx response
has no candidates"); the host answered 502 and parked each settlement for review at its full authorized
bound. Server requirement record: `token-station-server` `docs/plans/` (blocked-prompt settlement and
budget holds, item R1).

## 1. Problem

`gemini_text::parse_response`, shared by `provider-gemini` and `provider-vertex`, requires a first
candidate before it looks at anything else. A blocked prompt has none, so a refusal the upstream
signalled in a structured field is reported as the upstream breaking its protocol. Two consequences:

- The caller sees 502, which reads as a gateway or upstream fault, and cannot tell its prompt was
  refused.
- Where the upstream did report the prompt's token counts, the counts are discarded and the host cannot
  settle; every such request waits for manual review.

`ProviderProtocolError` is also "retriable elsewhere" in the catalog. Hosts do not retry after a 2xx, so
no request was resent, but the code is the wrong one for a content refusal.

## 2. Upstream facts

Read on 2026-12-07.

- Gemini API reference (`GenerateContentResponse.promptFeedback.blockReason`): "If set, the prompt was
  blocked and no candidates are returned." Enum `BlockReason`: `BLOCK_REASON_UNSPECIFIED` ("Default
  value. This value is unused."), `SAFETY`, `OTHER`, `BLOCKLIST`, `PROHIBITED_CONTENT`, `IMAGE_SAFETY`.
- Vertex reference (`GenerateContentResponse`): `PromptFeedback` has `blockReason` (enum
  `BlockedReason`), `safetyRatings[]`, `blockReasonMessage`. It is "sent only in the first stream chunk
  and only if no candidates were generated due to content violations." Enum: `BLOCKED_REASON_UNSPECIFIED`,
  `SAFETY`, `OTHER`, `BLOCKLIST`, `PROHIBITED_CONTENT`, `MODEL_ARMOR`, `IMAGE_SAFETY`, `JAILBREAK`.
- Vertex safety-filter guide: "If a prompt is blocked, `promptFeedback` contains a `blockReason`." "If a
  prompt is not blocked, `promptFeedback` is empty." Its unsafe-prompt table lists `PROHIBITED_CONTENT`,
  `BLOCKED_REASON_UNSPECIFIED` and `OTHER`, each with an example of this shape:
  `{"promptFeedback": {"blockReason": "PROHIBITED_CONTENT"}, "usageMetadata": {"promptTokenCount": 7,
  "totalTokenCount": 7}}`.
- Production (2026-11-25, one retained body): `promptFeedback.blockReason` present, no `candidates`,
  `usageMetadata` holding only `trafficType`.

Neither reference says whether a blocked prompt is billed. A response with counts is the upstream's own
report; a response without them says nothing about cost.

## 3. Decision

A blocked prompt is recognised by structure only: `promptFeedback.blockReason` is a non-empty string,
and `candidates` is absent, `null` or an empty list. HTTP 200, a missing candidate, an empty
`promptFeedback`, a non-string reason or an error message alone are not a signal and keep today's
protocol error. A candidates value that is not a list is malformed and keeps the protocol error. A
response that has a candidate is read as today whatever `promptFeedback` says.

Then:

| Usage in the body | Result |
|---|---|
| Counts that pass `usage_of` | A response with one choice: no content, no tool call, finish `content_filter`, usage as reported (an explicit zero report included). |
| No `usageMetadata`, `null`, or an object holding none of the token counts (`trafficType` alone) | `content_policy`, 400, message "the upstream blocked the prompt and reported no token usage", `provider_message` `blockReason <value>`. |
| Counts present but wrong (non-integer, total that does not add up, …) | The protocol error `usage_of` reports, as today. |

Neither result carries `blockReasonMessage` or other upstream free text, or any prompt content.

The `content_policy` result extends the `parse-response` contract: until now a 2xx without usage was
always `provider_protocol_error`. `provider-adapter.wit` now says that a 2xx carrying the upstream's own
structured content refusal but no usage is `content_policy`, which a host must neither settle at zero nor
retry elsewhere, and keeps for review. `ContentPolicy` is already not retriable in the catalog. Gate ②'s
`UsageNeverDefaulted` is unchanged: it still requires a protocol error when the usage of an ordinary
response is deleted, and the blocked-prompt fixtures carry no `usage_pointer` sidecar.

## 4. Scope

Phase 1 is the non-streaming response. A stream whose first chunk is a blocked prompt still yields no
event and no terminal, and the host refuses it for want of usage evidence as before; a test pins that so
the change is deliberate when streaming is taken up. A blocked answer (a candidate with a safety finish)
is unchanged and keeps its reported usage, output included.

## 5. Questions

- Q1 (client-visible result). Counts: an ordinary `content_filter` answer; no counts: `content_policy`
  400. Decided as recommended (lv, 2026-12-07).
- Q2 (signal). Decided (lv, 2026-12-07) as "a non-empty reason other than the unspecified value".
- Q3 (streaming). Phase 1 pins today's behaviour only. Decided as recommended (lv, 2026-12-07).
- Q4 (raised during implementation). Vertex's own guide lists `BLOCKED_REASON_UNSPECIFIED` as a reason a
  prompt was blocked and gives an example of it, so excluding the unspecified value (Q2) would leave real
  blocks as protocol errors. The implementation accepts any non-empty reason. Excluding the two
  unspecified spellings again is a one-line change. Awaiting confirmation.

## 6. Verification

- `tests/gemini_reference_v1.rs`: counts (seven reasons including both unspecified spellings and an
  undocumented one, three candidate shapes, an explicit zero), no counts (four usage shapes, the
  production shape among them, and an empty candidate list), wrong counts (six shapes), no structured
  reason (six feedback shapes × two usage shapes, and a non-list candidates value), a candidate beside a
  reason, a blocked answer with output usage, and the stream pin. Each of five predicates was mutated
  once and one test went red; the source was restored byte for byte.
- Gate ② fixtures, in both `fixtures-gemini` and `fixtures-vertex`: one blocked prompt with counts, one
  in the production shape.
- Live check after release: none can be provoked on purpose without sending a prompt the upstream blocks;
  the host verifies against the next production occurrence.
