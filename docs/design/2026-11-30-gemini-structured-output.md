# Structured output on the Gemini `:generateContent` text wire

Status: implemented in #368 (`6ec7fd0c`); released in 0.89.0.

Date: 2026-11-30

Baseline: south `origin/main` after v0.88.1 (`33ae985e`).

Origin: Token Station production, 2026-11-30. A Chat Completions request with
`response_format: {"type": "json_schema", …}` to a `vertex-ai` row was refused before admission
(host refusal R15: "the request needs the 'json_schema' capability, which the component package
does not declare"). The refusal was correct: `provider-vertex` does not declare `json_schema`,
because the shared request body never translated it.

## 1. Problem

`provider-gemini` and `provider-vertex` build their request body with one shared function,
`gemini_text::body_of`. It writes `temperature`, `topP`, `maxOutputTokens`, `topK` and
`stopSequences` into `generationConfig` and never reads `ChatRequest::response_format`. So:

- `json_schema` is not declared, and a host that checks declared capabilities refuses the request
  (`gemini_conformance_v1.rs` says so: "the dialect's structured-output knob is not translated
  yet, so it is not claimed").
- `json_object` needs no declared capability, so it passes the host and is then **dropped without
  a word**. The caller asked for JSON, the upstream answers free text, and the call is billed. That
  is worse than the refusal: nothing tells the caller the request was not honoured.

Both Google upstreams support structured output on `:generateContent`.

## 2. Upstream facts

Read on 2026-11-30.

- **Gemini API.** The structured-output guide (generateContent variant,
  `https://aistudio.google.com/docs/structured-output.md?generate-content=true`) sets
  `generationConfig.responseMimeType: "application/json"` and `generationConfig.responseJsonSchema`
  to a JSON Schema in every SDK example. Its REST examples use a newer object,
  `generationConfig.responseFormat.text: {mimeType: "APPLICATION_JSON", schema}`. The API reference
  (`https://aistudio.google.com/api-reference/generate-content.md`) documents both
  `responseMimeType` (`application/json`: "JSON response in the response candidates") and
  `responseJsonSchema`, and does not mark them deprecated. The guide lists Gemini 2.0, 2.5, 3.x and
  4 models as supporting structured output; Gemini 2.0 needs an explicit `propertyOrdering`. It
  documents the JSON Schema subset it enforces and says unenforced keywords (`minLength`,
  `maxLength`, `minProperties`, …) are stripped rather than refused, and that a schema too complex
  to compile is refused with `400 INVALID_ARGUMENT`.
- **Vertex AI.** The REST `GenerationConfig` reference (last updated 2026-11-13) documents
  `responseMimeType`, `responseSchema` (an OpenAPI 3.0 subset) and `responseJsonSchema` ("When
  this field is set, responseSchema must be omitted and responseMimeType must be set to
  application/json"). All three are marked "Deprecated: Use responseFormat instead". Vertex's
  `responseFormat` is an **array** of `ResponseFormat` objects; the Gemini API's is a single object.
  The Vertex structured-output guide (last updated 2026-11-24) still uses `responseMimeType` with
  `responseSchema` in its examples.

So `responseMimeType` with `responseJsonSchema` is the one spelling both upstreams accept today
with the same shape, and it takes the caller's JSON Schema as is. `responseSchema` would need a
lossy JSON Schema → OpenAPI conversion. The two `responseFormat` spellings differ between the
upstreams, and the Vertex one is new.

Not verified against a live upstream here; Token Station checks it after its re-pin, as with the
other Google packages.

## 3. Decision

`gemini_text::body_of` reads `response_format` (both packages, one implementation):

| IR `response_format` | `generationConfig` |
| --- | --- |
| absent, `text` | nothing (the upstream default is text) |
| `json_object` | `responseMimeType: "application/json"` |
| `json_schema` with an object `schema` | `responseMimeType: "application/json"`, `responseJsonSchema`: that `schema`, unchanged |
| `json_schema` that is not an object, or whose `schema` is missing or not an object | refused: `capability`, 400 |

- **D1 — one spelling for both packages.** `responseMimeType` + `responseJsonSchema`, for the
  reasons in §2. `vertex_conformance_v1` keeps holding the two packages to the same body for every
  `fixtures-gemini` case. If Vertex stops accepting the deprecated fields, the Vertex body moves to
  its `responseFormat[]` and the two bodies split; that is a later record.
- **D2 — the schema goes through unchanged.** The package does not prune or rewrite keywords. The
  upstream already strips the keywords it does not enforce and refuses a schema it cannot compile,
  and that 400 reaches the caller through the existing error path. Rewriting the schema here would
  only make the package's idea of the supported subset drift from the upstream's.
- **D3 — `name`, `description` and `strict` are not sent.** The wire has no slot for them. Decoding
  under `responseJsonSchema` is always constrained, so `strict: false` gets output that is at least
  as strict as asked; `strict: true` is what the upstream does anyway. `name` and `description` only
  label the format for the OpenAI model.
- **D4 — a `json_schema` without an object schema is refused, not downgraded.** Sending only
  `responseMimeType` would quietly turn a schema request into JSON mode. The Responses codec already
  refuses a non-object `text.format.schema`; the Chat codec does not check, so the package does.
- **D5 — tools are not restricted.** The Gemini API documents structured output combined with
  function calling as a preview for Gemini 3 and later. A model that cannot combine them answers
  4xx, which the host passes on.
- **D6 — both manifests declare `json_schema`.** It is in `PROVIDER_CAPABILITIES` since 0.17.0, so
  no runtime refuses the declaration and neither package's `south_runtime` (0.77.0) moves.
  `provider-gemini` 1.7.9 → 1.8.0 and `provider-vertex` 1.4.9 → 1.5.0: a new capability, so the
  minor.

`json_object` keeps its OpenAI meaning: the caller still has to ask for JSON in the prompt. The
Vertex reference says the same of `application/json` without a schema ("The model needs to be
prompted to output the appropriate response type").

## 4. Non-goals

- Anthropic Messages `output_format`. The Messages codec does not carry it into the IR, so no
  package sees it; that is a codec question for all families.
- The `/v1beta` pass-through. There the client's own `generationConfig` reaches the upstream byte
  for byte. The only change it sees is that a host checking declared capabilities now admits a
  client body with `responseSchema` or `responseJsonSchema`.
- `text/x.enum` and `responseSchema`. The IR has no enum format, and `responseJsonSchema` covers the
  schema case.

## 5. Compatibility

- Behaviour: requests with `json_object` or `json_schema` now carry structured-output fields to both
  upstreams; a `json_schema` without an object schema is now refused instead of having its format
  dropped. Requests without `response_format`, or with `text`, are byte-for-byte unchanged.
- Manifests: `provider-gemini` and `provider-vertex` add `json_schema` to `capabilities`.
- Public API: unchanged.
- Package identities: every one changes (§7).

## 6. Tests

Written first and seen to fail on the current body:

- `fixtures-gemini`: `provider.request.json-object-sets-the-response-mime-type`,
  `provider.request.json-schema-is-sent-as-response-json-schema` (with tools and sampling, so the
  structured-output keys sit beside the existing `generationConfig` keys) and
  `provider.request.json-schema-without-an-object-schema-is-refused`.
  `vertex_conformance_v1::everything_but_the_route_and_the_auth_is_the_gemini_package` holds the
  Vertex body to the same three.
- `fixtures-vertex`: `provider.request.json-schema-is-sent-as-response-json-schema`, so the Vertex
  pack itself exercises the capability it declares.
- `gemini_conformance_v1` and `vertex_conformance_v1`: the manifests declare `json_schema`, and the
  pack-coverage lists name the new cases.

## 7. The round

A change to `south-component-conformance/src` enters every `component.wasm` (CONTRIBUTING, "The
crates every component links carry their own versions"; boundary record §13.12, §16 Q47):

- `south-component-conformance` 0.82.1 → 0.82.2: no public API changes, so the patch.
- `provider-gemini` and `provider-vertex` take the minor (D6). The other 39 official packages take
  the Q47 patch: manifest, `Cargo.toml`, `Cargo.lock`, and the version literal its reference
  reports. No runtime, contract or kernel tuple moves.
- The requirements on the crate, the fuzz and synthetic-speech guest lockfiles and
  `ARCHITECTURE.md` follow.
- `structured_output_retires_every_published_0881_package_identity` pins the round. The 0.88.1
  round test now only refuses its identities. The tests that pin one package's version follow.

## 8. Release note

- `provider-gemini` 1.8.0 and `provider-vertex` 1.5.0 declare `json_schema`. Chat `json_object` and
  `json_schema` response formats reach the upstream as `responseMimeType` and
  `responseJsonSchema`; before this, `json_schema` was not declared and `json_object` was dropped.
