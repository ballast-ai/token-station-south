//! Repository-level checks over the official component packages.
//!
//! Neither fact here is a gate ① or ② property. Gate ① compares a package
//! manifest against the identity a component *reports*, and nothing reports
//! either number below, so without this file they are declarations that no
//! assertion ever reads.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use south_provider_api::{CompatibilityMismatchV2, ComponentManifestV1, compatibility_admits};

#[path = "support/host_range.rs"]
mod host_range;

/// The official components this repository ships. Named, so that an empty or
/// mistyped scan below cannot pass over nothing.
const OFFICIAL_COMPONENTS: [&str; 41] = [
    "embeddings-gemini",
    "embeddings-openai-compatible",
    "embeddings-vertex",
    "image-azure",
    "image-gemini",
    "image-ideogram",
    "image-minimax",
    "image-openai-compatible",
    "image-qwen",
    "image-reve",
    "image-stability",
    "image-vertex",
    "image-xai",
    "provider-anthropic",
    "provider-anthropic-bedrock-invoke",
    "provider-bedrock-converse",
    "provider-bedrock-converse-bearer",
    "provider-gemini",
    "provider-kiro",
    "provider-openai-compatible",
    "provider-openai-responses",
    "provider-vertex",
    "speech-azure",
    "speech-elevenlabs",
    "speech-groq",
    "speech-mimo",
    "speech-minimax",
    "speech-openai-compatible",
    "speech-qwen",
    "speech-vertex",
    "speech-xai",
    "task-kling",
    "task-kling-v2",
    "task-minimax-v2",
    "task-bailian-v2",
    "task-xai-v2",
    "task-byteplus-v2",
    "task-veo-v2",
    "task-wan-image-v2",
    "task-gmi-image-v2",
    "task-gemini-omni-v2",
];

/// Official packages that no release up to 0.69.0 published: a Q47 round taken before them cannot
/// name them. `image-openai-compatible` starts at 1.0.0 in the 0.70.0 cycle, after the cycle's
/// round (`kimi_code_retires_every_published_069_package_identity`).
const UNPUBLISHED_BY_069: [&str; 1] = ["image-openai-compatible"];

/// The official packages a round up to and including the 0.70.0 cycle's covers.
fn published_with_069() -> BTreeSet<&'static str> {
    OFFICIAL_COMPONENTS.into_iter().filter(|name| !UNPUBLISHED_BY_069.contains(name)).collect()
}

fn repo_root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().and_then(Path::parent).expect("repo root")
}

/// Every directory under `components/` carrying a package manifest. Scanned
/// rather than listed, so a component added later is covered on the day it
/// lands instead of the day someone remembers this file. A manifest without its
/// guest crate is not a shipped package, and the first check below fails on it.
fn shipped_packages() -> Vec<PathBuf> {
    let mut packages: Vec<PathBuf> = std::fs::read_dir(repo_root().join("components"))
        .expect("the components directory reads")
        .map(|entry| entry.expect("the directory entry reads").path())
        .filter(|path| path.join("manifest.json").is_file())
        .collect();
    packages.sort();
    packages
}

/// The `version` of a crate manifest's `[package]` table.
///
/// Scoped to that table on purpose. A substring search for `version = "x"`
/// over the whole file would also accept the line of a dependency that
/// happens to be pinned at the same number, which is a check that passes for
/// the wrong reason.
fn package_version(cargo_toml: &str) -> &str {
    cargo_toml
        .lines()
        .skip_while(|line| line.trim() != "[package]")
        .skip(1)
        .take_while(|line| !line.trim_start().starts_with('['))
        .find_map(|line| line.trim().strip_prefix("version = \""))
        .and_then(|value| value.strip_suffix('"'))
        .expect("the crate manifest declares a package version")
}

/// A component's version is written twice — in its crate manifest and in its
/// package manifest — and nothing recomputes one from the other.
///
/// Gate ① cannot close this: it checks the package manifest against the
/// identity the component *reports*, and that identity comes from the
/// reference implementation, never from the crate manifest. So the two files
/// sit on opposite sides of no assertion at all. The 0.11.0 release moved
/// `provider-openai-compatible` to 2.0.0, left its crate at 1.0.0, and shipped
/// one artifact carrying two version numbers through a green run. (That
/// release number is history. It is not the current version and a release bump
/// must not sweep it along — this sentence has been rewritten by a blanket
/// version replacement twice already.)
///
/// `south_runtime` is the release a package was last verified with. Under the
/// range handshake (B3, `docs/design/2026-09-30-host-zero-vendor-boundary.md`
/// §8.3, §8.6) a package whose content is unchanged keeps it — re-stamping
/// every package each release is exactly what the range removes — so it may
/// lag the workspace version but never exceed it: a package cannot have been
/// verified with a runtime that does not exist yet.
#[test]
fn every_shipped_package_agrees_with_its_crate_and_names_no_future_release() {
    let mut seen = BTreeSet::new();
    for package in shipped_packages() {
        let manifest: ComponentManifestV1 = serde_json::from_str(
            &std::fs::read_to_string(package.join("manifest.json"))
                .expect("the package manifest reads"),
        )
        .expect("the package manifest parses");
        let cargo_toml =
            std::fs::read_to_string(package.join("Cargo.toml")).expect("the crate manifest reads");

        assert_eq!(
            package_version(&cargo_toml),
            manifest.version,
            "{}: the crate version and the package manifest are one number in two files",
            manifest.name
        );
        let triple = |version: &str| -> Vec<u64> {
            version.split('.').map(|part| part.parse().expect("a numeric triple")).collect()
        };
        assert!(
            triple(&manifest.compatibility.south_runtime) <= triple(host_range::south_release()),
            "{}: declares south runtime {}, newer than this release",
            manifest.name,
            manifest.compatibility.south_runtime
        );
        seen.insert(manifest.name);
    }

    assert_eq!(
        seen,
        OFFICIAL_COMPONENTS.iter().map(|name| (*name).to_owned()).collect::<BTreeSet<_>>(),
        "the scan must cover every official component package"
    );
}

/// Every official component is **built and packaged by the release workflow**.
///
/// The guard above pins each package's version against its crate. It cannot
/// see whether a release would actually ship the package — and that gap let
/// `task-kling` be added, registered, tested, and then published in v0.28.0
/// as a release that did not contain it. Nothing was red: the workflow names
/// its components in two hardcoded lists, and a name absent from both is
/// simply never built.
///
/// So this asserts the lists and the directory agree. A fifth component
/// breaks this test until its build script and its `package` line exist,
/// which is the only moment anyone is looking.
/// The crates a component may link from this workspace, each with a version of its own
/// (host-zero-vendor-boundary §16 Q47).
///
/// A workspace-versioned crate's version moves with every South release, and a crate's version
/// enters the bytes of every component that links it: when this list was written, bumping the
/// workspace version alone changed all seventeen `component.wasm` files. So a component may link
/// only crates whose version moves when they change, and a release that changes none of them keeps
/// every package identity.
const GUEST_LINKED_CRATES: [&str; 3] =
    ["south-component-conformance", "south-contracts", "south-provider-api"];

/// Workspace crates that exist for hosts only: no component may link them, by any source.
///
/// `south-host-grammars` holds grammars only hosts call (`decode_sse_v1`). Putting such a grammar
/// in a component-linked crate would re-identify every package for code no package runs (boundary
/// record §13.13: an unused function changed 3 of 19 `component.wasm`, the Q47 bump all 19).
const HOST_ONLY_CRATES: [&str; 1] = ["south-host-grammars"];

/// The `[[package]]` entries of a lockfile that come from a path (no `source`), as
/// `(name, version)`.
fn locked_path_packages(lockfile: &str) -> Vec<(String, String)> {
    lockfile
        .split("[[package]]")
        .skip(1)
        .filter(|entry| !entry.lines().any(|line| line.starts_with("source = ")))
        .map(|entry| {
            let field = |key: &str| {
                entry
                    .lines()
                    .find_map(|line| {
                        line.strip_prefix(key)?.strip_prefix(" = \"")?.strip_suffix('"')
                    })
                    .unwrap_or_else(|| panic!("a lockfile entry has no `{key}`"))
                    .to_owned()
            };
            (field("name"), field("version"))
        })
        .collect()
}

/// Every component links workspace crates only from [`GUEST_LINKED_CRATES`], at the version each
/// declares, and none of those crates takes the workspace version.
///
/// The first half keeps the Q47 property from eroding unseen: a component that starts linking a
/// workspace-versioned crate (the runtime, the north codec) would be re-identified by every release
/// again, and nothing else would say so until a host re-pinned. The second half keeps each
/// committed lockfile honest: the component builds are not `--locked`, so a stale entry would be
/// rewritten on the build machine and the committed file would describe other bytes.
#[test]
fn components_link_only_independently_versioned_workspace_crates() {
    let crates = repo_root().join("crates");
    for name in GUEST_LINKED_CRATES {
        let cargo_toml = std::fs::read_to_string(crates.join(name).join("Cargo.toml"))
            .expect("the crate manifest reads");
        assert!(
            !cargo_toml.lines().any(|line| line.trim() == "version.workspace = true"),
            "{name}: a component links this crate, so it carries its own version (Q47)"
        );
    }

    for package in shipped_packages() {
        let lockfile = std::fs::read_to_string(package.join("Cargo.lock"))
            .expect("every component commits its lockfile");
        let component = package.file_name().and_then(|name| name.to_str()).expect("a UTF-8 name");
        for (name, version) in locked_path_packages(&lockfile) {
            if name == component {
                continue;
            }
            assert!(
                GUEST_LINKED_CRATES.contains(&name.as_str()),
                "{}: links the workspace crate {name}, whose version is not its own (Q47)",
                package.display()
            );
            let declared = std::fs::read_to_string(crates.join(&name).join("Cargo.toml"))
                .expect("the crate manifest reads");
            assert_eq!(
                version,
                package_version(&declared),
                "{}: the lockfile records {name} {version}, the crate declares another version",
                package.display()
            );
        }
    }
}

/// No component lockfile names a host-only crate, whatever its source (path, registry or git), and
/// each host-only crate keeps the workspace version, so it is never mistaken for a guest-linked one.
///
/// The test above already refuses a path dependency on any crate outside
/// [`GUEST_LINKED_CRATES`]; this one also covers a component that took the crate by git tag, and
/// says why the crate must stay out.
#[test]
fn no_component_links_a_host_only_crate() {
    let crates = repo_root().join("crates");
    for name in HOST_ONLY_CRATES {
        let cargo_toml = std::fs::read_to_string(crates.join(name).join("Cargo.toml"))
            .expect("the host-only crate manifest reads");
        assert!(
            cargo_toml.lines().any(|line| line.trim() == "version.workspace = true"),
            "{name}: a host-only crate carries the workspace version"
        );
        assert!(!GUEST_LINKED_CRATES.contains(&name), "{name} is listed as both");
    }

    let shipped = shipped_packages();
    assert!(!shipped.is_empty(), "no component packages found");
    for package in shipped {
        let lockfile = std::fs::read_to_string(package.join("Cargo.lock"))
            .expect("every component commits its lockfile");
        for name in HOST_ONLY_CRATES {
            assert!(
                !lockfile.lines().any(|line| line.trim() == format!("name = \"{name}\"")),
                "{}: links the host-only crate {name}; only hosts may take it",
                package.display()
            );
        }
    }
}

#[test]
fn the_release_workflow_ships_every_official_component() {
    let workflow = std::fs::read_to_string(repo_root().join(".github/workflows/release.yml"))
        .expect("the release workflow reads");

    for component in OFFICIAL_COMPONENTS {
        assert!(
            workflow.contains(&format!("package {component} ")),
            "`{component}` has no `package` line in release.yml, so a release would not \
             contain it — the failure mode v0.28.0 shipped with"
        );
    }

    // The build half, keyed off each package's own build script rather than a
    // second list to keep in step with this one.
    let scripts = repo_root().join("scripts");
    let mut built = 0;
    for entry in std::fs::read_dir(&scripts).expect("scripts/ reads") {
        let path = entry.expect("dir entry").path();
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if name.starts_with("build-") && name.ends_with("-component.sh") {
            assert!(
                workflow.contains(&format!("scripts/{name}")),
                "`{name}` builds a component the release workflow never runs"
            );
            built += 1;
        }
    }
    assert_eq!(
        built,
        OFFICIAL_COMPONENTS.len(),
        "every official component needs exactly one build script, and every build script \
         needs an official component"
    );
}

/// Rebuilt packages must not reuse the immutable identities published in 0.28.1.
#[test]
fn rebuilt_packages_retire_the_previous_release_identities() {
    let previous = [
        ("provider-openai-compatible", "2.1.0"),
        ("provider-anthropic", "1.0.1"),
        ("provider-gemini", "1.1.0"),
        ("task-kling", "1.0.0"),
        ("task-kling-v2", "0.28.1"),
    ];
    for (name, old_version) in previous {
        let manifest: ComponentManifestV1 = serde_json::from_str(
            &std::fs::read_to_string(
                repo_root().join("components").join(name).join("manifest.json"),
            )
            .unwrap(),
        )
        .unwrap();
        assert_ne!(manifest.version, old_version, "{name} reused its prior content identity");
    }
}

/// Library suites and narrow host probes do not establish production task adoption.
#[test]
fn task_worlds_have_independent_unverified_host_adoption_records() {
    let manifest: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(repo_root().join("compatibility.json")).unwrap(),
    )
    .unwrap();
    let hosts =
        manifest["task_component_capabilities"].as_object().expect("task host capability table");
    assert_eq!(hosts.len(), 2);
    for host in ["token-station", "token-station-server"] {
        let capabilities = hosts[host].as_object().unwrap();
        assert_eq!(capabilities.len(), 2);
        for world in ["task_v1", "task_v2"] {
            assert_eq!(capabilities[world]["status"], "not_verified");
            assert!(capabilities[world].get("cases").is_none());
        }
    }
    for (key, suite) in [
        ("task_component_v1", "south.task-component.v1"),
        ("task_component_v2", "south.task-component.v2"),
    ] {
        assert_eq!(manifest["conformance"][format!("{key}_suite_id")], suite);
        assert_eq!(manifest["conformance"][format!("{key}_suite")], 1);
    }
}

/// A gate ② pass of the two embeddings packages does not establish host adoption of the world:
/// both hosts stay `not_verified` until each runs the world in production (the embeddings record
/// §14 E-Q5 asks the community host for a synchronous implementation).
#[test]
fn the_embeddings_world_has_independent_unverified_host_adoption_records() {
    let manifest: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(repo_root().join("compatibility.json")).unwrap(),
    )
    .unwrap();
    let hosts = manifest["embeddings_component_capabilities"]
        .as_object()
        .expect("embeddings host capability table");
    assert_eq!(hosts.len(), 2);
    for host in ["token-station", "token-station-server"] {
        let capabilities = hosts[host].as_object().unwrap();
        assert_eq!(capabilities.len(), 1);
        assert_eq!(capabilities["embeddings_v1"]["status"], "not_verified");
        assert!(capabilities["embeddings_v1"].get("cases").is_none());
    }
    assert_eq!(
        manifest["conformance"]["embeddings_component_v1_suite_id"],
        "south.embeddings-component.v1"
    );
    assert_eq!(manifest["conformance"]["embeddings_component_v1_suite"], 1);
    // The newest contract the release decodes; the shipped contract 1 packages declare 1 and the
    // host range lists both (`host_range`).
    assert_eq!(
        manifest["contracts"]["embeddings"],
        u32::from(south_contracts::EMBEDDINGS_CONTRACT_VERSION_V2)
    );
}

/// `FileId` introduces a new runtime capability; no 0.29.0 content identity is reused.
#[test]
fn file_id_release_retires_the_029_runtime_and_component_identities() {
    let previous = [
        ("provider-openai-compatible", "2.1.1"),
        ("provider-anthropic", "1.0.2"),
        ("provider-gemini", "1.1.1"),
        ("task-kling", "1.0.1"),
        ("task-kling-v2", "0.29.0"),
    ];
    for (name, version) in previous {
        let manifest: ComponentManifestV1 = serde_json::from_str(
            &std::fs::read_to_string(
                repo_root().join("components").join(name).join("manifest.json"),
            )
            .unwrap(),
        )
        .unwrap();
        assert_ne!(manifest.version, version);
        assert_ne!(manifest.compatibility.south_runtime, "0.29.0");
    }
}

/// A seventh package requires a new release; published six-package identities stay immutable.
#[test]
fn bailian_release_retires_the_published_030_component_identities() {
    for (name, published) in [
        ("provider-openai-compatible", "2.1.2"),
        ("provider-anthropic", "1.0.3"),
        ("provider-gemini", "1.1.2"),
        ("task-kling", "1.0.2"),
        ("task-kling-v2", "0.30.0"),
        ("task-minimax-v2", "0.30.0"),
    ] {
        let manifest: ComponentManifestV1 = serde_json::from_str(
            &std::fs::read_to_string(
                repo_root().join("components").join(name).join("manifest.json"),
            )
            .unwrap(),
        )
        .unwrap();
        assert_ne!(
            manifest.version, published,
            "a changed package cannot reuse its published identity"
        );
        assert_ne!(manifest.compatibility.south_runtime, "0.30.0");
    }
}

/// Declaring immutable body paths changes what `task-kling-v2` prepares (task contract 6: the
/// host may now inject request extras outside those paths), so the published 0.31.0 identity
/// retires with it.
#[test]
fn kling_immutable_paths_retire_the_published_task_kling_v2_identity() {
    let manifest: ComponentManifestV1 = serde_json::from_str(
        &std::fs::read_to_string(
            repo_root().join("components").join("task-kling-v2").join("manifest.json"),
        )
        .unwrap(),
    )
    .unwrap();
    assert_ne!(manifest.version, "0.31.0", "a changed package cannot reuse its published identity");
}

/// Reporting the upstream's last frame as a `last_frame` artifact (task contract 7) changes what
/// `task-byteplus-v2` observes and renders, so the published 0.35.0 identity retires with it.
#[test]
fn byteplus_last_frame_retires_the_published_task_byteplus_v2_identity() {
    let manifest: ComponentManifestV1 = serde_json::from_str(
        &std::fs::read_to_string(
            repo_root().join("components").join("task-byteplus-v2").join("manifest.json"),
        )
        .unwrap(),
    )
    .unwrap();
    assert_ne!(manifest.version, "0.35.0", "a changed package cannot reuse its published identity");
}

/// The protocol-0.4 / kernel-0.3 compatibility tuple changes every package's bytes, so the
/// immutable package identities published with runtime 0.38.0 must all retire together.
#[test]
fn reasoning_replay_release_retires_every_published_038_package_identity() {
    for (name, published) in [
        ("provider-openai-compatible", "2.1.3"),
        ("provider-anthropic", "1.0.4"),
        ("provider-gemini", "1.1.3"),
        ("provider-bedrock-converse", "1.0.1"),
        ("task-kling", "1.0.3"),
        ("task-kling-v2", "0.32.0"),
        ("task-minimax-v2", "0.31.0"),
        ("task-bailian-v2", "0.31.0"),
        ("task-xai-v2", "0.35.0"),
        ("task-byteplus-v2", "0.36.0"),
        ("task-veo-v2", "0.35.0"),
        ("task-wan-image-v2", "0.35.0"),
        ("task-gmi-image-v2", "0.35.0"),
    ] {
        let manifest: ComponentManifestV1 = serde_json::from_str(
            &std::fs::read_to_string(
                repo_root().join("components").join(name).join("manifest.json"),
            )
            .unwrap(),
        )
        .unwrap();
        assert_ne!(manifest.version, published, "{name} reused its published identity");
        // Later runtimes redeclare `south_runtime`; what this release pinned is that
        // no package still declares the runtime it retired.
        assert_ne!(manifest.compatibility.south_runtime, "0.38.0");
    }
}

/// S3b (host-zero-vendor-boundary §13.5) adds the `github-copilot` family to
/// `provider-openai-compatible`, and changes the shared conformance and provider-api crates every
/// component links. A same-path rebuild of each package before and after showed a different
/// `component.wasm` for all thirteen (the strings are the same, their layout is not), so every
/// identity published with 0.43.0 retires, or the release's digest-stability check would refuse it.
#[test]
fn s3b_retires_every_published_043_package_identity() {
    for (name, published) in [
        ("provider-openai-compatible", "2.1.5"),
        ("provider-anthropic", "1.0.9"),
        ("provider-gemini", "1.1.5"),
        ("provider-bedrock-converse", "1.0.6"),
        ("task-kling", "1.0.5"),
        ("task-kling-v2", "0.32.3"),
        ("task-minimax-v2", "0.31.2"),
        ("task-bailian-v2", "0.31.2"),
        ("task-xai-v2", "0.35.2"),
        ("task-byteplus-v2", "0.36.2"),
        ("task-veo-v2", "0.35.2"),
        ("task-wan-image-v2", "0.35.2"),
        ("task-gmi-image-v2", "0.35.2"),
    ] {
        let manifest: ComponentManifestV1 = serde_json::from_str(
            &std::fs::read_to_string(
                repo_root().join("components").join(name).join("manifest.json"),
            )
            .unwrap(),
        )
        .unwrap();
        assert_ne!(manifest.version, published, "{name} reused its published identity");
    }
}

/// Reporting the whole prompt as the IR's `input_tokens` (the cache buckets partition it, kernel
/// `Usage::total`) changes what both packages parse, and the Converse package stops refusing a
/// `totalTokens` that counts the cache buckets, so the identities published with 0.39.0 retire.
#[test]
fn usage_partition_retires_the_published_anthropic_and_converse_identities() {
    for (name, published) in
        [("provider-anthropic", "1.0.5"), ("provider-bedrock-converse", "1.0.2")]
    {
        let manifest: ComponentManifestV1 = serde_json::from_str(
            &std::fs::read_to_string(
                repo_root().join("components").join(name).join("manifest.json"),
            )
            .unwrap(),
        )
        .unwrap();
        assert_ne!(manifest.version, published, "{name} reused its published identity");
    }
}

/// The per-model Claude dialect (#120) changes the request both packages build for a model
/// whose host declares `anthropic.*` words, so the identities published with 0.40.0 retire.
#[test]
fn claude_dialect_retires_the_published_040_anthropic_and_converse_identities() {
    for (name, published) in
        [("provider-anthropic", "1.0.6"), ("provider-bedrock-converse", "1.0.3")]
    {
        let manifest: ComponentManifestV1 = serde_json::from_str(
            &std::fs::read_to_string(
                repo_root().join("components").join(name).join("manifest.json"),
            )
            .unwrap(),
        )
        .unwrap();
        assert_ne!(manifest.version, published, "{name} reused its published identity");
    }
}

/// Exclusive sampling (P19 DP6) changes the request both packages build for a model whose
/// host declares `anthropic.sampling.exclusive`, so the identities published with 0.41.0 retire.
#[test]
fn exclusive_sampling_retires_the_published_041_anthropic_and_converse_identities() {
    for (name, published) in
        [("provider-anthropic", "1.0.7"), ("provider-bedrock-converse", "1.0.4")]
    {
        let manifest: ComponentManifestV1 = serde_json::from_str(
            &std::fs::read_to_string(
                repo_root().join("components").join(name).join("manifest.json"),
            )
            .unwrap(),
        )
        .unwrap();
        assert_ne!(manifest.version, published, "{name} reused its published identity");
    }
}

/// B1 makes three references strict about usage (a missing or inconsistent report is a protocol
/// error, never a zero) and Gemini's output counts its thoughts, which changes what the three
/// packages parse; the Converse reference was already strict and is unchanged.
#[test]
fn usage_strictness_retires_the_three_published_usage_lenient_identities() {
    for (name, published) in [
        ("provider-openai-compatible", "2.1.4"),
        ("provider-anthropic", "1.0.8"),
        ("provider-gemini", "1.1.4"),
    ] {
        let manifest: ComponentManifestV1 = serde_json::from_str(
            &std::fs::read_to_string(
                repo_root().join("components").join(name).join("manifest.json"),
            )
            .unwrap(),
        )
        .unwrap();
        assert_ne!(manifest.version, published, "{name} reused its published identity");
    }
}

/// B2 seals requests against declared locations: the Gemini and Converse manifests declare their
/// `request_facts`, and both references now encode the model as one URL segment, which changes
/// what the Converse package builds for a model such as an inference-profile ARN.
#[test]
fn request_facts_retire_the_published_converse_identity() {
    let manifest: ComponentManifestV1 = serde_json::from_str(
        &std::fs::read_to_string(
            repo_root().join("components/provider-bedrock-converse/manifest.json"),
        )
        .unwrap(),
    )
    .unwrap();
    assert_ne!(
        manifest.version, "1.0.5",
        "provider-bedrock-converse reused its published identity"
    );
}

/// B3 (host-zero-vendor-boundary §8.3): every shipped manifest declares the runtime ABI epoch and
/// the kernel contract numbers this release distributes (`compatibility.json`), and every task
/// package the task contract it speaks, so a host can admit it by range instead of exact tuple.
#[test]
fn every_shipped_package_declares_the_range_handshake() {
    let compatibility: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(repo_root().join("compatibility.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(compatibility["runtime_abi"], south_provider_api::RUNTIME_ABI);
    let kernel_contracts: std::collections::BTreeMap<String, u32> =
        serde_json::from_value(compatibility["kernel_contracts"].clone()).unwrap();
    let mut seen = 0;
    for package in shipped_packages() {
        let manifest: ComponentManifestV1 =
            serde_json::from_str(&std::fs::read_to_string(package.join("manifest.json")).unwrap())
                .unwrap();
        let declared = &manifest.compatibility;
        assert_eq!(
            declared.runtime_abi,
            Some(south_provider_api::RUNTIME_ABI),
            "{}",
            manifest.name
        );
        assert_eq!(declared.kernel_contracts, kernel_contracts, "{}", manifest.name);
        let expected_contracts: std::collections::BTreeMap<String, u32> = if manifest.name
            == "task-gemini-omni-v2"
        {
            // The one task package on contract 8: inline artifacts are named by pointers into
            // a view elided with the media vocabulary (the Omni record §13).
            [
                ("task".to_owned(), u32::from(south_contracts::TASK_CONTRACT_VERSION_V8)),
                ("media".to_owned(), u32::from(south_contracts::media::MEDIA_CONTRACT_VERSION)),
            ]
            .into()
        } else if manifest.name == "task-veo-v2" {
            // The one package that reports a failure category, so the one on contract 9 (the
            // served models record §4, FC-Q1).
            [("task".to_owned(), u32::from(south_contracts::TASK_CONTRACT_VERSION))].into()
        } else if manifest.api_version.starts_with("task") {
            // Contracts 8 and 9 are additive, so every other task package stays at the contract
            // 7 it was published with.
            [("task".to_owned(), u32::from(south_contracts::TASK_CONTRACT_VERSION_V7))].into()
        } else if manifest.api_version == south_provider_api::EMBEDDINGS_WORLD {
            // Only a package that accepts media speaks contract 2 (embeddings record §17.4);
            // the others stay at the contract 1 they were published with.
            let contract = if manifest.capabilities.contains("media") {
                south_contracts::EMBEDDINGS_CONTRACT_VERSION_V2
            } else {
                south_contracts::EMBEDDINGS_CONTRACT_VERSION
            };
            [("embeddings".to_owned(), u32::from(contract))].into()
        } else if manifest.api_version == south_provider_api::IMAGE_WORLD {
            // The image world speaks the shared media vocabulary and its own contract
            // (image record §15). Only the two packages over the shared Gemini image module,
            // `image-gemini` and `image-vertex`, name a contract 2 transform word
            // (`data_url_payload`, I3-2 GI-Q1); the others stay at the media 1 they were
            // published with.
            let media = if matches!(manifest.name.as_str(), "image-gemini" | "image-vertex") {
                south_contracts::media::MEDIA_CONTRACT_VERSION_V2
            } else {
                south_contracts::media::MEDIA_CONTRACT_VERSION
            };
            [
                ("media".to_owned(), u32::from(media)),
                ("image".to_owned(), u32::from(south_contracts::image::IMAGE_CONTRACT_VERSION)),
            ]
            .into()
        } else if manifest.api_version == south_provider_api::SPEECH_WORLD {
            // The speech world speaks the shared media vocabulary and its own contract, which
            // `compatibility.json` records from step S-S-5 (speech record §14, §18).
            // `speech-elevenlabs` carries a declared query parameter, which needs media 3
            // (V3-1 record §6, SV-Q5); the others declare media 1.
            let media = if manifest.name == "speech-elevenlabs" {
                south_contracts::media::MEDIA_CONTRACT_VERSION_V3
            } else {
                south_contracts::media::MEDIA_CONTRACT_VERSION
            };
            [
                ("media".to_owned(), u32::from(media)),
                ("speech".to_owned(), u32::from(south_contracts::speech::SPEECH_CONTRACT_VERSION)),
            ]
            .into()
        } else {
            std::collections::BTreeMap::new()
        };
        assert_eq!(declared.contracts, expected_contracts, "{}", manifest.name);
        seen += 1;
    }
    assert_eq!(seen, OFFICIAL_COMPONENTS.len());
}

/// Declaring the range handshake changes every task manifest, so the task identities published
/// with 0.42.0 retire; the four provider packages already moved in B1 and B2 and are unreleased.
#[test]
fn the_range_handshake_retires_the_published_task_identities() {
    for (name, published) in [
        ("task-kling", "1.0.4"),
        ("task-kling-v2", "0.32.1"),
        ("task-minimax-v2", "0.31.1"),
        ("task-bailian-v2", "0.31.1"),
        ("task-xai-v2", "0.35.1"),
        ("task-byteplus-v2", "0.36.1"),
        ("task-veo-v2", "0.35.1"),
        ("task-wan-image-v2", "0.35.1"),
        ("task-gmi-image-v2", "0.35.1"),
    ] {
        let manifest: ComponentManifestV1 = serde_json::from_str(
            &std::fs::read_to_string(
                repo_root().join("components").join(name).join("manifest.json"),
            )
            .unwrap(),
        )
        .unwrap();
        assert_ne!(manifest.version, published, "{name} reused its published identity");
    }
}

/// Declaring Kling's credential recipe (B4, host-zero-vendor-boundary §3.3) changes the
/// `task-kling-v2` manifest, so its pending 0.32.2 identity (the B3 range handshake) retires with
/// it.
#[test]
fn the_kling_credential_recipe_retires_the_pending_task_kling_v2_identity() {
    let manifest: ComponentManifestV1 = serde_json::from_str(
        &std::fs::read_to_string(
            repo_root().join("components").join("task-kling-v2").join("manifest.json"),
        )
        .unwrap(),
    )
    .unwrap();
    assert!(manifest.credentials.is_some(), "task-kling-v2 declares how its bearer is minted");
    assert_ne!(manifest.version, "0.32.2", "a changed package cannot reuse its identity");
}

/// Host feedback SF13 and SF14 (host-zero-vendor-boundary §13.6): Converse declares the fields
/// its signature reads and sends the native arm's `accept` and `x-amzn-bedrock-accept`, which
/// changes every request it builds, so the identity published with 0.44.0 retires.
#[test]
fn the_converse_credential_fields_and_headers_retire_the_published_044_identity() {
    let manifest: ComponentManifestV1 = serde_json::from_str(
        &std::fs::read_to_string(
            repo_root().join("components/provider-bedrock-converse/manifest.json"),
        )
        .unwrap(),
    )
    .unwrap();
    assert!(manifest.credentials.is_some(), "Converse declares its signing credential fields");
    assert_ne!(
        manifest.version, "1.0.7",
        "provider-bedrock-converse reused its published identity"
    );
}

/// The shared conformance and provider-api crates changed for host feedback SF12–SF17
/// (host-zero-vendor-boundary §13.6), and a same-path rebuild of every package before and after
/// showed a different `component.wasm` for all thirteen, so every identity published with 0.44.0
/// retires, or the release's digest-stability check would refuse it. Under the declared-runtime
/// discipline their `south_runtime` stayed 0.44.0 at 0.45.0; the kernel re-pin then raised it to
/// 0.46.0 (see `the_kernel_repin_retires_every_published_045_package_identity`).
#[test]
fn host_feedback_sf12_to_sf17_retires_every_published_044_package_identity() {
    for (name, published) in [
        ("provider-openai-compatible", "2.2.0"),
        ("provider-anthropic", "1.0.10"),
        ("provider-gemini", "1.1.6"),
        ("provider-bedrock-converse", "1.0.7"),
        ("task-kling", "1.0.6"),
        ("task-kling-v2", "0.32.4"),
        ("task-minimax-v2", "0.31.3"),
        ("task-bailian-v2", "0.31.3"),
        ("task-xai-v2", "0.35.3"),
        ("task-byteplus-v2", "0.36.3"),
        ("task-veo-v2", "0.35.3"),
        ("task-wan-image-v2", "0.35.3"),
        ("task-gmi-image-v2", "0.35.3"),
    ] {
        let manifest: ComponentManifestV1 = serde_json::from_str(
            &std::fs::read_to_string(
                repo_root().join("components").join(name).join("manifest.json"),
            )
            .unwrap(),
        )
        .unwrap();
        assert_ne!(manifest.version, published, "{name} reused its published identity");
    }
}

/// The kernel re-pin to mirror `v0.4.0` (protocol 0.5.0, `canonical_ir` 3; design record
/// `docs/design/2026-10-08-kernel-repin-protocol-0.5.0.md`) changes every manifest's compatibility
/// declaration, so every identity published with 0.45.0 retires. `provider-openai-compatible` had
/// already moved to the unreleased 2.3.0 (#150), which this change does not retire again. Every
/// package now needs `canonical_ir` 3, which no runtime before 0.46.0 records, so under the
/// declared-runtime discipline each declares `south_runtime` 0.46.0.
/// The `south_runtime` each package declared when this test was written is no longer pinned: KC1
/// raised every package to 0.57.0 (`kc1_retires_every_r3_package_identity`).
#[test]
fn the_kernel_repin_retires_every_published_045_package_identity() {
    for (name, published) in [
        ("provider-openai-compatible", "2.2.1"),
        ("provider-anthropic", "1.0.11"),
        ("provider-gemini", "1.1.7"),
        ("provider-bedrock-converse", "1.0.8"),
        ("provider-bedrock-converse-bearer", "1.0.0"),
        ("task-kling", "1.0.7"),
        ("task-kling-v2", "0.32.5"),
        ("task-minimax-v2", "0.31.4"),
        ("task-bailian-v2", "0.31.4"),
        ("task-xai-v2", "0.35.4"),
        ("task-byteplus-v2", "0.36.4"),
        ("task-veo-v2", "0.35.4"),
        ("task-wan-image-v2", "0.35.4"),
        ("task-gmi-image-v2", "0.35.4"),
    ] {
        let manifest: ComponentManifestV1 = serde_json::from_str(
            &std::fs::read_to_string(
                repo_root().join("components").join(name).join("manifest.json"),
            )
            .unwrap(),
        )
        .unwrap();
        assert_ne!(manifest.version, published, "{name} reused its published identity");
        // The kernel tuple itself moved on with the KC1 re-pin (protocol 0.6.0, `canonical_ir` 4);
        // `kc1_retires_every_r3_package_identity` pins the current one.
    }
}

/// The embeddings world added modules to `south-contracts`, `south-provider-api` and
/// `south-component-conformance`, which every guest links, and a same-path rebuild of every package
/// before and after showed a different `component.wasm` for all fourteen, so every identity
/// published with 0.46.0 retires, or the release's digest-stability check would refuse it. Their
/// `south_runtime` stays 0.46.0: under the declared-runtime discipline it names the oldest runtime
/// a package needs, and none of them needs anything newer.
/// The `south_runtime` each package declared when this test was written is no longer pinned: KC1
/// raised every package to 0.57.0 (`kc1_retires_every_r3_package_identity`).
#[test]
fn the_embeddings_world_retires_every_published_046_package_identity() {
    for (name, published) in [
        ("provider-openai-compatible", "2.4.0"),
        ("provider-anthropic", "1.0.12"),
        ("provider-gemini", "1.1.8"),
        ("provider-bedrock-converse", "1.0.9"),
        ("provider-bedrock-converse-bearer", "1.0.1"),
        ("task-kling", "1.0.8"),
        ("task-kling-v2", "0.32.6"),
        ("task-minimax-v2", "0.31.5"),
        ("task-bailian-v2", "0.31.5"),
        ("task-xai-v2", "0.35.5"),
        ("task-byteplus-v2", "0.36.5"),
        ("task-veo-v2", "0.35.5"),
        ("task-wan-image-v2", "0.35.5"),
        ("task-gmi-image-v2", "0.35.5"),
    ] {
        let manifest: ComponentManifestV1 = serde_json::from_str(
            &std::fs::read_to_string(
                repo_root().join("components").join(name).join("manifest.json"),
            )
            .unwrap(),
        )
        .unwrap();
        assert_ne!(manifest.version, published, "{name} reused its published identity");
    }
}

/// The embeddings value channel and `embeddings-vertex` changed `south-provider-api` and
/// `south-component-conformance`, which every guest links, and a same-path rebuild at `v0.47.0` and
/// on the components commit (workspace still 0.47.0) gave a different `component.wasm` for all
/// sixteen packages published with 0.47.0, so each identity retires, or the release's
/// digest-stability check would refuse it. Each keeps its `south_runtime`: under the
/// declared-runtime discipline it names the oldest runtime a package needs, and none of them needs
/// anything newer than it did.
/// The `south_runtime` each package declared when this test was written is no longer pinned: KC1
/// raised every package to 0.57.0 (`kc1_retires_every_r3_package_identity`).
#[test]
fn the_embeddings_value_channel_retires_every_published_047_package_identity() {
    for (name, published) in [
        ("provider-openai-compatible", "2.4.1"),
        ("provider-anthropic", "1.0.13"),
        ("provider-gemini", "1.1.9"),
        ("provider-bedrock-converse", "1.0.10"),
        ("provider-bedrock-converse-bearer", "1.0.2"),
        ("task-kling", "1.0.9"),
        ("task-kling-v2", "0.32.7"),
        ("task-minimax-v2", "0.31.6"),
        ("task-bailian-v2", "0.31.6"),
        ("task-xai-v2", "0.35.6"),
        ("task-byteplus-v2", "0.36.6"),
        ("task-veo-v2", "0.35.6"),
        ("task-wan-image-v2", "0.35.6"),
        ("task-gmi-image-v2", "0.35.6"),
        ("embeddings-openai-compatible", "1.0.0"),
    ] {
        let manifest: ComponentManifestV1 = serde_json::from_str(
            &std::fs::read_to_string(
                repo_root().join("components").join(name).join("manifest.json"),
            )
            .unwrap(),
        )
        .unwrap();
        assert_ne!(manifest.version, published, "{name} reused its published identity");
    }
}

/// SF27 (host feedback: a Gemini stream's usage comes from its terminal chunk) changed
/// `south-component-conformance`, which every guest links, and a same-path rebuild at `v0.48.0` and
/// on the SF27 commit (workspace still 0.48.0) gave a different `component.wasm` for all seventeen
/// packages published with 0.48.0, so each identity retires, or the release's digest-stability
/// check would refuse it. Each keeps its `south_runtime`: under the declared-runtime discipline it
/// names the oldest runtime a package needs, and none of them needs anything newer than it did.
/// The `south_runtime` each package declared when this test was written is no longer pinned: KC1
/// raised every package to 0.57.0 (`kc1_retires_every_r3_package_identity`).
#[test]
fn host_feedback_sf27_retires_every_published_048_package_identity() {
    for (name, published) in [
        ("provider-openai-compatible", "2.4.2"),
        ("provider-anthropic", "1.0.14"),
        ("provider-gemini", "1.1.10"),
        ("provider-bedrock-converse", "1.0.11"),
        ("provider-bedrock-converse-bearer", "1.0.3"),
        ("task-kling", "1.0.10"),
        ("task-kling-v2", "0.32.8"),
        ("task-minimax-v2", "0.31.7"),
        ("task-bailian-v2", "0.31.7"),
        ("task-xai-v2", "0.35.7"),
        ("task-byteplus-v2", "0.36.7"),
        ("task-veo-v2", "0.35.7"),
        ("task-wan-image-v2", "0.35.7"),
        ("task-gmi-image-v2", "0.35.7"),
        ("embeddings-openai-compatible", "1.0.1"),
        ("embeddings-vertex", "1.0.0"),
    ] {
        let manifest: ComponentManifestV1 = serde_json::from_str(
            &std::fs::read_to_string(
                repo_root().join("components").join(name).join("manifest.json"),
            )
            .unwrap(),
        )
        .unwrap();
        assert_ne!(manifest.version, published, "{name} reused its published identity");
    }
}

/// Embeddings contract 2 changed `south-contracts`, `south-provider-api` and
/// `south-component-conformance`, which every guest links; under the Q47 rule (boundary record
/// §13.12) each of the three took a new version and every `component.wasm` changed, so every
/// identity published with 0.50.0 retires, or the release's digest-stability check would refuse
/// it. The sixteen other packages keep their `south_runtime`: under the declared-runtime
/// discipline it names the oldest runtime a package needs, and none of them needs anything newer
/// than it did. `embeddings-gemini` moved to 1.1.0 and is judged by
/// `embeddings_gemini_retires_its_published_identities_with_contract_2`.
///
/// B6-2 (`docs/design/2026-10-08-bedrock-invoke-anthropic-component.md` §15) changed
/// `south-component-conformance` again before any release, so it rides the same single bump over
/// v0.50.0 rather than a second one: `provider-anthropic` 1.0.16 also carries B6-2's behavior
/// changes (I-Q7, I-Q12), and the other packages' bytes change again under unchanged identities,
/// which no published release has seen.
/// The `south_runtime` each package declared when this test was written is no longer pinned: KC1
/// raised every package to 0.57.0 (`kc1_retires_every_r3_package_identity`).
#[test]
fn embeddings_contract_2_retires_every_published_050_package_identity() {
    for (name, published) in [
        ("provider-openai-compatible", "2.4.3"),
        ("provider-anthropic", "1.0.15"),
        ("provider-gemini", "1.1.11"),
        ("provider-bedrock-converse", "1.0.12"),
        ("provider-bedrock-converse-bearer", "1.0.4"),
        ("task-kling", "1.0.11"),
        ("task-kling-v2", "0.32.9"),
        ("task-minimax-v2", "0.31.8"),
        ("task-bailian-v2", "0.31.8"),
        ("task-byteplus-v2", "0.36.8"),
        ("task-xai-v2", "0.35.8"),
        ("task-veo-v2", "0.35.8"),
        ("task-wan-image-v2", "0.35.8"),
        ("task-gmi-image-v2", "0.35.8"),
        ("embeddings-openai-compatible", "1.0.2"),
        ("embeddings-vertex", "1.0.1"),
    ] {
        let manifest: ComponentManifestV1 = serde_json::from_str(
            &std::fs::read_to_string(
                repo_root().join("components").join(name).join("manifest.json"),
            )
            .unwrap(),
        )
        .unwrap();
        assert_ne!(manifest.version, published, "{name} reused its published identity");
    }
    // The Gemini package's published identity (1.0.2) is retired by its minor.
    let gemini: ComponentManifestV1 = serde_json::from_str(
        &std::fs::read_to_string(repo_root().join("components/embeddings-gemini/manifest.json"))
            .unwrap(),
    )
    .unwrap();
    assert_ne!(gemini.version, "1.0.2");
}

/// `provider-anthropic-bedrock-invoke` uses only declarations `provider-bedrock-converse` uses under
/// runtime 0.46.0 (design record §12), so 0.46.0 is the oldest runtime that admits it and the
/// package declares it; `scripts/check-declared-runtime.sh` loads it under that runtime's tag.
/// Since 0.57.0 every package declares 0.57.0, the first runtime that records `canonical_ir` 4
/// (KC1), which still refuses the older runtime below.
#[test]
fn the_invoke_package_declares_the_runtime_converse_declares() {
    let read = |name: &str| -> ComponentManifestV1 {
        serde_json::from_str(
            &std::fs::read_to_string(
                repo_root().join("components").join(name).join("manifest.json"),
            )
            .unwrap(),
        )
        .unwrap()
    };
    let invoke = read("provider-anthropic-bedrock-invoke");
    // KC1 made 1.1.0, I3-1's Q47 bump 1.1.1, I3-2's 1.1.2, I3-4's 1.1.3, I3-5's 1.1.4, the Kiro
    // step's 1.1.5, task contract 8's 1.1.6, I3-3's 1.1.7, speech step S-S-1's 1.1.8, speech batch
    // V3-1's 1.1.9, provider-vertex's 1.1.10 and the speech Azure OpenAI families' Q47 bump 1.1.11
    // (`speech_azure_openai_retires_every_published_066_package_identity`).
    // Published as 1.1.11 with 0.67.0; the T9 cap field's Q47 bump made it 1.1.12
    // (`t9_cap_field_retires_every_published_067_package_identity`).
    // Published as 1.1.12 with 0.68.0; the glm-coding thinking switch's Q47 bump made it 1.1.13
    // (`glm_thinking_retires_every_published_068_package_identity`).
    // Published as 1.1.13 with 0.69.0; the kimi-code family's Q47 bump made it 1.1.14
    // (`kimi_code_retires_every_published_069_package_identity`).
    // Published as 1.1.14 with 0.70.0; the Vertex task credentials' Q47 bump made it 1.1.15
    // (`task_vertex_credentials_retires_every_published_070_package_identity`).
    // Published as 1.1.15 with 0.71.0; the explicit cache reads' Q47 bump made it 1.1.16
    // (`explicit_cache_reads_retires_every_published_071_package_identity`).
    // Published as 1.1.16 with 0.72.0; the Messages pass-through record's Q47 bump made it 1.1.17
    // (`messages_passthrough_retires_every_published_072_package_identity`).
    // Published as 1.1.17 with 0.73.1; the family model parameters record's minor made it 1.2.0
    // (`family_model_parameters_retires_every_published_0731_package_identity`).
    // Published as 1.2.0 with 0.74.0; the Kiro image input record's Q47 bump made it 1.2.1
    // (`kiro_images_retires_every_published_074_package_identity`).
    // Published as 1.2.1 with 0.75.0; the Bailian records' Q47 bump made it 1.2.2
    // (`bailian_retires_every_published_075_package_identity`).
    // Published as 1.2.2 with 0.76.0; the Gemini signatures re-pin made it 1.2.3
    // (`gemini_signatures_retires_every_published_076_package_identity`).
    // Published as 1.2.3 with 0.77.0; the Gemini placeholder signature round made it 1.2.4
    // (`gemini_placeholder_retires_every_published_077_package_identity`).
    // Published as 1.2.4 with 0.78.0; the 0.79.0 round made it 1.2.5
    // (`qwen_tier_and_responses_stop_retires_every_published_078_package_identity`).
    // Published as 1.2.5 with 0.79.0; the 0.80.0 round made it 1.2.6
    // (`veo_spelling_and_durationless_asr_retire_every_published_079_package_identity`).
    // Published as 1.2.6 with 0.80.0; the 0.81.0 round made it 1.2.7
    // (`served_models_retires_every_published_080_package_identity`).
    // Published as 1.2.7 with 0.81.0; the 0.82.0 round made it 1.2.8
    // (`sse_line_ends_retire_every_published_081_package_identity`).
    // Published as 1.2.8 with 0.82.0; the 0.83.0 round made it 1.2.9
    // (`client_policy_headers_retire_every_published_082_package_identity`).
    // Published as 1.2.9 with 0.83.0; the 0.83.1 round made it 1.2.10
    // (`first_error_retires_every_published_083_package_identity`).
    // Published as 1.2.10 with 0.85.0; the 0.85.1 round made it 1.2.11
    // (`truncated_tool_calls_retire_every_published_085_package_identity`).
    // Published as 1.2.11 with 0.85.1; the 0.87.0 round made it 1.2.12
    // (`served_model_exclusions_retire_every_published_086_package_identity`).
    // Published as 1.2.12 with 0.87.0; the 0.88.1 round made it 1.2.13
    // (`public_usage_rules_retire_every_published_088_package_identity`).
    // Published as 1.2.13 with 0.88.1; the structured-output round made it 1.2.14
    // (`structured_output_retires_every_published_0881_package_identity`).
    // Published as 1.2.14 with 0.89.0 and 0.90.0; the tool-schema round made it 1.2.15
    // (`tool_parameter_schemas_retire_every_published_0890_package_identity`).
    // Published as 1.2.15 with 0.91.0; the toolchain round made it 1.2.16
    // (`toolchain_197_retires_every_published_0910_package_identity`).
    // Published as 1.2.16 with 0.92.0; the blocked-prompt round made it 1.2.17
    // (`blocked_prompt_retires_every_published_0920_package_identity`).
    assert_eq!(invoke.version, "1.2.17");
    // 1.2.0 declares `model_parameters` (record `2026-10-18-family-model-parameters.md` §7), first parsed by 0.74.0.
    assert_eq!(invoke.compatibility.south_runtime, "0.77.0");
    assert_eq!(invoke.compatibility, read("provider-bedrock-converse").compatibility);
}

/// The image world changed `south-contracts`, `south-provider-api` and
/// `south-component-conformance`, which every guest links (their own versions moved 0.50.0 →
/// 0.51.0, Q47), and a same-path rebuild at `v0.51.1` and on the commit that moved them
/// (workspace still 0.51.1) gave a different `component.wasm` for all eighteen packages published
/// with 0.51.1, so each identity retires, or the release's digest-stability check would refuse it.
/// Each keeps its `south_runtime`: none needs anything newer than it did.
/// The `south_runtime` each package declared when this test was written is no longer pinned: KC1
/// raised every package to 0.57.0 (`kc1_retires_every_r3_package_identity`).
#[test]
fn the_image_world_retires_every_published_0511_package_identity() {
    for (name, published) in [
        ("provider-openai-compatible", "2.4.4"),
        ("provider-anthropic", "1.0.16"),
        ("provider-anthropic-bedrock-invoke", "1.0.0"),
        ("provider-gemini", "1.1.12"),
        ("provider-bedrock-converse", "1.0.13"),
        ("provider-bedrock-converse-bearer", "1.0.5"),
        ("task-kling", "1.0.12"),
        ("task-kling-v2", "0.32.10"),
        ("task-minimax-v2", "0.31.9"),
        ("task-bailian-v2", "0.31.9"),
        ("task-xai-v2", "0.35.9"),
        ("task-byteplus-v2", "0.36.9"),
        ("task-veo-v2", "0.35.9"),
        ("task-wan-image-v2", "0.35.9"),
        ("task-gmi-image-v2", "0.35.9"),
        ("embeddings-openai-compatible", "1.0.3"),
        ("embeddings-gemini", "1.1.0"),
        ("embeddings-vertex", "1.0.2"),
    ] {
        let manifest: ComponentManifestV1 = serde_json::from_str(
            &std::fs::read_to_string(
                repo_root().join("components").join(name).join("manifest.json"),
            )
            .unwrap(),
        )
        .unwrap();
        assert_ne!(manifest.version, published, "{name} reused its published identity");
    }
}

/// `image-azure` is the first package of the image world, which the 0.52.0 runtime is the first
/// to know, so that is the runtime it declares (boundary record §13.6).
/// Since 0.57.0 every package declares 0.57.0, the first runtime that records `canonical_ir` 4
/// (KC1), which still refuses the older runtime below.
#[test]
fn the_image_azure_package_declares_the_first_runtime_with_the_world() {
    let manifest: ComponentManifestV1 = serde_json::from_str(
        &std::fs::read_to_string(repo_root().join("components/image-azure/manifest.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(manifest.compatibility.south_runtime, "0.81.0"); // served_models (release 0.81.0)
    assert_eq!(manifest.api_version, south_provider_api::IMAGE_WORLD);
}

/// The embeddings world is first known to the 0.47.0 runtime, so that is the oldest runtime that
/// admits the contract 1 text package, and it declares it: a host that claims 0.46.0 refuses it
/// through the declared runtime alone, even with embeddings contract 1 in its range. (The Gemini
/// package declares a later runtime, the one whose gate 1 admits `media`.)
/// Since 0.57.0 every package declares 0.57.0, the first runtime that records `canonical_ir` 4
/// (KC1), which still refuses the older runtime below.
#[test]
fn the_embeddings_packages_declare_the_first_runtime_with_the_world() {
    let mut on_046 = host_range::host_range();
    "0.46.0".clone_into(&mut on_046.south_runtime);
    // `embeddings-gemini` moved on with contract 2 and declares a later runtime.
    let name = "embeddings-openai-compatible";
    let manifest: ComponentManifestV1 = serde_json::from_str(
        &std::fs::read_to_string(repo_root().join("components").join(name).join("manifest.json"))
            .unwrap(),
    )
    .unwrap();
    assert_eq!(manifest.compatibility.south_runtime, "0.77.0", "{name}");
    assert!(
        matches!(
            compatibility_admits(&manifest, &on_046),
            Err(CompatibilityMismatchV2::SouthRuntimeAboveHost { .. })
        ),
        "{name}"
    );
}

/// `embeddings-gemini` declares the `media` capability and embeddings contract 2, which gate ① first
/// admits in the 0.51.0 runtime (embeddings record §17.4), so that is the oldest runtime that admits
/// it and the package declares it: a host that claims 0.50.0 refuses it through the declared runtime
/// alone, even with contract 2 in its range. Contract 1 hosts refuse it through the contract number.
/// Since 0.57.0 every package declares 0.57.0, the first runtime that records `canonical_ir` 4
/// (KC1), which still refuses the older runtime below.
#[test]
fn the_gemini_package_declares_the_first_runtime_with_media_and_contract_2() {
    let manifest: ComponentManifestV1 = serde_json::from_str(
        &std::fs::read_to_string(repo_root().join("components/embeddings-gemini/manifest.json"))
            .unwrap(),
    )
    .unwrap();
    assert_eq!(manifest.compatibility.south_runtime, "0.77.0");
    assert_eq!(compatibility_admits(&manifest, &host_range::host_range()), Ok(()));
    let mut on_050 = host_range::host_range();
    "0.50.0".clone_into(&mut on_050.south_runtime);
    assert!(matches!(
        compatibility_admits(&manifest, &on_050),
        Err(CompatibilityMismatchV2::SouthRuntimeAboveHost { .. })
    ));
    let mut contract_1_only = host_range::host_range();
    contract_1_only.contracts.insert("embeddings".to_owned(), BTreeSet::from([1]));
    assert!(matches!(
        compatibility_admits(&manifest, &contract_1_only),
        Err(CompatibilityMismatchV2::Contract { declared: 2, .. })
    ));
}

/// `embeddings-vertex` declares a family's `config_schema` and an exported credential attribute,
/// which gate ① first admits in the embeddings world in the 0.48.0 runtime (embeddings record §16),
/// so that is the oldest runtime that admits it and the package declares it: a host that claims
/// 0.47.0 refuses it through the declared runtime alone, even with embeddings contract 1 in its
/// range.
/// Since 0.57.0 every package declares 0.57.0, the first runtime that records `canonical_ir` 4
/// (KC1), which still refuses the older runtime below.
#[test]
fn the_vertex_package_declares_the_first_runtime_with_the_embeddings_value_channel() {
    let manifest: ComponentManifestV1 = serde_json::from_str(
        &std::fs::read_to_string(
            repo_root().join("components").join("embeddings-vertex").join("manifest.json"),
        )
        .unwrap(),
    )
    .unwrap();
    assert_eq!(manifest.compatibility.south_runtime, "0.77.0");
    let mut on_047 = host_range::host_range();
    "0.47.0".clone_into(&mut on_047.south_runtime);
    assert!(matches!(
        compatibility_admits(&manifest, &on_047),
        Err(CompatibilityMismatchV2::SouthRuntimeAboveHost { .. })
    ));
}

/// Every package declares one kernel tuple, and its crate version is the one the workspace pins:
/// the tuple is package content, so a re-pin that forgets one manifest (or the dependency) fails
/// here rather than in a host.
#[test]
fn every_shipped_package_declares_the_kernel_the_workspace_pins() {
    let workspace = std::fs::read_to_string(repo_root().join("Cargo.toml")).unwrap();
    let pin = workspace
        .lines()
        .find(|line| line.starts_with("token-station-protocol = "))
        .expect("the workspace pins the protocol crate");
    let pinned_version = pin.split("version = \"").nth(1).and_then(|rest| rest.split('"').next());
    let pinned_version = pinned_version.expect("the pin names a version");

    let mut tuples = BTreeSet::new();
    for package in shipped_packages() {
        let manifest: ComponentManifestV1 =
            serde_json::from_str(&std::fs::read_to_string(package.join("manifest.json")).unwrap())
                .unwrap();
        let declared = manifest.compatibility;
        assert!(
            declared
                .ir_schema_id
                .starts_with(&format!("token-station-protocol@{pinned_version}/v")),
            "{}: `{}` is not built against the pinned protocol {pinned_version}",
            manifest.name,
            declared.ir_schema_id
        );
        assert_eq!(declared.kernel_revision.len(), 40, "{}", manifest.name);
        tuples.insert((declared.ir_schema_id, declared.kernel_version, declared.kernel_revision));
    }
    assert_eq!(tuples.len(), 1, "every package declares the same kernel tuple: {tuples:?}");
}

/// A host that records the previous `canonical_ir` refuses every shipped package, through the
/// contract number whichever runtime it claims to be; a host that records 5 admits them. This is
/// the one-way flag day of a kernel re-pin (design record section 13.7).
#[test]
fn a_host_recording_the_old_kernel_contract_refuses_every_shipped_package() {
    let this_release = host_range::host_range();
    assert_eq!(this_release.kernel_contracts.get("canonical_ir"), Some(&5));
    let mut previous = this_release.clone();
    previous.kernel_contracts.insert("canonical_ir".to_owned(), 4);
    let mut seen = 0;
    for package in shipped_packages() {
        let manifest: ComponentManifestV1 =
            serde_json::from_str(&std::fs::read_to_string(package.join("manifest.json")).unwrap())
                .unwrap();
        assert_eq!(compatibility_admits(&manifest, &this_release), Ok(()), "{}", manifest.name);
        assert!(
            matches!(
                compatibility_admits(&manifest, &previous),
                Err(CompatibilityMismatchV2::KernelContract {
                    ref name,
                    declared: Some(5),
                    expected: Some(4),
                }) if name == "canonical_ir"
            ),
            "{}",
            manifest.name
        );
        seen += 1;
    }
    assert_eq!(seen, OFFICIAL_COMPONENTS.len());
}

/// `provider-openai-compatible` 2.3.0 was merged after 0.45.0 (#150) and never released; the
/// `gemini-openai-compatible` family changes its manifest and its `component.wasm`, so it moves on.
#[test]
fn the_gemini_family_moves_the_unreleased_openai_compatible_identity() {
    let manifest: ComponentManifestV1 = serde_json::from_str(
        &std::fs::read_to_string(
            repo_root().join("components/provider-openai-compatible/manifest.json"),
        )
        .unwrap(),
    )
    .unwrap();
    assert_ne!(manifest.version, "2.3.0");
    assert!(manifest.providers.iter().any(|family| family == "gemini-openai-compatible"));
}

/// `embeddings-gemini` left the `south_runtime` those two retirement tests pin for it: it declares
/// `media`, which only a runtime whose gate 1 knows the word admits (embeddings record §17.4), and
/// every identity it published before (1.0.0 with 0.47.0, 1.0.1 with 0.48.0, 1.0.2 with 0.49.0)
/// stays retired.
#[test]
fn embeddings_gemini_retires_its_published_identities_with_contract_2() {
    let manifest: ComponentManifestV1 = serde_json::from_str(
        &std::fs::read_to_string(repo_root().join("components/embeddings-gemini/manifest.json"))
            .unwrap(),
    )
    .unwrap();
    for published in ["1.0.0", "1.0.1", "1.0.2"] {
        assert_ne!(manifest.version, published, "embeddings-gemini reused a published identity");
    }
    assert!(manifest.capabilities.contains("media"));
    assert_eq!(manifest.compatibility.contracts.get("embeddings"), Some(&2));
}

/// The `OpenAI` Responses package (record step R1) changed `south-provider-api` (the manifest gains
/// `immutable_body_paths` and `north_passthrough`) and `south-component-conformance` (the
/// reference, the shared vocabulary and the SSE splitter), which every guest links, so both took a
/// new version (0.51.0 → 0.52.0, Q47) and every `component.wasm` changes: each identity published
/// with 0.53.0 retires, or the release's digest-stability check would refuse it. Each keeps its
/// `south_runtime`: none needs anything newer than it did.
/// The `south_runtime` each package declared when this test was written is no longer pinned: KC1
/// raised every package to 0.57.0 (`kc1_retires_every_r3_package_identity`).
#[test]
fn the_responses_package_retires_every_published_053_package_identity() {
    for (name, published) in [
        ("provider-openai-compatible", "2.4.5"),
        ("provider-anthropic", "1.0.17"),
        ("provider-anthropic-bedrock-invoke", "1.0.1"),
        ("provider-gemini", "1.1.13"),
        ("provider-bedrock-converse", "1.0.14"),
        ("provider-bedrock-converse-bearer", "1.0.6"),
        ("task-kling", "1.0.13"),
        ("task-kling-v2", "0.32.11"),
        ("task-minimax-v2", "0.31.10"),
        ("task-bailian-v2", "0.31.10"),
        ("task-xai-v2", "0.35.10"),
        ("task-byteplus-v2", "0.36.10"),
        ("task-veo-v2", "0.35.10"),
        ("task-wan-image-v2", "0.35.10"),
        ("task-gmi-image-v2", "0.35.10"),
        ("embeddings-openai-compatible", "1.0.4"),
        ("embeddings-gemini", "1.1.1"),
        ("embeddings-vertex", "1.0.3"),
        ("image-azure", "1.0.0"),
    ] {
        let manifest: ComponentManifestV1 = serde_json::from_str(
            &std::fs::read_to_string(
                repo_root().join("components").join(name).join("manifest.json"),
            )
            .unwrap(),
        )
        .unwrap();
        assert_ne!(manifest.version, published, "{name} reused its published identity");
    }
}

/// `provider-openai-responses` declares `immutable_body_paths` and `north_passthrough`, which no
/// runtime before 0.54.0 admits (the manifest refuses unknown fields), so 0.54.0, the release that
/// ships this change, is the oldest runtime that admits it and the package declares it, as
/// `embeddings-gemini` declared 0.51.0 (#167): a host that claims 0.53.0 refuses it through the
/// declared runtime alone.
/// Since 0.57.0 every package declares 0.57.0, the first runtime that records `canonical_ir` 4
/// (KC1), which still refuses the older runtime below.
#[test]
fn the_responses_package_declares_the_runtime_that_first_admits_its_declarations() {
    let manifest: ComponentManifestV1 = serde_json::from_str(
        &std::fs::read_to_string(
            repo_root().join("components/provider-openai-responses/manifest.json"),
        )
        .unwrap(),
    )
    .unwrap();
    // 1.0.0 shipped in 0.54.0; NC-1 made 1.1.0, R3 1.2.0, KC1 1.3.0, I3-1's Q47 bump 1.3.1,
    // I3-2's 1.3.2, I3-4's 1.3.3, I3-5's 1.3.4, the Kiro step's 1.3.5, task contract 8's 1.3.6, I3-3's 1.3.7, S-S-1's 1.3.8, V3-1's 1.3.9, provider-vertex's 1.3.10 (below) and the `bedrock-mantle` family's 1.4.0 (record `2026-10-15-bedrock-mantle.md` §11, a new family in the same cycle), and the speech Azure OpenAI families' Q47 bump 1.4.1. The Codex `credentials` section uses only forms the
    // 0.54.0 gate ① admits; `subscription_quota_families` (D7, 0.60.0) needs the 0.60.0 runtime.
    // Published as 1.4.1 with 0.67.0; the T9 cap field's Q47 bump made it 1.4.2
    // (`t9_cap_field_retires_every_published_067_package_identity`).
    // Published as 1.4.2 with 0.68.0; the glm-coding thinking switch's Q47 bump made it 1.4.3
    // (`glm_thinking_retires_every_published_068_package_identity`).
    // Published as 1.4.3 with 0.69.0; the kimi-code family's Q47 bump made it 1.4.4
    // (`kimi_code_retires_every_published_069_package_identity`).
    // Published as 1.4.4 with 0.70.0; the Vertex task credentials' Q47 bump made it 1.4.5
    // (`task_vertex_credentials_retires_every_published_070_package_identity`).
    // Published as 1.4.5 with 0.71.0; the explicit cache reads' Q47 bump made it 1.4.6
    // (`explicit_cache_reads_retires_every_published_071_package_identity`).
    // Published as 1.4.6 with 0.72.0; the Messages pass-through record's Q47 bump made it 1.4.7
    // (`messages_passthrough_retires_every_published_072_package_identity`).
    // Published as 1.4.7 with 0.73.1; the family model parameters record's minor made it 1.5.0
    // (`family_model_parameters_retires_every_published_0731_package_identity`).
    // Published as 1.5.0 with 0.74.0; the Kiro image input record's Q47 bump made it 1.5.1
    // (`kiro_images_retires_every_published_074_package_identity`).
    // Published as 1.5.1 with 0.75.0; the Bailian records' Q47 bump made it 1.5.2
    // (`bailian_retires_every_published_075_package_identity`).
    // Published as 1.5.2 with 0.76.0; the Gemini signatures re-pin made it 1.5.3
    // (`gemini_signatures_retires_every_published_076_package_identity`).
    // Published as 1.5.3 with 0.77.0; the Gemini placeholder signature round made it 1.5.4
    // (`gemini_placeholder_retires_every_published_077_package_identity`).
    // Published as 1.5.4 with 0.78.0; the 0.79.0 round made it 1.6.0
    // (`qwen_tier_and_responses_stop_retires_every_published_078_package_identity`).
    // Published as 1.6.0 with 0.79.0; the 0.80.0 round made it 1.6.1
    // (`veo_spelling_and_durationless_asr_retire_every_published_079_package_identity`).
    // Published as 1.6.1 with 0.80.0; the 0.81.0 round made it 1.6.2
    // (`served_models_retires_every_published_080_package_identity`).
    // Published as 1.6.2 with 0.81.0; the 0.82.0 round made it 1.6.3
    // (`sse_line_ends_retire_every_published_081_package_identity`).
    // Published as 1.6.3 with 0.82.0; the 0.83.0 round made it 1.6.4
    // (`client_policy_headers_retire_every_published_082_package_identity`).
    // Published as 1.6.4 with 0.83.0; the 0.83.1 round made it 1.6.5
    // (`first_error_retires_every_published_083_package_identity`).
    // Published as 1.6.5 with 0.85.0; the 0.85.1 round made it 1.7.0
    // (`truncated_tool_calls_retire_every_published_085_package_identity`).
    // Published as 1.7.0 with 0.85.1; the 0.87.0 round made it 1.7.1
    // (`served_model_exclusions_retire_every_published_086_package_identity`).
    // Published as 1.7.1 with 0.87.0; the 0.88.1 round made it 1.7.2
    // (`public_usage_rules_retire_every_published_088_package_identity`).
    // Published as 1.7.2 with 0.88.1; the structured-output round made it 1.7.3
    // (`structured_output_retires_every_published_0881_package_identity`).
    // Published as 1.7.3 with 0.89.0 and 0.90.0; the tool-schema round made it 1.7.4
    // (`tool_parameter_schemas_retire_every_published_0890_package_identity`).
    // Published as 1.7.4 with 0.91.0; the toolchain round made it 1.7.5
    // (`toolchain_197_retires_every_published_0910_package_identity`).
    // Published as 1.7.5 with 0.92.0; the blocked-prompt round made it 1.7.6
    // (`blocked_prompt_retires_every_published_0920_package_identity`).
    assert_eq!(manifest.version, "1.7.6");
    // 1.5.0 declares `model_parameters` (record `2026-10-18-family-model-parameters.md` §7), first parsed by 0.74.0.
    assert_eq!(manifest.compatibility.south_runtime, "0.77.0");
    assert!(!manifest.immutable_body_paths.is_empty() && !manifest.north_passthrough.is_empty());
    assert_eq!(compatibility_admits(&manifest, &host_range::host_range()), Ok(()));
    let mut on_053 = host_range::host_range();
    "0.53.0".clone_into(&mut on_053.south_runtime);
    assert!(matches!(
        compatibility_admits(&manifest, &on_053),
        Err(CompatibilityMismatchV2::SouthRuntimeAboveHost { .. })
    ));
}

/// NC-1 (design record `2026-10-11-responses-reasoning-replay-and-passthrough-suite.md` §5)
/// changed `south-component-conformance` (the `OpenAI` replay validator and vocabulary, the
/// Responses reference, the NP-Q4 refusals, new fixtures), which every guest links, so the crate
/// took a new version (0.52.0 → 0.53.0, Q47) and every `component.wasm` changes: each identity
/// published with 0.54.0 retires. Behaviour changes take a minor version (the Responses package's
/// replay, the two NP-Q4 refusals); every other package takes a patch. None needs a newer runtime:
/// the replay word is data in `supported_parameters`, not a manifest field.
/// The `south_runtime` each package declared when this test was written is no longer pinned: KC1
/// raised every package to 0.57.0 (`kc1_retires_every_r3_package_identity`).
#[test]
fn nc1_retires_every_published_054_package_identity() {
    for (name, published) in [
        ("provider-openai-compatible", "2.4.6"),
        ("provider-anthropic", "1.0.18"),
        ("provider-anthropic-bedrock-invoke", "1.0.2"),
        ("provider-gemini", "1.1.14"),
        ("provider-bedrock-converse", "1.0.15"),
        ("provider-bedrock-converse-bearer", "1.0.7"),
        ("provider-openai-responses", "1.0.0"),
        ("task-kling", "1.0.14"),
        ("task-kling-v2", "0.32.12"),
        ("task-minimax-v2", "0.31.11"),
        ("task-bailian-v2", "0.31.11"),
        ("task-xai-v2", "0.35.11"),
        ("task-byteplus-v2", "0.36.11"),
        ("task-veo-v2", "0.35.11"),
        ("task-wan-image-v2", "0.35.11"),
        ("task-gmi-image-v2", "0.35.11"),
        ("embeddings-openai-compatible", "1.0.5"),
        ("embeddings-gemini", "1.1.2"),
        ("embeddings-vertex", "1.0.4"),
        ("image-azure", "1.0.1"),
    ] {
        let manifest: ComponentManifestV1 = serde_json::from_str(
            &std::fs::read_to_string(
                repo_root().join("components").join(name).join("manifest.json"),
            )
            .unwrap(),
        )
        .unwrap();
        assert_ne!(manifest.version, published, "{name} reused its published identity");
    }
}

/// Step R3 (design record `2026-10-12-responses-r3-codex-and-request-fields.md` §6) changed
/// `south-component-conformance` (the Codex family, the four client fields, the stream form of
/// `UsageNeverDefaulted`), which every guest links, so the crate took a new version (0.53.0 →
/// 0.54.0, Q47) and every `component.wasm` changes: each identity published with 0.55.0 retires.
/// The Responses package's new family and body fields take a minor version; every other package a
/// patch. None needs a newer runtime: the Codex section uses only manifest forms 0.54.0 admits.
/// The `south_runtime` each package declared when this test was written is no longer pinned: KC1
/// raised every package to 0.57.0 (`kc1_retires_every_r3_package_identity`).
#[test]
fn r3_retires_every_published_055_package_identity() {
    for (name, published) in [
        ("provider-openai-compatible", "2.5.0"),
        ("provider-anthropic", "1.0.19"),
        ("provider-anthropic-bedrock-invoke", "1.0.3"),
        ("provider-gemini", "1.2.0"),
        ("provider-bedrock-converse", "1.0.16"),
        ("provider-bedrock-converse-bearer", "1.0.8"),
        ("provider-openai-responses", "1.1.0"),
        ("task-kling", "1.0.15"),
        ("task-kling-v2", "0.32.13"),
        ("task-minimax-v2", "0.31.12"),
        ("task-bailian-v2", "0.31.12"),
        ("task-xai-v2", "0.35.12"),
        ("task-byteplus-v2", "0.36.12"),
        ("task-veo-v2", "0.35.12"),
        ("task-wan-image-v2", "0.35.12"),
        ("task-gmi-image-v2", "0.35.12"),
        ("embeddings-openai-compatible", "1.0.6"),
        ("embeddings-gemini", "1.1.3"),
        ("embeddings-vertex", "1.0.5"),
        ("image-azure", "1.0.2"),
    ] {
        let manifest: ComponentManifestV1 = serde_json::from_str(
            &std::fs::read_to_string(
                repo_root().join("components").join(name).join("manifest.json"),
            )
            .unwrap(),
        )
        .unwrap();
        assert_ne!(manifest.version, published, "{name} reused its published identity");
    }
}

/// The runtime every speech package declares: 0.65.0, the first release that records
/// `contracts.speech` (S-S-5). The 0.65.0 release commit moved them to it from the interim
/// declaration of this tree's release.
// Release 0.81.0 raised every speech package to 0.81.0 (`served_models`; see
// `declared_runtime_now`), release 0.77.0 every package to 0.77.0 (`canonical_ir` 5); before them
// every speech package declared 0.65.0, the first runtime with `contracts.speech`.
const SPEECH_RUNTIME: &str = "0.81.0";

/// The `south_runtime` a package declares today (see the comment below). Release 0.77.0 raised them
/// all at once, so a runtime pin in this file reads the current declaration, including the rows of
/// earlier rounds; the reasons the earlier tests give describe the runtime each package declared
/// before that release.
fn declared_runtime_now(name: &str) -> &'static str {
    // Release 0.81.0 raised every task, image and speech package to 0.81.0: each declares
    // `served_models`, which no runtime before 0.81.0 parses (record
    // `2026-10-28-served-models-prefetch-and-failure-category.md` §5). Release 0.77.0 had raised
    // every package to 0.77.0: the Gemini signatures re-pin's kernel tuple records `canonical_ir`
    // 5, which no runtime before 0.77.0 records (record `2026-10-26-gemini-tool-call-signatures.md`
    // §5). Before: `provider-openai-compatible` 0.76.0 (thinking cap record §7); the nine provider
    // packages and `task-gmi-image-v2` 0.74.0 (family model parameters and section attributes);
    // `image-gemini` 0.59.0; `task-minimax-v2` 0.63.0 (V-Q8); `image-openai-compatible` 0.70.0
    // (OCI step 2); the rest 0.57.0.
    if name == "provider-openai-compatible" {
        // Release 0.83.0: it declares `forwarded_client_policy_headers`, which no runtime before
        // 0.83.0 parses (record `2026-10-31-client-policy-headers.md` §9).
        "0.83.0"
    } else if name == "speech-qwen" {
        // Release 0.87.0: its first family declares `exclude_suffixes`, which no runtime before
        // 0.87.0 parses (south #357).
        "0.87.0"
    } else if ["task-", "image-", "speech-"].iter().any(|world| name.starts_with(world)) {
        "0.81.0"
    } else {
        "0.77.0"
    }
}

/// KC1 (design record `2026-10-12-kc1-canonical-ir-4-south.md`) re-pins the kernel to mirror
/// `v0.5.0` (protocol 0.6.0, `canonical_ir` 4) and changes `south-provider-api` (the
/// `end_user_hash` host value, 0.52.0 → 0.53.0) and `south-component-conformance` (0.54.0 →
/// 0.55.0, Q47). The tuple is package content and every `component.wasm` changes, so each identity
/// R3 left for 0.56.0 retires. The seven provider packages change behaviour (markers, `top_k`,
/// typed reasoning) and take a minor version; the others a patch. Every package needs
/// `canonical_ir` 4, which no runtime before 0.57.0 records, so under the declared-runtime
/// discipline each declares `south_runtime` 0.57.0 (record §2.4), as the 0.46.0 re-pin did.
/// The identity each package took in KC1 is no longer pinned: I3-1 gave every package one more
/// (`i3_1_retires_every_published_057_package_identity`). Neither is the kernel tuple: the Gemini
/// signatures re-pin moved it to mirror `v0.6.0` (protocol 0.7.0, `canonical_ir` 5, `stream` 3),
/// which `gemini_signatures_retires_every_published_076_package_identity` pins.
#[test]
fn kc1_retires_every_r3_package_identity() {
    for (name, r3) in [
        ("provider-openai-compatible", "2.5.1"),
        ("provider-anthropic", "1.0.20"),
        ("provider-anthropic-bedrock-invoke", "1.0.4"),
        ("provider-gemini", "1.2.1"),
        ("provider-bedrock-converse", "1.0.17"),
        ("provider-bedrock-converse-bearer", "1.0.9"),
        ("provider-openai-responses", "1.2.0"),
        ("task-kling", "1.0.16"),
        ("task-kling-v2", "0.32.14"),
        ("task-minimax-v2", "0.31.13"),
        ("task-bailian-v2", "0.31.13"),
        ("task-xai-v2", "0.35.13"),
        ("task-byteplus-v2", "0.36.13"),
        ("task-veo-v2", "0.35.13"),
        ("task-wan-image-v2", "0.35.13"),
        ("task-gmi-image-v2", "0.35.13"),
        ("embeddings-openai-compatible", "1.0.7"),
        ("embeddings-gemini", "1.1.4"),
        ("embeddings-vertex", "1.0.6"),
        ("image-azure", "1.0.3"),
    ] {
        let manifest: ComponentManifestV1 = serde_json::from_str(
            &std::fs::read_to_string(
                repo_root().join("components").join(name).join("manifest.json"),
            )
            .unwrap(),
        )
        .unwrap();
        assert_ne!(manifest.version, r3, "{name} reused its R3 identity");
        assert_eq!(manifest.compatibility.south_runtime, declared_runtime_now(name), "{name}");
    }
}

/// Image world step I3-1 (design record `2026-10-12-image-i3-1-minimax-and-qwen.md` §7) changes
/// `south-component-conformance` (the `image-minimax` and `image-qwen` references and the Bailian
/// helpers the Wan task package now shares), which every guest links, so the crate takes a new
/// version (0.55.0 → 0.56.0, Q47) and every `component.wasm` changes: each identity published with
/// 0.57.0 retires. No published package changes behaviour, so each takes a patch and keeps its
/// `south_runtime`; the kernel tuple is the one KC1 pinned. The identity each package took in I3-1
/// is no longer pinned: I3-2 gave every package one more
/// (`i3_2_retires_every_published_058_package_identity`).
#[test]
fn i3_1_retires_every_published_057_package_identity() {
    for (name, published, _i3_1) in [
        ("provider-openai-compatible", "2.6.0", "2.6.1"),
        ("provider-anthropic", "1.1.0", "1.1.1"),
        ("provider-anthropic-bedrock-invoke", "1.1.0", "1.1.1"),
        ("provider-gemini", "1.3.0", "1.3.1"),
        ("provider-bedrock-converse", "1.1.0", "1.1.1"),
        ("provider-bedrock-converse-bearer", "1.1.0", "1.1.1"),
        ("provider-openai-responses", "1.3.0", "1.3.1"),
        ("task-kling", "1.0.17", "1.0.18"),
        ("task-kling-v2", "0.32.15", "0.32.16"),
        ("task-minimax-v2", "0.31.14", "0.31.15"),
        ("task-bailian-v2", "0.31.14", "0.31.15"),
        ("task-xai-v2", "0.35.14", "0.35.15"),
        ("task-byteplus-v2", "0.36.14", "0.36.15"),
        ("task-veo-v2", "0.35.14", "0.35.15"),
        ("task-wan-image-v2", "0.35.14", "0.35.15"),
        ("task-gmi-image-v2", "0.35.14", "0.35.15"),
        ("embeddings-openai-compatible", "1.0.8", "1.0.9"),
        ("embeddings-gemini", "1.1.5", "1.1.6"),
        ("embeddings-vertex", "1.0.7", "1.0.8"),
        ("image-azure", "1.0.4", "1.0.5"),
    ] {
        let manifest: ComponentManifestV1 = serde_json::from_str(
            &std::fs::read_to_string(
                repo_root().join("components").join(name).join("manifest.json"),
            )
            .unwrap(),
        )
        .unwrap();
        assert_ne!(manifest.version, published, "{name} reused its published identity");
        assert_eq!(
            manifest.compatibility.south_runtime,
            declared_runtime_now(name),
            "{name}: no runtime moves in that release"
        );
        assert_eq!(
            manifest.compatibility.ir_schema_id, "token-station-protocol@0.7.0/v0.6.0",
            "{name}"
        );
    }
}

/// Image world step I3-2 (design record `2026-10-13-image-i3-2-gemini.md` §10) adds the transform
/// word `data_url_payload` to `south-contracts` (`contracts.media` 2, 0.52.0 → 0.53.0) and the
/// `image-gemini` reference and the shared Gemini image module to `south-component-conformance`
/// (0.56.0 → 0.57.0), which every guest links, so every `component.wasm` changes: each identity
/// published with 0.58.0 retires. Each takes a patch and keeps its `south_runtime` and its
/// `contracts` (a package declaring `media` 1 stays at 1). No published package changes behaviour
/// except `image-minimax` 1.0.1, which also carries the I3-1 decision 1 fix (each `image_url`
/// array string its own character reference, as native). The identity each package took in I3-2
/// is no longer pinned: I3-4 gave every package one more
/// (`i3_4_retires_every_published_059_package_identity`).
#[test]
fn i3_2_retires_every_published_058_package_identity() {
    for (name, published, _i3_2) in [
        ("provider-openai-compatible", "2.6.1", "2.6.2"),
        ("provider-anthropic", "1.1.1", "1.1.2"),
        ("provider-anthropic-bedrock-invoke", "1.1.1", "1.1.2"),
        ("provider-gemini", "1.3.1", "1.3.2"),
        ("provider-bedrock-converse", "1.1.1", "1.1.2"),
        ("provider-bedrock-converse-bearer", "1.1.1", "1.1.2"),
        ("provider-openai-responses", "1.3.1", "1.3.2"),
        ("task-kling", "1.0.18", "1.0.19"),
        ("task-kling-v2", "0.32.16", "0.32.17"),
        ("task-minimax-v2", "0.31.15", "0.31.16"),
        ("task-bailian-v2", "0.31.15", "0.31.16"),
        ("task-xai-v2", "0.35.15", "0.35.16"),
        ("task-byteplus-v2", "0.36.15", "0.36.16"),
        ("task-veo-v2", "0.35.15", "0.35.16"),
        ("task-wan-image-v2", "0.35.15", "0.35.16"),
        ("task-gmi-image-v2", "0.35.15", "0.35.16"),
        ("embeddings-openai-compatible", "1.0.9", "1.0.10"),
        ("embeddings-gemini", "1.1.6", "1.1.7"),
        ("embeddings-vertex", "1.0.8", "1.0.9"),
        ("image-azure", "1.0.5", "1.0.6"),
        ("image-minimax", "1.0.0", "1.0.1"),
        ("image-qwen", "1.0.0", "1.0.1"),
    ] {
        let manifest: ComponentManifestV1 = serde_json::from_str(
            &std::fs::read_to_string(
                repo_root().join("components").join(name).join("manifest.json"),
            )
            .unwrap(),
        )
        .unwrap();
        assert_ne!(manifest.version, published, "{name} reused its published identity");
        assert_eq!(
            manifest.compatibility.south_runtime,
            declared_runtime_now(name),
            "{name}: no runtime moves in that release"
        );
        if manifest.api_version == south_provider_api::IMAGE_WORLD {
            assert_eq!(manifest.compatibility.contracts.get("media"), Some(&1), "{name}");
        }
        assert_eq!(
            manifest.compatibility.ir_schema_id, "token-station-protocol@0.7.0/v0.6.0",
            "{name}"
        );
    }
}

/// Image world step I3-4 (design record `2026-10-13-image-i3-4-stability.md` §9) adds the
/// `image-stability` reference to `south-component-conformance` (0.57.0 → 0.58.0), which every guest
/// links, so every `component.wasm` changes: each identity published with 0.59.0 retires. No
/// published package changes behaviour: each takes a patch and keeps its `south_runtime` and its
/// `contracts` (`image-gemini` stays at media 2 and the 0.59.0 runtime, every other image package
/// at media 1). The identity each package took in I3-4 is no longer pinned: I3-5 gave every
/// package one more (`i3_5_retires_every_published_060_package_identity`).
#[test]
fn i3_4_retires_every_published_059_package_identity() {
    for (name, published, _i3_4) in [
        ("provider-openai-compatible", "2.6.2", "2.6.3"),
        ("provider-anthropic", "1.1.2", "1.1.3"),
        ("provider-anthropic-bedrock-invoke", "1.1.2", "1.1.3"),
        ("provider-gemini", "1.3.2", "1.3.3"),
        ("provider-bedrock-converse", "1.1.2", "1.1.3"),
        ("provider-bedrock-converse-bearer", "1.1.2", "1.1.3"),
        ("provider-openai-responses", "1.3.2", "1.3.3"),
        ("task-kling", "1.0.19", "1.0.20"),
        ("task-kling-v2", "0.32.17", "0.32.18"),
        ("task-minimax-v2", "0.31.16", "0.31.17"),
        ("task-bailian-v2", "0.31.16", "0.31.17"),
        ("task-xai-v2", "0.35.16", "0.35.17"),
        ("task-byteplus-v2", "0.36.16", "0.36.17"),
        ("task-veo-v2", "0.35.16", "0.35.17"),
        ("task-wan-image-v2", "0.35.16", "0.35.17"),
        ("task-gmi-image-v2", "0.35.16", "0.35.17"),
        ("embeddings-openai-compatible", "1.0.10", "1.0.11"),
        ("embeddings-gemini", "1.1.7", "1.1.8"),
        ("embeddings-vertex", "1.0.9", "1.0.10"),
        ("image-azure", "1.0.6", "1.0.7"),
        ("image-minimax", "1.0.1", "1.0.2"),
        ("image-qwen", "1.0.1", "1.0.2"),
        ("image-gemini", "1.0.0", "1.0.1"),
    ] {
        let manifest: ComponentManifestV1 = serde_json::from_str(
            &std::fs::read_to_string(
                repo_root().join("components").join(name).join("manifest.json"),
            )
            .unwrap(),
        )
        .unwrap();
        assert_ne!(manifest.version, published, "{name} reused its published identity");
        let media = if name == "image-gemini" { 2 } else { 1 };
        assert_eq!(
            manifest.compatibility.south_runtime,
            declared_runtime_now(name),
            "{name}: I3-4 moves no runtime"
        );
        if manifest.api_version == south_provider_api::IMAGE_WORLD {
            assert_eq!(manifest.compatibility.contracts.get("media"), Some(&media), "{name}");
        }
        assert_eq!(
            manifest.compatibility.ir_schema_id, "token-station-protocol@0.7.0/v0.6.0",
            "{name}"
        );
    }
}

/// Image world step I3-5 (design record `2026-10-13-image-i3-5-ideogram.md` §9) adds the
/// `image-ideogram` reference to `south-component-conformance` (0.58.0 → 0.59.0), which every guest
/// links, so every `component.wasm` changes: each identity published with 0.60.0 retires. No
/// published package changes behaviour: each takes a patch and keeps its `south_runtime` (three
/// provider packages on 0.60.0, `image-gemini` on 0.59.0, the rest on 0.57.0) and its `contracts`
/// (`image-gemini` stays at media 2, every other image package at media 1). The identity each
/// package took in I3-5 is no longer pinned: the Kiro step gave every package one more
/// (`kiro_retires_every_published_061_package_identity`).
#[test]
fn i3_5_retires_every_published_060_package_identity() {
    for (name, published, _i3_5) in [
        ("provider-openai-compatible", "2.6.3", "2.6.4"),
        ("provider-anthropic", "1.1.3", "1.1.4"),
        ("provider-anthropic-bedrock-invoke", "1.1.3", "1.1.4"),
        ("provider-gemini", "1.3.3", "1.3.4"),
        ("provider-bedrock-converse", "1.1.3", "1.1.4"),
        ("provider-bedrock-converse-bearer", "1.1.3", "1.1.4"),
        ("provider-openai-responses", "1.3.3", "1.3.4"),
        ("task-kling", "1.0.20", "1.0.21"),
        ("task-kling-v2", "0.32.18", "0.32.19"),
        ("task-minimax-v2", "0.31.17", "0.31.18"),
        ("task-bailian-v2", "0.31.17", "0.31.18"),
        ("task-xai-v2", "0.35.17", "0.35.18"),
        ("task-byteplus-v2", "0.36.17", "0.36.18"),
        ("task-veo-v2", "0.35.17", "0.35.18"),
        ("task-wan-image-v2", "0.35.17", "0.35.18"),
        ("task-gmi-image-v2", "0.35.17", "0.35.18"),
        ("embeddings-openai-compatible", "1.0.11", "1.0.12"),
        ("embeddings-gemini", "1.1.8", "1.1.9"),
        ("embeddings-vertex", "1.0.10", "1.0.11"),
        ("image-azure", "1.0.7", "1.0.8"),
        ("image-minimax", "1.0.2", "1.0.3"),
        ("image-qwen", "1.0.2", "1.0.3"),
        ("image-gemini", "1.0.1", "1.0.2"),
        ("image-stability", "1.0.0", "1.0.1"),
    ] {
        let manifest: ComponentManifestV1 = serde_json::from_str(
            &std::fs::read_to_string(
                repo_root().join("components").join(name).join("manifest.json"),
            )
            .unwrap(),
        )
        .unwrap();
        assert_ne!(manifest.version, published, "{name} reused its published identity");
        let media = if name == "image-gemini" { 2 } else { 1 };
        assert_eq!(
            manifest.compatibility.south_runtime,
            declared_runtime_now(name),
            "{name}: I3-5 moves no runtime"
        );
        if manifest.api_version == south_provider_api::IMAGE_WORLD {
            assert_eq!(manifest.compatibility.contracts.get("media"), Some(&media), "{name}");
        }
        assert_eq!(
            manifest.compatibility.ir_schema_id, "token-station-protocol@0.7.0/v0.6.0",
            "{name}"
        );
    }
}

/// `image-gemini` (I3-2) started at 1.0.0 in the image world (I3-4's Q47 bump made it 1.0.1,
/// I3-5's 1.0.2 and the Kiro step's 1.0.3), family `gemini-image`, no config keys.
/// It names the transform word `data_url_payload`, so it declares `contracts.media` 2: a host whose
/// range lists media 1 only refuses it through the contract number. Its `south_runtime` must be the
/// first runtime that decodes media 2, the release that ships the word: 0.59.0 (the release commit
/// moved the declaration with the workspace version, as 0.51.0 did for `embeddings-gemini` 1.1.0).
#[test]
fn image_gemini_declares_media_2_which_a_media_1_host_refuses() {
    let manifest: ComponentManifestV1 = serde_json::from_str(
        &std::fs::read_to_string(repo_root().join("components/image-gemini/manifest.json"))
            .unwrap(),
    )
    .unwrap();
    // 1.0.3 after the Kiro step; task contract 8's Q47 bump made it 1.0.4, I3-3's 1.0.5, S-S-1's
    // 1.0.6, V3-1's 1.0.7, provider-vertex's 1.0.8 and the speech Azure OpenAI families' Q47 bump 1.0.9.
    // Published as 1.0.9 with 0.67.0; the T9 cap field's Q47 bump made it 1.0.10
    // (`t9_cap_field_retires_every_published_067_package_identity`).
    // Published as 1.0.10 with 0.68.0; the glm-coding thinking switch's Q47 bump made it 1.0.11
    // (`glm_thinking_retires_every_published_068_package_identity`).
    // Published as 1.0.11 with 0.69.0; the kimi-code family's Q47 bump made it 1.0.12
    // (`kimi_code_retires_every_published_069_package_identity`).
    // Published as 1.0.12 with 0.70.0; the Vertex task credentials' Q47 bump made it 1.0.13
    // (`task_vertex_credentials_retires_every_published_070_package_identity`).
    // Published as 1.0.13 with 0.71.0; the explicit cache reads' Q47 bump made it 1.0.14
    // (`explicit_cache_reads_retires_every_published_071_package_identity`).
    // Published as 1.0.14 with 0.72.0; the Messages pass-through record's Q47 bump made it 1.0.15
    // (`messages_passthrough_retires_every_published_072_package_identity`).
    // Published as 1.0.15 with 0.73.1; the family model parameters record's Q47 bump made it 1.0.16
    // (`family_model_parameters_retires_every_published_0731_package_identity`).
    // Published as 1.0.16 with 0.74.0; the Kiro image input record's Q47 bump made it 1.0.17
    // (`kiro_images_retires_every_published_074_package_identity`).
    // Published as 1.0.17 with 0.75.0; the Bailian records' Q47 bump made it 1.0.18
    // (`bailian_retires_every_published_075_package_identity`).
    // Published as 1.0.18 with 0.76.0; the Gemini signatures re-pin made it 1.0.19
    // (`gemini_signatures_retires_every_published_076_package_identity`).
    // Published as 1.0.19 with 0.77.0; the Gemini placeholder signature round made it 1.0.20
    // (`gemini_placeholder_retires_every_published_077_package_identity`).
    // Published as 1.0.20 with 0.78.0; the 0.79.0 round made it 1.0.21
    // (`qwen_tier_and_responses_stop_retires_every_published_078_package_identity`).
    // Published as 1.0.21 with 0.79.0; the 0.80.0 round made it 1.0.22
    // (`veo_spelling_and_durationless_asr_retire_every_published_079_package_identity`).
    // Published as 1.0.22 with 0.80.0; the 0.81.0 round made it 1.1.0
    // (`served_models_retires_every_published_080_package_identity`).
    // Published as 1.1.0 with 0.81.0; the 0.82.0 round made it 1.1.1
    // (`sse_line_ends_retire_every_published_081_package_identity`).
    // Published as 1.1.1 with 0.82.0; the 0.83.0 round made it 1.1.2
    // (`client_policy_headers_retire_every_published_082_package_identity`).
    // Published as 1.1.2 with 0.83.0; the 0.83.1 round made it 1.1.3
    // (`first_error_retires_every_published_083_package_identity`).
    // Published as 1.1.3 with 0.85.0; the 0.85.1 round made it 1.1.4
    // (`truncated_tool_calls_retire_every_published_085_package_identity`).
    // Published as 1.1.4 with 0.85.1; the 0.87.0 round made it 1.1.5
    // (`served_model_exclusions_retire_every_published_086_package_identity`).
    // Published as 1.1.5 with 0.87.0; the 0.88.1 round made it 1.1.6
    // (`public_usage_rules_retire_every_published_088_package_identity`).
    // Published as 1.1.6 with 0.88.1; the structured-output round made it 1.1.7
    // (`structured_output_retires_every_published_0881_package_identity`).
    // Published as 1.1.7 with 0.89.0 and 0.90.0; the tool-schema round made it 1.1.8
    // (`tool_parameter_schemas_retire_every_published_0890_package_identity`).
    // Published as 1.1.8 with 0.91.0; the toolchain round made it 1.1.9
    // (`toolchain_197_retires_every_published_0910_package_identity`).
    // Published as 1.1.9 with 0.92.0; the blocked-prompt round made it 1.1.10
    // (`blocked_prompt_retires_every_published_0920_package_identity`).
    assert_eq!(manifest.version, "1.1.10");
    assert_eq!(manifest.api_version, south_provider_api::IMAGE_WORLD);
    assert_eq!(manifest.providers.iter().collect::<Vec<_>>(), ["gemini-image"]);
    assert!(manifest.declared_keys("gemini-image").is_empty());
    assert_eq!(manifest.compatibility.contracts.get("media"), Some(&2));
    // Published with 0.59.0, so the literal: a later release bump must not move it.
    assert_eq!(manifest.compatibility.south_runtime, "0.81.0"); // served_models (release 0.81.0)
    assert_eq!(compatibility_admits(&manifest, &host_range::host_range()), Ok(()));
    let mut media_1_only = host_range::host_range();
    media_1_only.contracts.insert("media".to_owned(), BTreeSet::from([1]));
    assert!(matches!(
        compatibility_admits(&manifest, &media_1_only),
        Err(CompatibilityMismatchV2::Contract { declared: 2, .. })
    ));
    // The packages declaring media 1 still load on that host.
    let azure: ComponentManifestV1 = serde_json::from_str(
        &std::fs::read_to_string(repo_root().join("components/image-azure/manifest.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(compatibility_admits(&azure, &media_1_only), Ok(()));
}

/// The two packages of I3-1 started at 1.0.0 in the image world (published with 0.58.0; I3-2's Q47
/// bump made them 1.0.1, I3-4's 1.0.2, I3-5's 1.0.3 and the Kiro step's 1.0.4) and declare the oldest runtime that admits their declarations, 0.57.0
/// (the first to record `canonical_ir` 4, which every package of this tuple needs).
/// `image-minimax` declares one non-secret config key, `group_id` (IM-Q3); `image-qwen` declares
/// none.
#[test]
fn the_i3_1_image_packages_declare_the_runtime_and_values_of_the_record() {
    for (name, family, keys) in [
        ("image-minimax", "minimax-image", vec!["group_id"]),
        ("image-qwen", "bailian-qwen-image", vec![]),
    ] {
        let manifest: ComponentManifestV1 = serde_json::from_str(
            &std::fs::read_to_string(
                repo_root().join("components").join(name).join("manifest.json"),
            )
            .unwrap(),
        )
        .unwrap();
        // 1.0.4 after the Kiro step; task contract 8's Q47 bump made it 1.0.5, I3-3's 1.0.6,
        // S-S-1's 1.0.7, V3-1's 1.0.8, provider-vertex's 1.0.9 and the speech Azure OpenAI families' Q47 bump 1.0.10.
        // Published as 1.0.10 with 0.67.0; the T9 cap field's Q47 bump made it 1.0.11
        // (`t9_cap_field_retires_every_published_067_package_identity`).
        // Published as 1.0.11 with 0.68.0; the glm-coding thinking switch's Q47 bump made it 1.0.12
        // (`glm_thinking_retires_every_published_068_package_identity`).
        // Published as 1.0.12 with 0.69.0; the kimi-code family's Q47 bump made it 1.0.13
        // (`kimi_code_retires_every_published_069_package_identity`).
        // Published as 1.0.13 with 0.70.0; the Vertex task credentials' Q47 bump made it 1.0.14
        // (`task_vertex_credentials_retires_every_published_070_package_identity`).
        // Published as 1.0.14 with 0.71.0; the explicit cache reads' Q47 bump made it 1.0.15
        // (`explicit_cache_reads_retires_every_published_071_package_identity`).
        // Published as 1.0.15 with 0.72.0; the Messages pass-through record's Q47 bump made it 1.0.16
        // (`messages_passthrough_retires_every_published_072_package_identity`).
        // Published as 1.0.16 with 0.73.1; the family model parameters record's Q47 bump made it 1.0.17
        // (`family_model_parameters_retires_every_published_0731_package_identity`).
        // Published as 1.0.17 with 0.74.0; the Kiro image input record's Q47 bump made it 1.0.18
        // (`kiro_images_retires_every_published_074_package_identity`).
        // Published as 1.0.18 with 0.75.0; the Bailian records' Q47 bump made it 1.0.19
        // (`bailian_retires_every_published_075_package_identity`).
        // Published as 1.0.19 with 0.76.0; the Gemini signatures re-pin made it 1.0.20
        // (`gemini_signatures_retires_every_published_076_package_identity`).
        // Published as 1.0.20 with 0.77.0; the Gemini placeholder signature round made it 1.0.21
        // (`gemini_placeholder_retires_every_published_077_package_identity`).
        // Published as 1.0.21 with 0.78.0; the 0.79.0 round made `image-minimax` 1.0.22 (Q47) and
        // `image-qwen` 1.1.0, which reports a resolution tier word (south #297)
        // (`qwen_tier_and_responses_stop_retires_every_published_078_package_identity`).
        // Published as 1.0.22 and 1.1.0 with 0.79.0; the 0.80.0 round made them 1.0.23 and 1.1.1
        // (`veo_spelling_and_durationless_asr_retire_every_published_079_package_identity`).
        // Published as 1.0.23 and 1.1.1 with 0.80.0; the 0.81.0 round made them 1.1.0 and 1.2.0
        // (`served_models_retires_every_published_080_package_identity`).
        // Published as 1.1.0 and 1.2.0 with 0.81.0; the 0.82.0 round made them 1.1.1 and 1.2.1
        // (`sse_line_ends_retire_every_published_081_package_identity`).
        // Published as 1.1.1 and 1.2.1 with 0.82.0; the 0.83.0 round made them 1.1.2 and 1.2.2
        // (`client_policy_headers_retire_every_published_082_package_identity`).
        // Published as 1.1.2 and 1.2.2 with 0.83.0; the 0.83.1 round made them 1.1.3 and 1.2.3
        // (`first_error_retires_every_published_083_package_identity`).
        // Published as 1.1.3 and 1.2.3 with 0.85.0; the 0.85.1 round made them 1.1.4 and 1.2.4
        // (`truncated_tool_calls_retire_every_published_085_package_identity`).
        // Published as 1.1.4 and 1.2.4 with 0.85.1; the 0.87.0 round made them 1.1.5 and 1.2.5
        // (`served_model_exclusions_retire_every_published_086_package_identity`).
        // Published as 1.1.5 and 1.2.5 with 0.87.0; the 0.88.1 round made them 1.1.6 and 1.2.6
        // (`public_usage_rules_retire_every_published_088_package_identity`).
        // Published as 1.1.6 and 1.2.6 with 0.88.1; the structured-output round made them 1.1.7 and
        // 1.2.7 (`structured_output_retires_every_published_0881_package_identity`).
        // Published as 1.1.7 and 1.2.7 with 0.89.0 and 0.90.0; the tool-schema round made them
        // 1.1.8 and 1.2.8 (`tool_parameter_schemas_retire_every_published_0890_package_identity`).
        // Published as 1.1.8 and 1.2.8 with 0.91.0; the toolchain round made them 1.1.9 and 1.2.9
        // (`toolchain_197_retires_every_published_0910_package_identity`).
        // Published as 1.1.9 and 1.2.9 with 0.92.0; the blocked-prompt round made them 1.1.10 and
        // 1.2.10 (`blocked_prompt_retires_every_published_0920_package_identity`).
        let version = if name == "image-qwen" { "1.2.10" } else { "1.1.10" };
        assert_eq!(manifest.version, version, "{name}");
        assert_eq!(manifest.api_version, south_provider_api::IMAGE_WORLD, "{name}");
        assert_eq!(manifest.providers.iter().collect::<Vec<_>>(), [family], "{name}");
        assert_eq!(manifest.compatibility.south_runtime, "0.81.0", "{name}"); // served_models (release 0.81.0)
        assert_eq!(compatibility_admits(&manifest, &host_range::host_range()), Ok(()), "{name}");
        let declared: Vec<String> =
            manifest.declared_keys(family).into_iter().map(str::to_owned).collect();
        assert_eq!(declared, keys, "{name}");
    }
}

/// `image-stability` (I3-4, record §1) started at 1.0.0 in the image world (I3-5's Q47 bump made
/// it 1.0.1 and the Kiro step's 1.0.2), family
/// `stability-image`, no config keys, `bearer` only, `generate` only, and `contracts`
/// `{image: 1, media: 1}`: it names no word past media 1, so it declares the oldest runtime that
/// admits its declarations, 0.57.0, as the I3-1 packages do, and a media 1 host admits it.
#[test]
fn image_stability_declares_media_1_and_the_runtime_of_the_record() {
    let manifest: ComponentManifestV1 = serde_json::from_str(
        &std::fs::read_to_string(repo_root().join("components/image-stability/manifest.json"))
            .unwrap(),
    )
    .unwrap();
    // 1.0.2 after the Kiro step; task contract 8's Q47 bump made it 1.0.3, I3-3's 1.0.4, S-S-1's
    // 1.0.5, V3-1's 1.0.6, provider-vertex's 1.0.7 and the speech Azure OpenAI families' Q47 bump 1.0.8.
    // Published as 1.0.8 with 0.67.0; the T9 cap field's Q47 bump made it 1.0.9
    // (`t9_cap_field_retires_every_published_067_package_identity`).
    // Published as 1.0.9 with 0.68.0; the glm-coding thinking switch's Q47 bump made it 1.0.10
    // (`glm_thinking_retires_every_published_068_package_identity`).
    // Published as 1.0.10 with 0.69.0; the kimi-code family's Q47 bump made it 1.0.11
    // (`kimi_code_retires_every_published_069_package_identity`).
    // Published as 1.0.11 with 0.70.0; the Vertex task credentials' Q47 bump made it 1.0.12
    // (`task_vertex_credentials_retires_every_published_070_package_identity`).
    // Published as 1.0.12 with 0.71.0; the explicit cache reads' Q47 bump made it 1.0.13
    // (`explicit_cache_reads_retires_every_published_071_package_identity`).
    // Published as 1.0.13 with 0.72.0; the Messages pass-through record's Q47 bump made it 1.0.14
    // (`messages_passthrough_retires_every_published_072_package_identity`).
    // Published as 1.0.14 with 0.73.1; the family model parameters record's Q47 bump made it 1.0.15
    // (`family_model_parameters_retires_every_published_0731_package_identity`).
    // Published as 1.0.15 with 0.74.0; the Kiro image input record's Q47 bump made it 1.0.16
    // (`kiro_images_retires_every_published_074_package_identity`).
    // Published as 1.0.16 with 0.75.0; the Bailian records' Q47 bump made it 1.0.17
    // (`bailian_retires_every_published_075_package_identity`).
    // Published as 1.0.17 with 0.76.0; the Gemini signatures re-pin made it 1.0.18
    // (`gemini_signatures_retires_every_published_076_package_identity`).
    // Published as 1.0.18 with 0.77.0; the Gemini placeholder signature round made it 1.0.19
    // (`gemini_placeholder_retires_every_published_077_package_identity`).
    // Published as 1.0.19 with 0.78.0; the 0.79.0 round made it 1.0.20
    // (`qwen_tier_and_responses_stop_retires_every_published_078_package_identity`).
    // Published as 1.0.20 with 0.79.0; the 0.80.0 round made it 1.0.21
    // (`veo_spelling_and_durationless_asr_retire_every_published_079_package_identity`).
    // Published as 1.0.21 with 0.80.0; the 0.81.0 round made it 1.1.0
    // (`served_models_retires_every_published_080_package_identity`).
    // Published as 1.1.0 with 0.81.0; the 0.82.0 round made it 1.1.1
    // (`sse_line_ends_retire_every_published_081_package_identity`).
    // Published as 1.1.1 with 0.82.0; the 0.83.0 round made it 1.1.2
    // (`client_policy_headers_retire_every_published_082_package_identity`).
    // Published as 1.1.2 with 0.83.0; the 0.83.1 round made it 1.1.3
    // (`first_error_retires_every_published_083_package_identity`).
    // Published as 1.1.3 with 0.85.0; the 0.85.1 round made it 1.1.4
    // (`truncated_tool_calls_retire_every_published_085_package_identity`).
    // Published as 1.1.4 with 0.85.1; the 0.87.0 round made it 1.1.5
    // (`served_model_exclusions_retire_every_published_086_package_identity`).
    // Published as 1.1.5 with 0.87.0; the 0.88.1 round made it 1.1.6
    // (`public_usage_rules_retire_every_published_088_package_identity`).
    // Published as 1.1.6 with 0.88.1; the structured-output round made it 1.1.7
    // (`structured_output_retires_every_published_0881_package_identity`).
    // Published as 1.1.7 with 0.89.0 and 0.90.0; the tool-schema round made it 1.1.8
    // (`tool_parameter_schemas_retire_every_published_0890_package_identity`).
    // Published as 1.1.8 with 0.91.0; the toolchain round made it 1.1.9
    // (`toolchain_197_retires_every_published_0910_package_identity`).
    // Published as 1.1.9 with 0.92.0; the blocked-prompt round made it 1.1.10
    // (`blocked_prompt_retires_every_published_0920_package_identity`).
    assert_eq!(manifest.version, "1.1.10");
    assert_eq!(manifest.api_version, south_provider_api::IMAGE_WORLD);
    assert_eq!(manifest.providers.iter().collect::<Vec<_>>(), ["stability-image"]);
    assert!(manifest.declared_keys("stability-image").is_empty());
    assert_eq!(manifest.compatibility.contracts.get("media"), Some(&1));
    assert_eq!(manifest.compatibility.contracts.get("image"), Some(&1));
    assert_eq!(manifest.compatibility.south_runtime, "0.81.0"); // served_models (release 0.81.0)
    assert_eq!(compatibility_admits(&manifest, &host_range::host_range()), Ok(()));
    let mut media_1_only = host_range::host_range();
    media_1_only.contracts.insert("media".to_owned(), BTreeSet::from([1]));
    assert_eq!(compatibility_admits(&manifest, &media_1_only), Ok(()));
}

/// `image-ideogram` (I3-5, record §1) started at 1.0.0 in the image world (the Kiro step's Q47 bump
/// made it 1.0.1), family
/// `ideogram-image`, no config keys, `header_secret` only (the native `Api-Key` header), `generate`
/// only, and `contracts` `{image: 1, media: 1}`: it names no word past media 1, so it declares the
/// oldest runtime that admits its declarations, 0.57.0, as `image-azure` (which already uses
/// `header_secret` `api-key` in this world) does, and a media 1 host admits it.
#[test]
fn image_ideogram_declares_media_1_and_the_runtime_of_the_record() {
    let manifest: ComponentManifestV1 = serde_json::from_str(
        &std::fs::read_to_string(repo_root().join("components/image-ideogram/manifest.json"))
            .unwrap(),
    )
    .unwrap();
    // 1.0.1 after the Kiro step; task contract 8's Q47 bump made it 1.0.2, I3-3's 1.0.3, S-S-1's
    // 1.0.4, V3-1's 1.0.5, provider-vertex's 1.0.6 and the speech Azure OpenAI families' Q47 bump 1.0.7.
    // Published as 1.0.7 with 0.67.0; the T9 cap field's Q47 bump made it 1.0.8
    // (`t9_cap_field_retires_every_published_067_package_identity`).
    // Published as 1.0.8 with 0.68.0; the glm-coding thinking switch's Q47 bump made it 1.0.9
    // (`glm_thinking_retires_every_published_068_package_identity`).
    // Published as 1.0.9 with 0.69.0; the kimi-code family's Q47 bump made it 1.0.10
    // (`kimi_code_retires_every_published_069_package_identity`).
    // Published as 1.0.10 with 0.70.0; the Vertex task credentials' Q47 bump made it 1.0.11
    // (`task_vertex_credentials_retires_every_published_070_package_identity`).
    // Published as 1.0.11 with 0.71.0; the explicit cache reads' Q47 bump made it 1.0.12
    // (`explicit_cache_reads_retires_every_published_071_package_identity`).
    // Published as 1.0.12 with 0.72.0; the Messages pass-through record's Q47 bump made it 1.0.13
    // (`messages_passthrough_retires_every_published_072_package_identity`).
    // Published as 1.0.13 with 0.73.1; the family model parameters record's Q47 bump made it 1.0.14
    // (`family_model_parameters_retires_every_published_0731_package_identity`).
    // Published as 1.0.14 with 0.74.0; the Kiro image input record's Q47 bump made it 1.0.15
    // (`kiro_images_retires_every_published_074_package_identity`).
    // Published as 1.0.15 with 0.75.0; the Bailian records' Q47 bump made it 1.0.16
    // (`bailian_retires_every_published_075_package_identity`).
    // Published as 1.0.16 with 0.76.0; the Gemini signatures re-pin made it 1.0.17
    // (`gemini_signatures_retires_every_published_076_package_identity`).
    // Published as 1.0.17 with 0.77.0; the Gemini placeholder signature round made it 1.0.18
    // (`gemini_placeholder_retires_every_published_077_package_identity`).
    // Published as 1.0.18 with 0.78.0; the 0.79.0 round made it 1.0.19
    // (`qwen_tier_and_responses_stop_retires_every_published_078_package_identity`).
    // Published as 1.0.19 with 0.79.0; the 0.80.0 round made it 1.0.20
    // (`veo_spelling_and_durationless_asr_retire_every_published_079_package_identity`).
    // Published as 1.0.20 with 0.80.0; the 0.81.0 round made it 1.1.0
    // (`served_models_retires_every_published_080_package_identity`).
    // Published as 1.1.0 with 0.81.0; the 0.82.0 round made it 1.1.1
    // (`sse_line_ends_retire_every_published_081_package_identity`).
    // Published as 1.1.1 with 0.82.0; the 0.83.0 round made it 1.1.2
    // (`client_policy_headers_retire_every_published_082_package_identity`).
    // Published as 1.1.2 with 0.83.0; the 0.83.1 round made it 1.1.3
    // (`first_error_retires_every_published_083_package_identity`).
    // Published as 1.1.3 with 0.85.0; the 0.85.1 round made it 1.1.4
    // (`truncated_tool_calls_retire_every_published_085_package_identity`).
    // Published as 1.1.4 with 0.85.1; the 0.87.0 round made it 1.1.5
    // (`served_model_exclusions_retire_every_published_086_package_identity`).
    // Published as 1.1.5 with 0.87.0; the 0.88.1 round made it 1.1.6
    // (`public_usage_rules_retire_every_published_088_package_identity`).
    // Published as 1.1.6 with 0.88.1; the structured-output round made it 1.1.7
    // (`structured_output_retires_every_published_0881_package_identity`).
    // Published as 1.1.7 with 0.89.0 and 0.90.0; the tool-schema round made it 1.1.8
    // (`tool_parameter_schemas_retire_every_published_0890_package_identity`).
    // Published as 1.1.8 with 0.91.0; the toolchain round made it 1.1.9
    // (`toolchain_197_retires_every_published_0910_package_identity`).
    // Published as 1.1.9 with 0.92.0; the blocked-prompt round made it 1.1.10
    // (`blocked_prompt_retires_every_published_0920_package_identity`).
    assert_eq!(manifest.version, "1.1.10");
    assert_eq!(manifest.api_version, south_provider_api::IMAGE_WORLD);
    assert_eq!(manifest.providers.iter().collect::<Vec<_>>(), ["ideogram-image"]);
    assert!(manifest.declared_keys("ideogram-image").is_empty());
    assert_eq!(manifest.auth_arms.iter().collect::<Vec<_>>(), ["header_secret"]);
    assert_eq!(manifest.compatibility.contracts.get("media"), Some(&1));
    assert_eq!(manifest.compatibility.contracts.get("image"), Some(&1));
    assert_eq!(manifest.compatibility.south_runtime, "0.81.0"); // served_models (release 0.81.0)
    assert_eq!(compatibility_admits(&manifest, &host_range::host_range()), Ok(()));
    let mut media_1_only = host_range::host_range();
    media_1_only.contracts.insert("media".to_owned(), BTreeSet::from([1]));
    assert_eq!(compatibility_admits(&manifest, &media_1_only), Ok(()));
}

/// `image-xai` (I3-7, record `2026-10-15-image-i3-7-xai.md` §1) starts at 1.0.0 in the image
/// world: family `xai-image`, no config keys, `bearer` only (the native OpenAI-compatible
/// `Authorization` header), `generate` and `edit`, and `contracts` `{image: 1, media: 1}`. It names
/// no word past media 1 (its only transform is `as_is`), so it declares the oldest runtime that
/// admits its declarations, 0.57.0, as `image-azure` and `image-ideogram` do, and a media 1 host
/// admits it.
#[test]
fn image_xai_declares_media_1_bearer_and_the_runtime_of_the_record() {
    let manifest: ComponentManifestV1 = serde_json::from_str(
        &std::fs::read_to_string(repo_root().join("components/image-xai/manifest.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(manifest.name, "image-xai");
    // Published as 1.0.0 with 0.66.0; the speech Azure OpenAI families' Q47 bump made it 1.0.1.
    // Published as 1.0.1 with 0.67.0; the T9 cap field's Q47 bump made it 1.0.2
    // (`t9_cap_field_retires_every_published_067_package_identity`).
    // Published as 1.0.2 with 0.68.0; the glm-coding thinking switch's Q47 bump made it 1.0.3
    // (`glm_thinking_retires_every_published_068_package_identity`).
    // Published as 1.0.3 with 0.69.0; the kimi-code family's Q47 bump made it 1.0.4
    // (`kimi_code_retires_every_published_069_package_identity`).
    // Published as 1.0.4 with 0.70.0; the Vertex task credentials' Q47 bump made it 1.0.5
    // (`task_vertex_credentials_retires_every_published_070_package_identity`).
    // Published as 1.0.5 with 0.71.0; the explicit cache reads' Q47 bump made it 1.0.6
    // (`explicit_cache_reads_retires_every_published_071_package_identity`).
    // Published as 1.0.6 with 0.72.0; the Messages pass-through record's Q47 bump made it 1.0.7
    // (`messages_passthrough_retires_every_published_072_package_identity`).
    // Published as 1.0.7 with 0.73.1; the family model parameters record's Q47 bump made it 1.0.8
    // (`family_model_parameters_retires_every_published_0731_package_identity`).
    // Published as 1.0.8 with 0.74.0; the Kiro image input record's Q47 bump made it 1.0.9
    // (`kiro_images_retires_every_published_074_package_identity`).
    // Published as 1.0.9 with 0.75.0; the Bailian records' Q47 bump made it 1.0.10
    // (`bailian_retires_every_published_075_package_identity`).
    // Published as 1.0.10 with 0.76.0; the Gemini signatures re-pin made it 1.0.11
    // (`gemini_signatures_retires_every_published_076_package_identity`).
    // Published as 1.0.11 with 0.77.0; the Gemini placeholder signature round made it 1.0.12
    // (`gemini_placeholder_retires_every_published_077_package_identity`).
    // Published as 1.0.12 with 0.78.0; the 0.79.0 round made it 1.0.13
    // (`qwen_tier_and_responses_stop_retires_every_published_078_package_identity`).
    // Published as 1.0.13 with 0.79.0; the 0.80.0 round made it 1.0.14
    // (`veo_spelling_and_durationless_asr_retire_every_published_079_package_identity`).
    // Published as 1.0.14 with 0.80.0; the 0.81.0 round made it 1.1.0
    // (`served_models_retires_every_published_080_package_identity`).
    // Published as 1.1.0 with 0.81.0; the 0.82.0 round made it 1.1.1
    // (`sse_line_ends_retire_every_published_081_package_identity`).
    // Published as 1.1.1 with 0.82.0; the 0.83.0 round made it 1.1.2
    // (`client_policy_headers_retire_every_published_082_package_identity`).
    // Published as 1.1.2 with 0.83.0; the 0.83.1 round made it 1.1.3
    // (`first_error_retires_every_published_083_package_identity`).
    // Published as 1.1.3 with 0.85.0; the 0.85.1 round made it 1.1.4
    // (`truncated_tool_calls_retire_every_published_085_package_identity`).
    // Published as 1.1.4 with 0.85.1; the 0.87.0 round made it 1.1.5
    // (`served_model_exclusions_retire_every_published_086_package_identity`).
    // Published as 1.1.5 with 0.87.0; the 0.88.1 round made it 1.1.6
    // (`public_usage_rules_retire_every_published_088_package_identity`).
    // Published as 1.1.6 with 0.88.1; the structured-output round made it 1.1.7
    // (`structured_output_retires_every_published_0881_package_identity`).
    // Published as 1.1.7 with 0.89.0 and 0.90.0; the tool-schema round made it 1.1.8
    // (`tool_parameter_schemas_retire_every_published_0890_package_identity`).
    // Published as 1.1.8 with 0.91.0; the toolchain round made it 1.1.9
    // (`toolchain_197_retires_every_published_0910_package_identity`).
    // Published as 1.1.9 with 0.92.0; the blocked-prompt round made it 1.1.10
    // (`blocked_prompt_retires_every_published_0920_package_identity`).
    assert_eq!(manifest.version, "1.1.10");
    assert_eq!(manifest.api_version, south_provider_api::IMAGE_WORLD);
    assert_eq!(manifest.providers.iter().collect::<Vec<_>>(), ["xai-image"]);
    assert_eq!(manifest.capabilities.iter().collect::<Vec<_>>(), ["edit", "generate"]);
    assert!(manifest.declared_keys("xai-image").is_empty());
    assert_eq!(manifest.auth_arms.iter().collect::<Vec<_>>(), ["bearer"]);
    assert_eq!(manifest.compatibility.contracts.get("media"), Some(&1));
    assert_eq!(manifest.compatibility.contracts.get("image"), Some(&1));
    assert_eq!(manifest.compatibility.south_runtime, "0.81.0"); // served_models (release 0.81.0)
    assert_eq!(compatibility_admits(&manifest, &host_range::host_range()), Ok(()));
    let mut media_1_only = host_range::host_range();
    media_1_only.contracts.insert("media".to_owned(), BTreeSet::from([1]));
    assert_eq!(compatibility_admits(&manifest, &media_1_only), Ok(()));
}

/// `image-vertex` (I3-3, record §1) starts at 1.0.0 in the image world, family `vertex-ai-image`,
/// `bearer` only, `generate` only. It shares `image-gemini`'s module and so names the transform word
/// `data_url_payload`: it declares `contracts.media` 2, which a media 1 host refuses through the
/// contract number. It is the first image package with a credential recipe; its config keys and
/// `credentials` section are `embeddings-vertex`'s (record §4), which the image world has admitted
/// since 0.52.0 (record §2). Its `south_runtime` is 0.59.0, the oldest runtime it needs: that
/// release shipped `contracts.media` 2 (record, Implementation; `image-gemini` declares the same).
#[test]
fn image_vertex_declares_media_2_the_vertex_recipe_and_the_media_2_runtime() {
    let read = |name: &str| -> ComponentManifestV1 {
        serde_json::from_str(
            &std::fs::read_to_string(
                repo_root().join("components").join(name).join("manifest.json"),
            )
            .unwrap(),
        )
        .unwrap()
    };
    let (manifest, embeddings) = (read("image-vertex"), read("embeddings-vertex"));
    // Published as 1.0.0 with 0.63.0; S-S-1's Q47 bump made it 1.0.1, V3-1's 1.0.2,
    // provider-vertex's 1.0.3 and the speech Azure OpenAI families' Q47 bump 1.0.4.
    // Published as 1.0.4 with 0.67.0; the T9 cap field's Q47 bump made it 1.0.5
    // (`t9_cap_field_retires_every_published_067_package_identity`).
    // Published as 1.0.5 with 0.68.0; the glm-coding thinking switch's Q47 bump made it 1.0.6
    // (`glm_thinking_retires_every_published_068_package_identity`).
    // Published as 1.0.6 with 0.69.0; the kimi-code family's Q47 bump made it 1.0.7
    // (`kimi_code_retires_every_published_069_package_identity`).
    // Published as 1.0.7 with 0.70.0; the Vertex task credentials' Q47 bump made it 1.0.8
    // (`task_vertex_credentials_retires_every_published_070_package_identity`).
    // Published as 1.0.8 with 0.71.0; the explicit cache reads' Q47 bump made it 1.0.9
    // (`explicit_cache_reads_retires_every_published_071_package_identity`).
    // Published as 1.0.9 with 0.72.0; the Messages pass-through record's Q47 bump made it 1.0.10
    // (`messages_passthrough_retires_every_published_072_package_identity`).
    // Published as 1.0.10 with 0.73.1; the family model parameters record's Q47 bump made it 1.0.11
    // (`family_model_parameters_retires_every_published_0731_package_identity`).
    // Published as 1.0.11 with 0.74.0; the Kiro image input record's Q47 bump made it 1.0.12
    // (`kiro_images_retires_every_published_074_package_identity`).
    // Published as 1.0.12 with 0.75.0; the Bailian records' Q47 bump made it 1.0.13
    // (`bailian_retires_every_published_075_package_identity`).
    // Published as 1.0.13 with 0.76.0; the Gemini signatures re-pin made it 1.0.14
    // (`gemini_signatures_retires_every_published_076_package_identity`).
    // Published as 1.0.14 with 0.77.0; the Gemini placeholder signature round made it 1.0.15
    // (`gemini_placeholder_retires_every_published_077_package_identity`).
    // Published as 1.0.15 with 0.78.0; the 0.79.0 round made it 1.0.16
    // (`qwen_tier_and_responses_stop_retires_every_published_078_package_identity`).
    // Published as 1.0.16 with 0.79.0; the 0.80.0 round made it 1.0.17
    // (`veo_spelling_and_durationless_asr_retire_every_published_079_package_identity`).
    // Published as 1.0.17 with 0.80.0; the 0.81.0 round made it 1.1.0
    // (`served_models_retires_every_published_080_package_identity`).
    // Published as 1.1.0 with 0.81.0; the 0.82.0 round made it 1.1.1
    // (`sse_line_ends_retire_every_published_081_package_identity`).
    // Published as 1.1.1 with 0.82.0; the 0.83.0 round made it 1.1.2
    // (`client_policy_headers_retire_every_published_082_package_identity`).
    // Published as 1.1.2 with 0.83.0; the 0.83.1 round made it 1.1.3
    // (`first_error_retires_every_published_083_package_identity`).
    // Published as 1.1.3 with 0.85.0; the 0.85.1 round made it 1.1.4
    // (`truncated_tool_calls_retire_every_published_085_package_identity`).
    // Published as 1.1.4 with 0.85.1; the 0.87.0 round made it 1.1.5
    // (`served_model_exclusions_retire_every_published_086_package_identity`).
    // Published as 1.1.5 with 0.87.0; the 0.88.1 round made it 1.1.6
    // (`public_usage_rules_retire_every_published_088_package_identity`).
    // Published as 1.1.6 with 0.88.1; the structured-output round made it 1.1.7
    // (`structured_output_retires_every_published_0881_package_identity`).
    // Published as 1.1.7 with 0.89.0 and 0.90.0; the tool-schema round made it 1.1.8
    // (`tool_parameter_schemas_retire_every_published_0890_package_identity`).
    // Published as 1.1.8 with 0.91.0; the toolchain round made it 1.1.9
    // (`toolchain_197_retires_every_published_0910_package_identity`).
    // Published as 1.1.9 with 0.92.0; the blocked-prompt round made it 1.1.10
    // (`blocked_prompt_retires_every_published_0920_package_identity`).
    assert_eq!(manifest.version, "1.1.10");
    assert_eq!(manifest.api_version, south_provider_api::IMAGE_WORLD);
    assert_eq!(manifest.providers.iter().collect::<Vec<_>>(), ["vertex-ai-image"]);
    assert_eq!(manifest.auth_arms.iter().collect::<Vec<_>>(), ["bearer"]);
    assert_eq!(
        manifest.declared_keys("vertex-ai-image"),
        BTreeSet::from(["project", "project_id", "region"])
    );
    assert_eq!(manifest.credentials, embeddings.credentials);
    assert_eq!(manifest.config_schema["vertex-ai-image"], embeddings.config_schema["vertex-ai"]);
    assert_eq!(manifest.compatibility.contracts.get("media"), Some(&2));
    assert_eq!(manifest.compatibility.contracts.get("image"), Some(&1));
    // The oldest runtime it needs: `contracts.media` 2 first shipped in 0.59.0 (as `image-gemini`),
    // and nothing else it declares is newer (the image world's value channel is 0.52.0).
    assert_eq!(manifest.compatibility.south_runtime, "0.81.0"); // served_models (release 0.81.0)
    assert_eq!(compatibility_admits(&manifest, &host_range::host_range()), Ok(()));
    let mut media_1_only = host_range::host_range();
    media_1_only.contracts.insert("media".to_owned(), BTreeSet::from([1]));
    assert!(matches!(
        compatibility_admits(&manifest, &media_1_only),
        Err(CompatibilityMismatchV2::Contract { declared: 2, .. })
    ));
}

/// `provider-vertex` (design record `2026-10-15-provider-vertex.md` §3) starts at 1.0.0 in the
/// provider world, family `vertex-ai` (VX-Q2), `bearer` only, `provider-gemini`'s capabilities. Its
/// config keys and `credentials` section are `image-vertex`'s, so one provider row and one
/// credential serve every Vertex package. It declares the oldest runtime that admits its
/// declarations (record §7): `north_request_passthrough` is a 0.60.0 manifest field, which an older
/// runtime refuses as unknown, so 0.60.0; the minted slot and the `vertex_sa` recipe are older.
#[test]
fn provider_vertex_declares_the_vertex_recipe_and_the_runtime_of_its_newest_declaration() {
    let read = |name: &str| -> ComponentManifestV1 {
        serde_json::from_str(
            &std::fs::read_to_string(
                repo_root().join("components").join(name).join("manifest.json"),
            )
            .unwrap(),
        )
        .unwrap()
    };
    let (manifest, image) = (read("provider-vertex"), read("image-vertex"));
    // Published as 1.0.0 with 0.66.0; the speech Azure OpenAI families' Q47 bump made it 1.0.1.
    // Published as 1.0.1 with 0.67.0; the T9 cap field's Q47 bump made it 1.0.2
    // (`t9_cap_field_retires_every_published_067_package_identity`).
    // Published as 1.0.2 with 0.68.0; the glm-coding thinking switch's Q47 bump made it 1.0.3
    // (`glm_thinking_retires_every_published_068_package_identity`).
    // Published as 1.0.3 with 0.69.0; the kimi-code family's Q47 bump made it 1.0.4
    // (`kimi_code_retires_every_published_069_package_identity`).
    // Published as 1.0.4 with 0.70.0; the Vertex task credentials' Q47 bump made it 1.0.5
    // (`task_vertex_credentials_retires_every_published_070_package_identity`).
    // Published as 1.0.5 with 0.71.0; the explicit cache reads' Q47 bump made it 1.0.6
    // (`explicit_cache_reads_retires_every_published_071_package_identity`).
    // Published as 1.0.6 with 0.72.0; the Messages pass-through record's minor made it 1.1.0
    // (`messages_passthrough_retires_every_published_072_package_identity`).
    // Published as 1.1.0 with 0.73.1; the family model parameters record's minor made it 1.2.0
    // (`family_model_parameters_retires_every_published_0731_package_identity`).
    // Published as 1.2.0 with 0.74.0; the Kiro image input record's Q47 bump made it 1.2.1
    // (`kiro_images_retires_every_published_074_package_identity`).
    // Published as 1.2.1 with 0.75.0; the Bailian records' Q47 bump made it 1.2.2
    // (`bailian_retires_every_published_075_package_identity`).
    // Published as 1.2.2 with 0.76.0; the Gemini signatures re-pin made it 1.3.0
    // (`gemini_signatures_retires_every_published_076_package_identity`).
    // Published as 1.3.0 with 0.77.0; the Gemini placeholder signature round made it 1.4.0
    // (`gemini_placeholder_retires_every_published_077_package_identity`).
    // Published as 1.4.0 with 0.78.0; the 0.79.0 round made it 1.4.1
    // (`qwen_tier_and_responses_stop_retires_every_published_078_package_identity`).
    // Published as 1.4.1 with 0.79.0; the 0.80.0 round made it 1.4.2
    // (`veo_spelling_and_durationless_asr_retire_every_published_079_package_identity`).
    // Published as 1.4.2 with 0.80.0; the 0.81.0 round made it 1.4.3
    // (`served_models_retires_every_published_080_package_identity`).
    // Published as 1.4.3 with 0.81.0; the 0.82.0 round made it 1.4.4
    // (`sse_line_ends_retire_every_published_081_package_identity`).
    // Published as 1.4.4 with 0.82.0; the 0.83.0 round made it 1.4.5
    // (`client_policy_headers_retire_every_published_082_package_identity`).
    // Published as 1.4.5 with 0.83.0; the 0.83.1 round made it 1.4.6
    // (`first_error_retires_every_published_083_package_identity`).
    // Published as 1.4.6 with 0.85.0; the 0.85.1 round made it 1.4.7
    // (`truncated_tool_calls_retire_every_published_085_package_identity`).
    // Published as 1.4.7 with 0.85.1; the 0.87.0 round made it 1.4.8
    // (`served_model_exclusions_retire_every_published_086_package_identity`).
    // Published as 1.4.8 with 0.87.0; the 0.88.1 round made it 1.4.9
    // (`public_usage_rules_retire_every_published_088_package_identity`).
    // Published as 1.4.9 with 0.88.1; the structured-output round made it 1.5.0
    // (`structured_output_retires_every_published_0881_package_identity`).
    // Published as 1.5.0 with 0.89.0 and 0.90.0; the tool-schema round made it 1.5.1
    // (`tool_parameter_schemas_retire_every_published_0890_package_identity`).
    // Published as 1.5.1 with 0.91.0; the toolchain round made it 1.5.2
    // (`toolchain_197_retires_every_published_0910_package_identity`).
    // Published as 1.5.2 with 0.92.0; the blocked-prompt round made it 1.5.3
    // (`blocked_prompt_retires_every_published_0920_package_identity`).
    assert_eq!(manifest.version, "1.5.3");
    assert_eq!(manifest.api_version, south_provider_api::PROVIDER_WORLD);
    assert_eq!(manifest.providers.iter().collect::<Vec<_>>(), ["vertex-ai"]);
    assert_eq!(manifest.auth_arms.iter().collect::<Vec<_>>(), ["bearer"]);
    assert_eq!(manifest.capabilities, read("provider-gemini").capabilities);
    assert_eq!(
        manifest.declared_keys("vertex-ai"),
        BTreeSet::from(["project", "project_id", "region"])
    );
    assert_eq!(manifest.credentials, image.credentials);
    assert_eq!(manifest.config_schema["vertex-ai"], image.config_schema["vertex-ai-image"]);
    assert!(manifest.north_request_passthrough.contains_key("vertex-ai"));
    // 1.1.0 declares `count_tokens`, first parsed by 0.73.0 (record
    // `2026-10-17-messages-passthrough-and-count-tokens.md` §8.1); 1.2.0 declares
    // `model_parameters` (record `2026-10-18-family-model-parameters.md` §7), first parsed by 0.74.0.
    assert_eq!(manifest.compatibility.south_runtime, "0.77.0");
    assert!(manifest.compatibility.contracts.is_empty());
    assert_eq!(compatibility_admits(&manifest, &host_range::host_range()), Ok(()));
    let mut on_059 = host_range::host_range();
    "0.59.0".clone_into(&mut on_059.south_runtime);
    assert!(matches!(
        compatibility_admits(&manifest, &on_059),
        Err(CompatibilityMismatchV2::SouthRuntimeAboveHost { .. })
    ));
}

/// `image-reve` (I3-6, design record `2026-10-13-image-i3-6-reve.md` §1) starts at 1.0.0 in the
/// image world, family `reve-image` (RV-Q6), no config keys, `bearer` only (the native arm sends
/// `Authorization: Bearer`), `generate` and `edit` (RV-Q1), and `contracts` `{image: 1, media: 1}`:
/// the `credits` form and `charged_failure` exist since the world shipped (0.52.0) and it names no
/// media word past 1, so it declares the oldest runtime that admits its declarations, 0.57.0
/// (`canonical_ir` 4), as `image-azure` and `image-ideogram` do, and a media 1 host admits it.
#[test]
fn image_reve_declares_media_1_and_the_runtime_of_the_record() {
    let manifest: ComponentManifestV1 = serde_json::from_str(
        &std::fs::read_to_string(repo_root().join("components/image-reve/manifest.json")).unwrap(),
    )
    .unwrap();
    // Published as 1.0.0 with 0.66.0; the speech Azure OpenAI families' Q47 bump made it 1.0.1.
    // Published as 1.0.1 with 0.67.0; the T9 cap field's Q47 bump made it 1.0.2
    // (`t9_cap_field_retires_every_published_067_package_identity`).
    // Published as 1.0.2 with 0.68.0; the glm-coding thinking switch's Q47 bump made it 1.0.3
    // (`glm_thinking_retires_every_published_068_package_identity`).
    // Published as 1.0.3 with 0.69.0; the kimi-code family's Q47 bump made it 1.0.4
    // (`kimi_code_retires_every_published_069_package_identity`).
    // Published as 1.0.4 with 0.70.0; the Vertex task credentials' Q47 bump made it 1.0.5
    // (`task_vertex_credentials_retires_every_published_070_package_identity`).
    // Published as 1.0.5 with 0.71.0; the explicit cache reads' Q47 bump made it 1.0.6
    // (`explicit_cache_reads_retires_every_published_071_package_identity`).
    // Published as 1.0.6 with 0.72.0; the Messages pass-through record's Q47 bump made it 1.0.7
    // (`messages_passthrough_retires_every_published_072_package_identity`).
    // Published as 1.0.7 with 0.73.1; the family model parameters record's Q47 bump made it 1.0.8
    // (`family_model_parameters_retires_every_published_0731_package_identity`).
    // Published as 1.0.8 with 0.74.0; the Kiro image input record's Q47 bump made it 1.0.9
    // (`kiro_images_retires_every_published_074_package_identity`).
    // Published as 1.0.9 with 0.75.0; the Bailian records' Q47 bump made it 1.0.10
    // (`bailian_retires_every_published_075_package_identity`).
    // Published as 1.0.10 with 0.76.0; the Gemini signatures re-pin made it 1.0.11
    // (`gemini_signatures_retires_every_published_076_package_identity`).
    // Published as 1.0.11 with 0.77.0; the Gemini placeholder signature round made it 1.0.12
    // (`gemini_placeholder_retires_every_published_077_package_identity`).
    // Published as 1.0.12 with 0.78.0; the 0.79.0 round made it 1.0.13
    // (`qwen_tier_and_responses_stop_retires_every_published_078_package_identity`).
    // Published as 1.0.13 with 0.79.0; the 0.80.0 round made it 1.0.14
    // (`veo_spelling_and_durationless_asr_retire_every_published_079_package_identity`).
    // Published as 1.0.14 with 0.80.0; the 0.81.0 round made it 1.1.0
    // (`served_models_retires_every_published_080_package_identity`).
    // Published as 1.1.0 with 0.81.0; the 0.82.0 round made it 1.1.1
    // (`sse_line_ends_retire_every_published_081_package_identity`).
    // Published as 1.1.1 with 0.82.0; the 0.83.0 round made it 1.1.2
    // (`client_policy_headers_retire_every_published_082_package_identity`).
    // Published as 1.1.2 with 0.83.0; the 0.83.1 round made it 1.1.3
    // (`first_error_retires_every_published_083_package_identity`).
    // Published as 1.1.3 with 0.85.0; the 0.85.1 round made it 1.1.4
    // (`truncated_tool_calls_retire_every_published_085_package_identity`).
    // Published as 1.1.4 with 0.85.1; the 0.87.0 round made it 1.1.5
    // (`served_model_exclusions_retire_every_published_086_package_identity`).
    // Published as 1.1.5 with 0.87.0; the 0.88.1 round made it 1.1.6
    // (`public_usage_rules_retire_every_published_088_package_identity`).
    // Published as 1.1.6 with 0.88.1; the structured-output round made it 1.1.7
    // (`structured_output_retires_every_published_0881_package_identity`).
    // Published as 1.1.7 with 0.89.0 and 0.90.0; the tool-schema round made it 1.1.8
    // (`tool_parameter_schemas_retire_every_published_0890_package_identity`).
    // Published as 1.1.8 with 0.91.0; the toolchain round made it 1.1.9
    // (`toolchain_197_retires_every_published_0910_package_identity`).
    // Published as 1.1.9 with 0.92.0; the blocked-prompt round made it 1.1.10
    // (`blocked_prompt_retires_every_published_0920_package_identity`).
    assert_eq!(manifest.version, "1.1.10");
    assert_eq!(manifest.api_version, south_provider_api::IMAGE_WORLD);
    assert_eq!(manifest.providers.iter().collect::<Vec<_>>(), ["reve-image"]);
    assert!(manifest.declared_keys("reve-image").is_empty());
    assert_eq!(manifest.auth_arms.iter().collect::<Vec<_>>(), ["bearer"]);
    assert_eq!(manifest.compatibility.contracts.get("media"), Some(&1));
    assert_eq!(manifest.compatibility.contracts.get("image"), Some(&1));
    assert_eq!(manifest.compatibility.south_runtime, "0.81.0"); // served_models (release 0.81.0)
    assert_eq!(compatibility_admits(&manifest, &host_range::host_range()), Ok(()));
    let mut media_1_only = host_range::host_range();
    media_1_only.contracts.insert("media".to_owned(), BTreeSet::from([1]));
    assert_eq!(compatibility_admits(&manifest, &media_1_only), Ok(()));
}

/// `image-openai-compatible` (design record `2026-10-16-image-openai-compatible.md` §7, §10 and §11)
/// starts at 1.0.0 in the image world with the families `openai-compatible`, `azure-openai-v1`,
/// `azure-openai-dated` (step 1) and `glm-coding` (step 2; OCI-Q1 (b)), `bearer` and
/// `header_secret` (the Azure `api-key`), the dated family's `api_version` key, the `glm-coding`
/// user-agent, and `contracts` `{image: 1, media: 1}`. It stayed 1.0.0 through step 2: no release
/// had published it, so the first published identity (0.70.0) carries all four families.
///
/// Runtime: everything step 1 declares was admitted by the image world as it shipped in 0.52.0,
/// so 0.57.0 (`canonical_ir` 4) would do; the `glm-coding` `user_agent` is admitted only by the
/// image world of `south-provider-api` 0.60.0, first shipped in south 0.70.0, so no earlier
/// runtime's gate ① admits this manifest (each refuses it as a provider-world declaration: fail
/// closed). Following the 0.60.0 and 0.67.0 precedents (record §11), the feature branch left the
/// declaration at 0.57.0 and the 0.70.0 release commit raised it to 0.70.0, with
/// `declared_runtime_now` and this assertion.
#[test]
fn image_openai_compatible_declares_media_1_and_the_runtime_of_the_record() {
    let manifest: ComponentManifestV1 = serde_json::from_str(
        &std::fs::read_to_string(
            repo_root().join("components/image-openai-compatible/manifest.json"),
        )
        .unwrap(),
    )
    .unwrap();
    // Published as 1.0.0 with 0.70.0; the Vertex task credentials' Q47 bump made it 1.0.1
    // (`task_vertex_credentials_retires_every_published_070_package_identity`).
    // Published as 1.0.1 with 0.71.0; the explicit cache reads' Q47 bump made it 1.0.2
    // (`explicit_cache_reads_retires_every_published_071_package_identity`).
    // Published as 1.0.2 with 0.72.0; the Messages pass-through record's Q47 bump made it 1.0.3
    // (`messages_passthrough_retires_every_published_072_package_identity`).
    // Published as 1.0.3 with 0.73.1; the family model parameters record's Q47 bump made it 1.0.4
    // (`family_model_parameters_retires_every_published_0731_package_identity`).
    // Published as 1.0.4 with 0.74.0; the Kiro image input record's Q47 bump made it 1.0.5
    // (`kiro_images_retires_every_published_074_package_identity`).
    // Published as 1.0.5 with 0.75.0; the Bailian records' Q47 bump made it 1.0.6
    // (`bailian_retires_every_published_075_package_identity`).
    // Published as 1.0.6 with 0.76.0; the Gemini signatures re-pin made it 1.0.7
    // (`gemini_signatures_retires_every_published_076_package_identity`).
    // Published as 1.0.7 with 0.77.0; the Gemini placeholder signature round made it 1.0.8
    // (`gemini_placeholder_retires_every_published_077_package_identity`).
    // Published as 1.0.8 with 0.78.0; the 0.79.0 round made it 1.0.9
    // (`qwen_tier_and_responses_stop_retires_every_published_078_package_identity`).
    // Published as 1.0.9 with 0.79.0; the 0.80.0 round made it 1.0.10
    // (`veo_spelling_and_durationless_asr_retire_every_published_079_package_identity`).
    // Published as 1.0.10 with 0.80.0; the 0.81.0 round made it 1.1.0
    // (`served_models_retires_every_published_080_package_identity`).
    // Published as 1.1.0 with 0.81.0; the 0.82.0 round made it 1.1.1
    // (`sse_line_ends_retire_every_published_081_package_identity`).
    // Published as 1.1.1 with 0.82.0; the 0.83.0 round made it 1.1.2
    // (`client_policy_headers_retire_every_published_082_package_identity`).
    // Published as 1.1.2 with 0.83.0; the 0.83.1 round made it 1.1.3
    // (`first_error_retires_every_published_083_package_identity`).
    // Published as 1.1.3 with 0.85.0; the 0.85.1 round made it 1.1.4
    // (`truncated_tool_calls_retire_every_published_085_package_identity`).
    // Published as 1.1.4 with 0.85.1; the 0.87.0 round made it 1.1.5
    // (`served_model_exclusions_retire_every_published_086_package_identity`).
    // Published as 1.1.5 with 0.87.0; the 0.88.1 round made it 1.1.6
    // (`public_usage_rules_retire_every_published_088_package_identity`).
    // Published as 1.1.6 with 0.88.1; the structured-output round made it 1.1.7
    // (`structured_output_retires_every_published_0881_package_identity`).
    // Published as 1.1.7 with 0.89.0 and 0.90.0; the tool-schema round made it 1.1.8
    // (`tool_parameter_schemas_retire_every_published_0890_package_identity`).
    // Published as 1.1.8 with 0.91.0; the toolchain round made it 1.1.9
    // (`toolchain_197_retires_every_published_0910_package_identity`).
    // Published as 1.1.9 with 0.92.0; the blocked-prompt round made it 1.1.10
    // (`blocked_prompt_retires_every_published_0920_package_identity`).
    assert_eq!(manifest.version, "1.1.10");
    assert_eq!(
        manifest.version,
        south_component_conformance::reference_openai_compatible_image::VERSION
    );
    assert_eq!(manifest.api_version, south_provider_api::IMAGE_WORLD);
    assert_eq!(
        manifest.providers,
        ["openai-compatible", "azure-openai-v1", "azure-openai-dated", "glm-coding"]
    );
    assert_eq!(manifest.capabilities.iter().collect::<Vec<_>>(), ["edit", "generate"]);
    assert_eq!(manifest.auth_arms.iter().collect::<Vec<_>>(), ["bearer", "header_secret"]);
    assert!(manifest.declared_keys("openai-compatible").is_empty());
    assert!(manifest.declared_keys("azure-openai-v1").is_empty());
    assert!(manifest.declared_keys("glm-coding").is_empty());
    assert_eq!(
        manifest.declared_keys("azure-openai-dated").into_iter().collect::<Vec<_>>(),
        ["api_version"]
    );
    assert_eq!(manifest.user_agent.keys().collect::<Vec<_>>(), ["glm-coding"]);
    assert_eq!(manifest.user_agent_for("glm-coding"), Some("opencode/1.15.6"));
    assert_eq!(manifest.compatibility.contracts.get("media"), Some(&1));
    assert_eq!(manifest.compatibility.contracts.get("image"), Some(&1));
    // Raised by the 0.70.0 release commit: the image world admits `user_agent` from 0.70.0 (see above).
    assert_eq!(manifest.compatibility.south_runtime, "0.81.0"); // served_models (release 0.81.0)
    assert_eq!(compatibility_admits(&manifest, &host_range::host_range()), Ok(()));
    let mut media_1_only = host_range::host_range();
    media_1_only.contracts.insert("media".to_owned(), BTreeSet::from([1]));
    assert_eq!(compatibility_admits(&manifest, &media_1_only), Ok(()));
}

/// KC1 record §5: the two Anthropic-family packages read the host's per-tenant end-user hash
/// (`end_user_hash`, mapped to `metadata.user_id`); the Kiro record (§4.5, boundary §13.8) has
/// `provider-kiro` read the attempt id (`attempt_id`, its `conversationId`); no other package
/// declares a host value.
#[test]
fn only_the_records_that_decided_a_host_value_declare_one() {
    for package in shipped_packages() {
        let manifest: ComponentManifestV1 =
            serde_json::from_str(&std::fs::read_to_string(package.join("manifest.json")).unwrap())
                .unwrap();
        let expected: &[&str] = match manifest.name.as_str() {
            "provider-anthropic" | "provider-anthropic-bedrock-invoke" => &["end_user_hash"],
            "provider-kiro" => &["attempt_id"],
            _ => &[],
        };
        assert_eq!(manifest.host_values, expected, "{}", manifest.name);
    }
}

/// The Kiro step (design record `2026-09-30-kiro-provider-component.md`, accepted 2026-10-13) adds
/// the `provider-kiro` reference to `south-component-conformance` (0.59.0 → 0.60.0), which every
/// guest links, so every `component.wasm` changes: each identity published with 0.61.0 retires. No
/// published package changes behaviour: each takes a patch and keeps its `south_runtime` and its
/// `contracts`.
#[test]
fn kiro_retires_every_published_061_package_identity() {
    for (name, published, _kiro) in [
        ("provider-openai-compatible", "2.6.4", "2.6.5"),
        ("provider-anthropic", "1.1.4", "1.1.5"),
        ("provider-anthropic-bedrock-invoke", "1.1.4", "1.1.5"),
        ("provider-gemini", "1.3.4", "1.3.5"),
        ("provider-bedrock-converse", "1.1.4", "1.1.5"),
        ("provider-bedrock-converse-bearer", "1.1.4", "1.1.5"),
        ("provider-openai-responses", "1.3.4", "1.3.5"),
        ("task-kling", "1.0.21", "1.0.22"),
        ("task-kling-v2", "0.32.19", "0.32.20"),
        ("task-minimax-v2", "0.31.18", "0.31.19"),
        ("task-bailian-v2", "0.31.18", "0.31.19"),
        ("task-xai-v2", "0.35.18", "0.35.19"),
        ("task-byteplus-v2", "0.36.18", "0.36.19"),
        ("task-veo-v2", "0.35.18", "0.35.19"),
        ("task-wan-image-v2", "0.35.18", "0.35.19"),
        ("task-gmi-image-v2", "0.35.18", "0.35.19"),
        ("embeddings-openai-compatible", "1.0.12", "1.0.13"),
        ("embeddings-gemini", "1.1.9", "1.1.10"),
        ("embeddings-vertex", "1.0.11", "1.0.12"),
        ("image-azure", "1.0.8", "1.0.9"),
        ("image-minimax", "1.0.3", "1.0.4"),
        ("image-qwen", "1.0.3", "1.0.4"),
        ("image-gemini", "1.0.2", "1.0.3"),
        ("image-stability", "1.0.1", "1.0.2"),
        ("image-ideogram", "1.0.0", "1.0.1"),
    ] {
        let manifest: ComponentManifestV1 = serde_json::from_str(
            &std::fs::read_to_string(
                repo_root().join("components").join(name).join("manifest.json"),
            )
            .unwrap(),
        )
        .unwrap();
        assert_ne!(manifest.version, published, "{name} reused its published identity");
        let media = if name == "image-gemini" { 2 } else { 1 };
        assert_eq!(
            manifest.compatibility.south_runtime,
            declared_runtime_now(name),
            "{name}: the Kiro step moves no runtime"
        );
        if manifest.api_version == south_provider_api::IMAGE_WORLD {
            assert_eq!(manifest.compatibility.contracts.get("media"), Some(&media), "{name}");
        }
        assert_eq!(
            manifest.compatibility.ir_schema_id, "token-station-protocol@0.7.0/v0.6.0",
            "{name}"
        );
    }
}

/// `provider-kiro` (Kiro record §3) starts at 1.0.0, family `kiro`. It declares the oldest runtime
/// that admits its declarations: `subscription_quota_families` (the native arm counts Kiro among
/// the subscription families whose 429 raises the quota alert) is a 0.60.0 manifest field, which an
/// older runtime refuses as unknown, so 0.60.0 and not 0.57.0.
#[test]
fn provider_kiro_declares_the_runtime_of_its_newest_declaration() {
    let manifest: ComponentManifestV1 = serde_json::from_str(
        &std::fs::read_to_string(repo_root().join("components/provider-kiro/manifest.json"))
            .unwrap(),
    )
    .unwrap();
    // 1.0.0 as the Kiro step shipped it; task contract 8's Q47 bump made it 1.0.1, I3-3's 1.0.2,
    // S-S-1's 1.0.3 and V3-1's 1.0.4; the native rewrites (KR2–KR5, KD15) made it 1.1.0 and
    // provider-vertex's Q47 bump 1.1.1, then the speech Azure OpenAI families' Q47 bump 1.1.2.
    // Published as 1.1.2 with 0.67.0; the T9 cap field's Q47 bump made it 1.1.3
    // (`t9_cap_field_retires_every_published_067_package_identity`).
    // Published as 1.1.3 with 0.68.0; the glm-coding thinking switch's Q47 bump made it 1.1.4
    // (`glm_thinking_retires_every_published_068_package_identity`).
    // Published as 1.1.4 with 0.69.0; the kimi-code family's Q47 bump made it 1.1.5
    // (`kimi_code_retires_every_published_069_package_identity`).
    // Published as 1.1.5 with 0.70.0; the Vertex task credentials' Q47 bump made it 1.1.6
    // (`task_vertex_credentials_retires_every_published_070_package_identity`).
    // Published as 1.1.6 with 0.71.0; the explicit cache reads' Q47 bump made it 1.1.7
    // (`explicit_cache_reads_retires_every_published_071_package_identity`).
    // Published as 1.1.7 with 0.72.0; the Messages pass-through record's Q47 bump made it 1.1.8
    // (`messages_passthrough_retires_every_published_072_package_identity`).
    // Published as 1.1.8 with 0.73.1; the family model parameters record's minor made it 1.2.0
    // (`family_model_parameters_retires_every_published_0731_package_identity`).
    // Published as 1.2.0 with 0.74.0; the Kiro image input record's minor made it 1.3.0
    // (`kiro_images_retires_every_published_074_package_identity`).
    // Published as 1.3.0 with 0.75.0; the Bailian records' Q47 bump made it 1.3.1
    // (`bailian_retires_every_published_075_package_identity`).
    // Published as 1.3.1 with 0.76.0; the Gemini signatures re-pin made it 1.3.2
    // (`gemini_signatures_retires_every_published_076_package_identity`).
    // Published as 1.3.2 with 0.77.0; the Gemini placeholder signature round made it 1.3.3
    // (`gemini_placeholder_retires_every_published_077_package_identity`).
    // Published as 1.3.3 with 0.78.0; the 0.79.0 round made it 1.3.4
    // (`qwen_tier_and_responses_stop_retires_every_published_078_package_identity`).
    // Published as 1.3.4 with 0.79.0; the 0.80.0 round made it 1.3.5
    // (`veo_spelling_and_durationless_asr_retire_every_published_079_package_identity`).
    // Published as 1.3.5 with 0.80.0; the 0.81.0 round made it 1.3.6
    // (`served_models_retires_every_published_080_package_identity`).
    // Published as 1.3.6 with 0.81.0; the 0.82.0 round made it 1.3.7
    // (`sse_line_ends_retire_every_published_081_package_identity`).
    // Published as 1.3.7 with 0.82.0; the 0.83.0 round made it 1.3.8
    // (`client_policy_headers_retire_every_published_082_package_identity`).
    // Published as 1.3.8 with 0.83.0; the 0.83.1 round made it 1.3.9
    // (`first_error_retires_every_published_083_package_identity`).
    // Published as 1.3.9 with 0.85.0; the 0.85.1 round made it 1.3.10
    // (`truncated_tool_calls_retire_every_published_085_package_identity`).
    // Published as 1.3.10 with 0.85.1; the 0.87.0 round made it 1.3.11
    // (`served_model_exclusions_retire_every_published_086_package_identity`).
    // Published as 1.3.11 with 0.87.0; the 0.88.1 round made it 1.3.12
    // (`public_usage_rules_retire_every_published_088_package_identity`).
    // Published as 1.3.12 with 0.88.1; the structured-output round made it 1.3.13
    // (`structured_output_retires_every_published_0881_package_identity`).
    // Published as 1.3.13 with 0.89.0 and 0.90.0; the tool-schema round made it 1.3.14
    // (`tool_parameter_schemas_retire_every_published_0890_package_identity`).
    // Published as 1.3.14 with 0.91.0; the toolchain round made it 1.3.15
    // (`toolchain_197_retires_every_published_0910_package_identity`).
    // Published as 1.3.15 with 0.92.0; the blocked-prompt round made it 1.3.16
    // (`blocked_prompt_retires_every_published_0920_package_identity`).
    assert_eq!(manifest.version, "1.3.16");
    assert_eq!(manifest.api_version, south_provider_api::PROVIDER_WORLD);
    assert_eq!(manifest.providers.iter().collect::<Vec<_>>(), ["kiro"]);
    assert!(manifest.subscription_quota_families.contains("kiro"));
    // 1.2.0 declares `model_parameters` (record `2026-10-18-family-model-parameters.md` §7), first parsed by 0.74.0.
    assert_eq!(manifest.compatibility.south_runtime, "0.77.0");
    assert!(manifest.compatibility.contracts.is_empty());
    assert_eq!(compatibility_admits(&manifest, &host_range::host_range()), Ok(()));
    let mut on_059 = host_range::host_range();
    "0.59.0".clone_into(&mut on_059.south_runtime);
    assert!(matches!(
        compatibility_admits(&manifest, &on_059),
        Err(CompatibilityMismatchV2::SouthRuntimeAboveHost { .. })
    ));
}

/// `task-gemini-omni-v2` 0.1.0 (the Omni record): the first task package on contract 8, with the
/// media vocabulary its inline artifacts are named in. A host whose range lists task 7 only refuses
/// it by the contract number, while every contract 7 package stays admitted next to it. Its
/// `south_runtime` must be the first runtime that decodes task contract 8, the release that ships
/// it: 0.62.0 (the release commit moved the declaration with the workspace version, as 0.59.0 did
/// for `image-gemini`).
#[test]
fn task_gemini_omni_v2_declares_task_8_which_a_task_7_host_refuses() {
    let manifest: ComponentManifestV1 = serde_json::from_str(
        &std::fs::read_to_string(repo_root().join("components/task-gemini-omni-v2/manifest.json"))
            .unwrap(),
    )
    .unwrap();
    // Published as 0.1.0 with 0.62.0; I3-3's Q47 bump made it 0.1.1, S-S-1's 0.1.2, V3-1's
    // 0.1.3, provider-vertex's 0.1.4 and the speech Azure OpenAI families' Q47 bump 0.1.5.
    // Published as 0.1.5 with 0.67.0; the T9 cap field's Q47 bump made it 0.1.6
    // (`t9_cap_field_retires_every_published_067_package_identity`).
    // Published as 0.1.6 with 0.68.0; the glm-coding thinking switch's Q47 bump made it 0.1.7
    // (`glm_thinking_retires_every_published_068_package_identity`).
    // Published as 0.1.7 with 0.69.0; the kimi-code family's Q47 bump made it 0.1.8
    // (`kimi_code_retires_every_published_069_package_identity`).
    // Published as 0.1.8 with 0.70.0; the Vertex task credentials' minor made it 0.2.0
    // (`task_vertex_credentials_retires_every_published_070_package_identity`).
    // Published as 0.2.0 with 0.71.0; the explicit cache reads' Q47 bump made it 0.2.1
    // (`explicit_cache_reads_retires_every_published_071_package_identity`).
    // Published as 0.2.1 with 0.72.0; the Messages pass-through record's Q47 bump made it 0.2.2
    // (`messages_passthrough_retires_every_published_072_package_identity`).
    // Published as 0.2.2 with 0.73.1; the family model parameters record's Q47 bump made it 0.2.3
    // (`family_model_parameters_retires_every_published_0731_package_identity`).
    // Published as 0.2.3 with 0.74.0; the Kiro image input record's Q47 bump made it 0.2.4
    // (`kiro_images_retires_every_published_074_package_identity`).
    // Published as 0.2.4 with 0.75.0; the Bailian records' Q47 bump made it 0.2.5
    // (`bailian_retires_every_published_075_package_identity`).
    // Published as 0.2.5 with 0.76.0; the Gemini signatures re-pin made it 0.2.6
    // (`gemini_signatures_retires_every_published_076_package_identity`).
    // Published as 0.2.6 with 0.77.0; the Gemini placeholder signature round made it 0.2.7
    // (`gemini_placeholder_retires_every_published_077_package_identity`).
    // Published as 0.2.7 with 0.78.0; the 0.79.0 round made it 0.2.8
    // (`qwen_tier_and_responses_stop_retires_every_published_078_package_identity`).
    // Published as 0.2.8 with 0.79.0; the 0.80.0 round made it 0.2.9
    // (`veo_spelling_and_durationless_asr_retire_every_published_079_package_identity`).
    // Published as 0.2.9 with 0.80.0; the 0.81.0 round made it 0.3.0
    // (`served_models_retires_every_published_080_package_identity`).
    // Published as 0.3.0 with 0.81.0; the 0.82.0 round made it 0.3.1
    // (`sse_line_ends_retire_every_published_081_package_identity`).
    // Published as 0.3.1 with 0.82.0; the 0.83.0 round made it 0.3.2
    // (`client_policy_headers_retire_every_published_082_package_identity`).
    // Published as 0.3.2 with 0.83.0; the 0.83.1 round made it 0.3.3
    // (`first_error_retires_every_published_083_package_identity`).
    // Published as 0.3.3 with 0.85.0; the 0.85.1 round made it 0.3.4
    // (`truncated_tool_calls_retire_every_published_085_package_identity`).
    // Published as 0.3.4 with 0.85.1; the 0.87.0 round made it 0.3.5
    // (`served_model_exclusions_retire_every_published_086_package_identity`).
    // Published as 0.3.5 with 0.87.0; the 0.88.1 round made it 0.3.6
    // (`public_usage_rules_retire_every_published_088_package_identity`).
    // Published as 0.3.6 with 0.88.1; the structured-output round made it 0.3.7
    // (`structured_output_retires_every_published_0881_package_identity`).
    // Published as 0.3.7 with 0.89.0 and 0.90.0; the tool-schema round made it 0.3.8
    // (`tool_parameter_schemas_retire_every_published_0890_package_identity`).
    // Published as 0.3.8 with 0.91.0; the toolchain round made it 0.3.9
    // (`toolchain_197_retires_every_published_0910_package_identity`).
    // Published as 0.3.9 with 0.92.0; the blocked-prompt round made it 0.3.10
    // (`blocked_prompt_retires_every_published_0920_package_identity`).
    assert_eq!(manifest.version, "0.3.10");
    assert_eq!(manifest.api_version, south_provider_api::TASK_WORLD_V2);
    assert_eq!(manifest.compatibility.contracts.get("task"), Some(&8));
    assert_eq!(manifest.compatibility.contracts.get("media"), Some(&1));
    // Published with 0.62.0, so the literal: a later release bump must not move it.
    assert_eq!(manifest.compatibility.south_runtime, "0.81.0"); // served_models (release 0.81.0)
    assert_eq!(manifest.response_blob_paths, ["/steps/*/content/*/data", "/output_video/data"]);
    // 0.2.0 (design record `2026-10-16-task-vertex-credentials.md`): the Vertex family's
    // `credentials` section; 0.62.0 still admits the manifest.
    assert_task_vertex_credentials(
        &manifest,
        "vertex-interactions-video",
        "gemini-interactions-video",
    );
    let this_release = host_range::host_range();
    assert_eq!(compatibility_admits(&manifest, &this_release), Ok(()));
    let mut task_7_only = this_release;
    task_7_only.contracts.insert("task".to_owned(), [7].into());
    assert!(compatibility_admits(&manifest, &task_7_only).is_err());
    // `task-veo-v2` moved to contract 9 with the served models round, so a contract 7 package.
    let kling: ComponentManifestV1 = serde_json::from_str(
        &std::fs::read_to_string(repo_root().join("components/task-kling-v2/manifest.json"))
            .unwrap(),
    )
    .unwrap();
    assert_eq!(compatibility_admits(&kling, &task_7_only), Ok(()));
}

/// Task contract 8 (the Omni record §13) changes `south-contracts` (0.53.0 → 0.54.0) and
/// `south-provider-api` (0.54.0 → 0.55.0), and moves `south-component-conformance` one step past
/// the Kiro step (0.60.0 → 0.61.0); every guest links all three, so each identity the Kiro step
/// left (none of them published) takes one more patch with unchanged behaviour. None moves its
/// `south_runtime` or its contracts: contract 8 is additive, and every existing task package
/// stays at the contract 7 it was published with. The identity each package took here (published
/// with 0.62.0) is no longer pinned: I3-3 gave every package one more
/// (`i3_3_retires_every_published_062_package_identity`).
#[test]
fn task_contract_8_retires_every_kiro_step_package_identity() {
    for (name, kiro_step, _contract_8) in [
        ("embeddings-gemini", "1.1.10", "1.1.11"),
        ("embeddings-openai-compatible", "1.0.13", "1.0.14"),
        ("embeddings-vertex", "1.0.12", "1.0.13"),
        ("image-azure", "1.0.9", "1.0.10"),
        ("image-gemini", "1.0.3", "1.0.4"),
        ("image-ideogram", "1.0.1", "1.0.2"),
        ("image-minimax", "1.0.4", "1.0.5"),
        ("image-qwen", "1.0.4", "1.0.5"),
        ("image-stability", "1.0.2", "1.0.3"),
        ("provider-anthropic-bedrock-invoke", "1.1.5", "1.1.6"),
        ("provider-anthropic", "1.1.5", "1.1.6"),
        ("provider-bedrock-converse-bearer", "1.1.5", "1.1.6"),
        ("provider-bedrock-converse", "1.1.5", "1.1.6"),
        ("provider-gemini", "1.3.5", "1.3.6"),
        ("provider-kiro", "1.0.0", "1.0.1"),
        ("provider-openai-compatible", "2.6.5", "2.6.6"),
        ("provider-openai-responses", "1.3.5", "1.3.6"),
        ("task-bailian-v2", "0.31.19", "0.31.20"),
        ("task-byteplus-v2", "0.36.19", "0.36.20"),
        ("task-gmi-image-v2", "0.35.19", "0.35.20"),
        ("task-kling-v2", "0.32.20", "0.32.21"),
        ("task-kling", "1.0.22", "1.0.23"),
        ("task-minimax-v2", "0.31.19", "0.31.20"),
        ("task-veo-v2", "0.35.19", "0.35.20"),
        ("task-wan-image-v2", "0.35.19", "0.35.20"),
        ("task-xai-v2", "0.35.19", "0.35.20"),
    ] {
        let manifest: ComponentManifestV1 = serde_json::from_str(
            &std::fs::read_to_string(
                repo_root().join("components").join(name).join("manifest.json"),
            )
            .unwrap(),
        )
        .unwrap();
        assert_ne!(manifest.version, kiro_step, "{name} kept the Kiro step's identity");
        if name != "provider-kiro" {
            assert_eq!(
                manifest.compatibility.south_runtime,
                declared_runtime_now(name),
                "{name}: task contract 8 moves no runtime"
            );
        }
        if manifest.api_version.starts_with("task") {
            // `task-veo-v2` reports a failure category since the served models round (contract 9).
            let task = if name == "task-veo-v2" { 9 } else { 7 };
            assert_eq!(manifest.compatibility.contracts.get("task"), Some(&task), "{name}");
        }
    }
}

/// Image world step I3-3 (design record `2026-10-13-image-i3-3-vertex.md`, accepted 2026-10-14) adds
/// the `image-vertex` reference and the shared `vertex_location` module to
/// `south-component-conformance` (0.61.0 → 0.62.0), which every guest links, so every
/// `component.wasm` changes: each identity published with 0.62.0 retires. No published package
/// changes behaviour (`embeddings-vertex` only calls the location rules from their new module): each
/// takes a patch and keeps its `south_runtime` and its `contracts`. The identity each package took
/// here (published with 0.63.0) is no longer pinned: speech step S-S-1 gave every package one more
/// (`s_s_1_retires_every_published_063_package_identity`).
#[test]
fn i3_3_retires_every_published_062_package_identity() {
    for (name, published, _i3_3) in [
        ("embeddings-gemini", "1.1.11", "1.1.12"),
        ("embeddings-openai-compatible", "1.0.14", "1.0.15"),
        ("embeddings-vertex", "1.0.13", "1.0.14"),
        ("image-azure", "1.0.10", "1.0.11"),
        ("image-gemini", "1.0.4", "1.0.5"),
        ("image-ideogram", "1.0.2", "1.0.3"),
        ("image-minimax", "1.0.5", "1.0.6"),
        ("image-qwen", "1.0.5", "1.0.6"),
        ("image-stability", "1.0.3", "1.0.4"),
        ("provider-anthropic-bedrock-invoke", "1.1.6", "1.1.7"),
        ("provider-anthropic", "1.1.6", "1.1.7"),
        ("provider-bedrock-converse-bearer", "1.1.6", "1.1.7"),
        ("provider-bedrock-converse", "1.1.6", "1.1.7"),
        ("provider-gemini", "1.3.6", "1.3.7"),
        ("provider-kiro", "1.0.1", "1.0.2"),
        ("provider-openai-compatible", "2.6.6", "2.6.7"),
        ("provider-openai-responses", "1.3.6", "1.3.7"),
        ("task-bailian-v2", "0.31.20", "0.31.21"),
        ("task-byteplus-v2", "0.36.20", "0.36.21"),
        ("task-gemini-omni-v2", "0.1.0", "0.1.1"),
        ("task-gmi-image-v2", "0.35.20", "0.35.21"),
        ("task-kling-v2", "0.32.21", "0.32.22"),
        ("task-kling", "1.0.23", "1.0.24"),
        ("task-minimax-v2", "0.31.20", "0.32.0"),
        ("task-veo-v2", "0.35.20", "0.35.21"),
        ("task-wan-image-v2", "0.35.20", "0.35.21"),
        ("task-xai-v2", "0.35.20", "0.35.21"),
    ] {
        let manifest: ComponentManifestV1 = serde_json::from_str(
            &std::fs::read_to_string(
                repo_root().join("components").join(name).join("manifest.json"),
            )
            .unwrap(),
        )
        .unwrap();
        assert_ne!(manifest.version, published, "{name} reused its published identity");
        let runtime = declared_runtime_now(name);
        assert_eq!(manifest.compatibility.south_runtime, runtime, "{name}: I3-3 moves no runtime");
        if manifest.api_version.starts_with("task") {
            let task = match name {
                "task-gemini-omni-v2" => 8,
                // A failure category since the served models round (contract 9).
                "task-veo-v2" => 9,
                _ => 7,
            };
            assert_eq!(manifest.compatibility.contracts.get("task"), Some(&task), "{name}");
        }
        if manifest.api_version == south_provider_api::IMAGE_WORLD {
            let media = if name == "image-gemini" { 2 } else { 1 };
            assert_eq!(manifest.compatibility.contracts.get("media"), Some(&media), "{name}");
        }
    }
}

/// Speech world step S-S-1 (speech record §18) adds the `speech` contract module to
/// `south-contracts` (0.54.0 → 0.55.0), which every guest links, so every `component.wasm` changes:
/// each identity published with 0.63.0 retires. No published package changes behaviour: each takes
/// a patch and keeps its `south_runtime` and its `contracts`, except `task-minimax-v2`, which then
/// took a minor version for its immutable body paths
/// (`minimax_immutable_paths_retire_the_published_task_minimax_v2_identity`). Step S-S-2 moves
/// `south-provider-api` (0.56.0 → 0.57.0) in the same unreleased release; identities are compared
/// with the release, so the patch taken here covers it and no package takes a second one. The
/// identity each package took here (published with 0.64.0) is no longer pinned: speech batch V3-1
/// gave every package one more (`v3_1_retires_every_published_064_package_identity`).
#[test]
fn s_s_1_retires_every_published_063_package_identity() {
    for (name, published, _s_s_1) in [
        ("embeddings-gemini", "1.1.12", "1.1.13"),
        ("embeddings-openai-compatible", "1.0.15", "1.0.16"),
        ("embeddings-vertex", "1.0.14", "1.0.15"),
        ("image-azure", "1.0.11", "1.0.12"),
        ("image-gemini", "1.0.5", "1.0.6"),
        ("image-ideogram", "1.0.3", "1.0.4"),
        ("image-minimax", "1.0.6", "1.0.7"),
        ("image-qwen", "1.0.6", "1.0.7"),
        ("image-stability", "1.0.4", "1.0.5"),
        ("image-vertex", "1.0.0", "1.0.1"),
        ("provider-anthropic-bedrock-invoke", "1.1.7", "1.1.8"),
        ("provider-anthropic", "1.1.7", "1.1.8"),
        ("provider-bedrock-converse-bearer", "1.1.7", "1.1.8"),
        ("provider-bedrock-converse", "1.1.7", "1.1.8"),
        ("provider-gemini", "1.3.7", "1.3.8"),
        ("provider-kiro", "1.0.2", "1.0.3"),
        ("provider-openai-compatible", "2.6.7", "2.6.8"),
        ("provider-openai-responses", "1.3.7", "1.3.8"),
        ("task-bailian-v2", "0.31.21", "0.31.22"),
        ("task-byteplus-v2", "0.36.21", "0.36.22"),
        ("task-gemini-omni-v2", "0.1.1", "0.1.2"),
        ("task-gmi-image-v2", "0.35.21", "0.35.22"),
        ("task-kling-v2", "0.32.22", "0.32.23"),
        ("task-kling", "1.0.24", "1.0.25"),
        ("task-minimax-v2", "0.32.0", "0.33.0"),
        ("task-veo-v2", "0.35.21", "0.35.22"),
        ("task-wan-image-v2", "0.35.21", "0.35.22"),
        ("task-xai-v2", "0.35.21", "0.35.22"),
    ] {
        let manifest: ComponentManifestV1 = serde_json::from_str(
            &std::fs::read_to_string(
                repo_root().join("components").join(name).join("manifest.json"),
            )
            .unwrap(),
        )
        .unwrap();
        assert_ne!(manifest.version, published, "{name} reused its published identity");
        let runtime = declared_runtime_now(name);
        assert_eq!(manifest.compatibility.south_runtime, runtime, "{name}: S-S-1 moves no runtime");
        if manifest.api_version.starts_with("task") {
            let task = match name {
                "task-gemini-omni-v2" => 8,
                // A failure category since the served models round (contract 9).
                "task-veo-v2" => 9,
                _ => 7,
            };
            assert_eq!(manifest.compatibility.contracts.get("task"), Some(&task), "{name}");
        }
        if manifest.api_version == south_provider_api::IMAGE_WORLD {
            let media = if matches!(name, "image-gemini" | "image-vertex") { 2 } else { 1 };
            assert_eq!(manifest.compatibility.contracts.get("media"), Some(&media), "{name}");
        }
    }
}

/// The version every speech package carries: each was published as 1.0.0 with 0.65.0,
/// provider-vertex's Q47 bump made it 1.0.1 (published with 0.66.0) and the speech `azure-openai`
/// families' Q47 bump 1.0.2 (`speech_azure_openai_retires_every_published_066_package_identity`,
/// published with 0.67.0), then the T9 cap field's Q47 bump 1.0.3
/// (`t9_cap_field_retires_every_published_067_package_identity`, published with 0.68.0), the
/// `glm-coding` thinking switch's 1.0.4 (`glm_thinking_retires_every_published_068_package_identity`,
/// published with 0.69.0), the `kimi-code` family's 1.0.5
/// (`kimi_code_retires_every_published_069_package_identity`, published with 0.70.0), the
/// Vertex task credentials' 1.0.6
/// (`task_vertex_credentials_retires_every_published_070_package_identity`, published with
/// 0.71.0) and the explicit cache reads' 1.0.7
/// (`explicit_cache_reads_retires_every_published_071_package_identity`), and the Messages
/// pass-through record's 1.0.8 (published 1.0.7 with 0.72.0;
/// `messages_passthrough_retires_every_published_072_package_identity`), and the family model
/// parameters record's 1.0.9 (published 1.0.8 with 0.73.1;
/// `family_model_parameters_retires_every_published_0731_package_identity`), and the Kiro image
/// input record's 1.0.10 (published 1.0.9 with 0.74.0;
/// `kiro_images_retires_every_published_074_package_identity`), and the Bailian records' 1.0.11
/// (published 1.0.10 with 0.75.0; `bailian_retires_every_published_075_package_identity`), and the
/// Gemini signatures re-pin's 1.0.12 (published 1.0.11 with 0.76.0;
/// `gemini_signatures_retires_every_published_076_package_identity`), and the Gemini placeholder
/// signature round's 1.0.13 (published 1.0.12 with 0.77.0;
/// `gemini_placeholder_retires_every_published_077_package_identity`), and the 0.79.0 round's
/// 1.0.14 (published 1.0.13 with 0.78.0;
/// `qwen_tier_and_responses_stop_retires_every_published_078_package_identity`), and the 0.80.0 round's
/// 1.0.15 (published 1.0.14 with 0.79.0;
/// `veo_spelling_and_durationless_asr_retire_every_published_079_package_identity`), and the 0.81.0
/// round's 1.1.0 (published 1.0.15 with 0.80.0; every speech package declares its served models,
/// `served_models_retires_every_published_080_package_identity`), and the 0.82.0 round's 1.1.1
/// (published 1.1.0 with 0.81.0; `sse_line_ends_retire_every_published_081_package_identity`), and
/// the 0.83.0 round's 1.1.2 (published 1.1.1 with 0.82.0;
/// `client_policy_headers_retire_every_published_082_package_identity`), and the 0.83.1 round's
/// 1.1.3 (published 1.1.2 with 0.83.0; `first_error_retires_every_published_083_package_identity`),
/// and the 0.85.1 round's 1.1.4 (published 1.1.3 with 0.85.0;
/// `truncated_tool_calls_retire_every_published_085_package_identity`), and the 0.87.0 round's
/// 1.1.5 (published 1.1.4 with 0.85.1;
/// `served_model_exclusions_retire_every_published_086_package_identity`), and the 0.88.1 round's
/// 1.1.6 (published 1.1.5 with 0.87.0;
/// `public_usage_rules_retire_every_published_088_package_identity`), and the structured-output
/// round's 1.1.7 (published 1.1.6 with 0.88.1;
/// `structured_output_retires_every_published_0881_package_identity`), and the tool-schema
/// round's 1.1.8 (published 1.1.7 with 0.89.0 and 0.90.0;
/// `tool_parameter_schemas_retire_every_published_0890_package_identity`).
/// The tests below describe the batches that defined the packages, before those releases.
/// `speech-vertex`, `speech-openai-compatible`, `speech-qwen` and `speech-xai` moved on to minors
/// ([`speech_version`]).
const SPEECH_VERSION: &str = "1.1.10";

/// The version a speech package carries: [`SPEECH_VERSION`], except `speech-vertex`, which Q7's
/// refusal made 1.1.0, the 0.67.0 cycle's Q47 bump 1.1.1, the T9 cap field's 1.1.2, the
/// `glm-coding` thinking switch's 1.1.3, the `kimi-code` family's 1.1.4, the Vertex task
/// credentials' 1.1.5, the explicit cache reads' 1.1.6, the Messages pass-through record's 1.1.7, the family
/// model parameters record's 1.1.8, the Kiro image input record's 1.1.9 and the Bailian records' 1.1.10
/// (`speech_vertex_1_1_refuses_q7_and_retires_its_published_identity`), and
/// `speech-openai-compatible`, which the `azure-openai` families made 1.1.0, the T9 cap field's
/// Q47 bump 1.1.1, the `glm-coding` thinking switch's 1.1.2, the `kimi-code` family's 1.1.3, the
/// Vertex task credentials' 1.1.4, the explicit cache reads' 1.1.5, the Messages pass-through
/// record's 1.1.6, the family model parameters record's 1.1.7, the Kiro image input record's 1.1.8
/// and the Bailian records' 1.1.9 (`speech_openai_compatible_1_1_adds_the_azure_openai_families`),
/// and `speech-qwen`, which Qwen-ASR transcription made 1.1.0 (record `2026-10-21-speech-qwen-asr.md`;
/// `bailian_retires_every_published_075_package_identity`). The Model Studio speech families (record
/// `2026-11-10-speech-bailian-synthesizer-and-minimax.md`) made `speech-qwen` 1.3.0 and
/// `speech-minimax` 1.2.0 (`the_model_studio_speech_families_join_their_packages`). The 0.87.0 round
/// made `speech-qwen` 1.4.0 (the token-billed `qwen-audio-3.1-tts-flash` and the excluded Realtime
/// ids, south #357) and `speech-vertex` 1.3.0 (Gemini 3.8 speech generation).
fn speech_version(name: &str) -> &'static str {
    match name {
        // Every speech package took a minor in the 0.81.0 round: it declares its served models
        // (`served_models_retires_every_published_080_package_identity`). The 0.82.0 round
        // moved each by the Q47 patch (`sse_line_ends_retire_every_published_081_package_identity`),
        // and the 0.83.0 round again
        // (`client_policy_headers_retire_every_published_082_package_identity`), and the 0.83.1
        // round again (`first_error_retires_every_published_083_package_identity`), and the 0.85.1
        // round again (`truncated_tool_calls_retire_every_published_085_package_identity`), and the
        // 0.87.0 round again (`served_model_exclusions_retire_every_published_086_package_identity`),
        // except the two packages that took a minor in it, and the 0.88.1 round again
        // (`public_usage_rules_retire_every_published_088_package_identity`), and the
        // structured-output round again
        // (`structured_output_retires_every_published_0881_package_identity`), and the tool-schema
        // round again (`tool_parameter_schemas_retire_every_published_0890_package_identity`), and the
        // toolchain round again (`toolchain_197_retires_every_published_0910_package_identity`).
        "speech-vertex" => "1.3.5",
        "speech-xai" => "1.2.10",
        "speech-qwen" => "1.4.5",
        "speech-minimax" => "1.2.7",
        "speech-openai-compatible" => "1.3.10",
        _ => SPEECH_VERSION,
    }
}

/// Speech world batch V3-1 (record `2026-10-14-speech-v3-1-tts.md` §1, §6): four packages start at
/// 1.0.0 in the speech world, `synthesize` only, the secret slot `provider_api_key`, no config keys.
/// Three declare `contracts.media` 1, and a media 1 host admits them. `speech-elevenlabs` declares the
/// query parameter `output_format` and so `contracts.media` 3, which a media 2 host refuses. Since
/// step S-S-5 all four also declare `contracts.speech` 1, new in 0.65.0, and so that release
/// (the workspace version), which the release commit moves with the workspace version (the I3-2 /
/// `task-gemini-omni-v2` precedent).
#[test]
fn the_v3_1_speech_packages_declare_their_media_contract_and_runtime() {
    let read = |name: &str| -> ComponentManifestV1 {
        serde_json::from_str(
            &std::fs::read_to_string(
                repo_root().join("components").join(name).join("manifest.json"),
            )
            .unwrap(),
        )
        .unwrap()
    };
    let mut media_1_only = host_range::host_range();
    media_1_only.contracts.insert("media".to_owned(), BTreeSet::from([1]));
    let mut media_2 = host_range::host_range();
    media_2.contracts.insert("media".to_owned(), BTreeSet::from([1, 2]));
    for (name, family, arm, media) in [
        ("speech-openai-compatible", "openai-compatible", "bearer", 1),
        ("speech-xai", "xai-speech", "bearer", 1),
        ("speech-groq", "groq-speech", "bearer", 1),
        ("speech-elevenlabs", "elevenlabs-speech", "header_secret", 3),
    ] {
        let manifest = read(name);
        assert_eq!(manifest.version, speech_version(name), "{name}");
        assert_eq!(manifest.api_version, south_provider_api::SPEECH_WORLD, "{name}");
        // `speech-openai-compatible` 1.1.0 adds the two Azure `OpenAI` families after its first
        // (`speech_openai_compatible_1_1_adds_the_azure_openai_families`).
        let (families, arms): (Vec<&str>, Vec<&str>) = match name {
            "speech-openai-compatible" => {
                (vec![family, "azure-openai-v1", "azure-openai-dated"], vec![arm, "header_secret"])
            }
            _ => (vec![family], vec![arm]),
        };
        assert_eq!(manifest.providers.iter().collect::<Vec<_>>(), families, "{name}");
        // Speech batch V3-3 adds recognition to three of the four at the same unpublished 1.0.0
        // (`the_v3_3_speech_packages_declare_their_operations_and_runtime`).
        let capabilities: &[&str] = match name {
            "speech-openai-compatible" => &["synthesize", "transcribe", "translate"],
            "speech-xai" | "speech-elevenlabs" => &["synthesize", "transcribe"],
            _ => &["synthesize"],
        };
        assert_eq!(manifest.capabilities.iter().collect::<Vec<_>>(), capabilities, "{name}");
        assert_eq!(manifest.auth_arms.iter().collect::<Vec<_>>(), arms, "{name}");
        assert!(manifest.declared_keys(family).is_empty(), "{name}");
        assert_eq!(
            manifest.compatibility.contracts,
            std::collections::BTreeMap::from([
                ("media".to_owned(), media),
                ("speech".to_owned(), 1)
            ]),
            "{name}"
        );
        assert_eq!(compatibility_admits(&manifest, &host_range::host_range()), Ok(()), "{name}");
        // `contracts.speech` arrived in 0.65.0 (S-S-5), so every speech package declares that
        // release (`the_speech_packages_declare_contracts_speech_1_and_this_release`).
        assert_eq!(manifest.compatibility.south_runtime, SPEECH_RUNTIME, "{name}");
        if media == 1 {
            assert!(manifest.query_parameters.is_empty(), "{name}");
            assert_eq!(compatibility_admits(&manifest, &media_1_only), Ok(()), "{name}");
        } else {
            assert_eq!(manifest.query_parameters.len(), 1, "{name}");
            assert_eq!(manifest.query_parameters[0].name, "output_format", "{name}");
            assert!(matches!(
                compatibility_admits(&manifest, &media_2),
                Err(CompatibilityMismatchV2::Contract { declared: 3, .. })
            ));
        }
    }
}

/// Speech world batch V3-2 (record `2026-10-14-speech-v3-2-tts.md` §1, §3): `speech-mimo` and
/// `speech-minimax` start at 1.0.0 in the speech world, `synthesize` only, `bearer` on the secret
/// slot `provider_api_key`, `contracts` `{media: 1, speech: 1}` (`speech` from step S-S-5) and so
/// 0.65.0; a media 1 host admits them. Neither declares a query
/// parameter: `GroupId` is a sanctioned name. `speech-minimax` declares one non-secret config key,
/// `group_id`, with `image-minimax`'s `digits` syntax and description (IM-Q3); `speech-mimo` none.
#[test]
fn the_v3_2_speech_packages_declare_their_runtime_and_values() {
    let read = |name: &str| -> ComponentManifestV1 {
        serde_json::from_str(
            &std::fs::read_to_string(
                repo_root().join("components").join(name).join("manifest.json"),
            )
            .unwrap(),
        )
        .unwrap()
    };
    let mut media_1_only = host_range::host_range();
    media_1_only.contracts.insert("media".to_owned(), BTreeSet::from([1]));
    for (name, family, keys) in [
        ("speech-mimo", "mimo-speech", vec![]),
        ("speech-minimax", "minimax-speech", vec!["group_id"]),
    ] {
        let manifest = read(name);
        assert_eq!(manifest.version, speech_version(name), "{name}");
        assert_eq!(manifest.api_version, south_provider_api::SPEECH_WORLD, "{name}");
        // `speech-minimax` 1.2.0 adds the Model Studio-hosted family after its own
        // (`the_model_studio_speech_families_join_their_packages`).
        let families: Vec<&str> = match name {
            "speech-minimax" => vec![family, "bailian-minimax-speech"],
            _ => vec![family],
        };
        assert_eq!(manifest.providers.iter().collect::<Vec<_>>(), families, "{name}");
        assert_eq!(manifest.capabilities.iter().collect::<Vec<_>>(), ["synthesize"], "{name}");
        assert_eq!(manifest.auth_arms.iter().collect::<Vec<_>>(), ["bearer"], "{name}");
        assert!(manifest.query_parameters.is_empty(), "{name}");
        assert_eq!(
            manifest.compatibility.contracts,
            std::collections::BTreeMap::from([("media".to_owned(), 1), ("speech".to_owned(), 1)]),
            "{name}"
        );
        assert_eq!(manifest.compatibility.south_runtime, SPEECH_RUNTIME, "{name}");
        assert_eq!(compatibility_admits(&manifest, &host_range::host_range()), Ok(()), "{name}");
        assert_eq!(compatibility_admits(&manifest, &media_1_only), Ok(()), "{name}");
        let declared: Vec<String> =
            manifest.declared_keys(family).into_iter().map(str::to_owned).collect();
        assert_eq!(declared, keys, "{name}");
    }
    // The same key, syntax and description as `image-minimax`'s: one account, two families.
    let schema = |name: &str, family: &str| -> serde_json::Value {
        let manifest: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(
                repo_root().join("components").join(name).join("manifest.json"),
            )
            .unwrap(),
        )
        .unwrap();
        manifest["config_schema"][family]["group_id"].clone()
    };
    let speech = schema("speech-minimax", "minimax-speech");
    assert_eq!(speech["syntax"], "digits");
    assert_eq!(speech, schema("image-minimax", "minimax-image"));
}

/// Speech world batch V3-3 (record `2026-10-14-speech-v3-3-asr.md` §1, §10, SV-Q1 (b)): recognition
/// arrives as a later version of the family's package. The three V3-1 packages it extends are
/// unpublished, so they gain `transcribe` (and `speech-openai-compatible` `translate`) at 1.0.0 with
/// no version move and keep their runtime and contracts; `speech-azure` starts at 1.0.0,
/// `transcribe` only, `header_secret`, no config keys and no query parameter (`api-version` is a
/// sanctioned name), `contracts.media` 1, which a media 1 host admits. No other speech package
/// changes. Step S-S-5 adds `contracts.speech` 1 and with it 0.65.0 as the runtime of
/// every speech package. Speech batch V4 then gives
/// `speech-azure` `synthesize` at the same unpublished 1.0.0
/// (`the_v4_speech_packages_declare_their_values_and_runtime`).
#[test]
fn the_v3_3_speech_packages_declare_their_operations_and_runtime() {
    let read = |name: &str| -> ComponentManifestV1 {
        serde_json::from_str(
            &std::fs::read_to_string(
                repo_root().join("components").join(name).join("manifest.json"),
            )
            .unwrap(),
        )
        .unwrap()
    };
    let mut media_1_only = host_range::host_range();
    media_1_only.contracts.insert("media".to_owned(), BTreeSet::from([1]));
    for (name, capabilities, runtime) in [
        ("speech-openai-compatible", vec!["synthesize", "transcribe", "translate"], SPEECH_RUNTIME),
        ("speech-xai", vec!["synthesize", "transcribe"], SPEECH_RUNTIME),
        ("speech-elevenlabs", vec!["synthesize", "transcribe"], SPEECH_RUNTIME),
        ("speech-azure", vec!["synthesize", "transcribe"], SPEECH_RUNTIME),
        ("speech-groq", vec!["synthesize"], SPEECH_RUNTIME),
        ("speech-mimo", vec!["synthesize"], SPEECH_RUNTIME),
        ("speech-minimax", vec!["synthesize"], SPEECH_RUNTIME),
    ] {
        let manifest = read(name);
        assert_eq!(manifest.version, speech_version(name), "{name}");
        assert_eq!(manifest.api_version, south_provider_api::SPEECH_WORLD, "{name}");
        assert_eq!(manifest.capabilities.iter().collect::<Vec<_>>(), capabilities, "{name}");
        assert_eq!(manifest.compatibility.south_runtime, runtime, "{name}");
        assert_eq!(compatibility_admits(&manifest, &host_range::host_range()), Ok(()), "{name}");
    }
    let azure = read("speech-azure");
    assert_eq!(azure.providers.iter().collect::<Vec<_>>(), ["azure-speech"]);
    assert_eq!(azure.auth_arms.iter().collect::<Vec<_>>(), ["header_secret"]);
    assert!(azure.declared_keys("azure-speech").is_empty());
    assert!(azure.query_parameters.is_empty());
    assert_eq!(
        azure.compatibility.contracts,
        std::collections::BTreeMap::from([("media".to_owned(), 1), ("speech".to_owned(), 1)])
    );
    assert_eq!(compatibility_admits(&azure, &media_1_only), Ok(()));
}

/// Speech world batch V4 (record `2026-10-15-speech-v4-tts.md` §1, §2.6, §3.1, §4.1, §10):
/// `speech-qwen` and `speech-vertex` start at 1.0.0 in the speech world, `synthesize` only (Qwen also
/// `artifact_fetch`), `bearer` on the secret slot `provider_api_key`, `contracts` `{media: 1,
/// speech: 1}` (`speech` from step S-S-5) and so 0.65.0; a media 1 host admits them.
/// Neither declares a query parameter. `speech-vertex` declares `image-vertex`'s
/// configuration keys and credentials section byte for byte, so one row and one credential serve
/// the three Vertex packages; `speech-qwen` declares neither. `speech-azure` gains `synthesize` at
/// its unpublished 1.0.0 and keeps everything else. `speech-qwen` 1.1.0 adds `transcribe`
/// (record `2026-10-21-speech-qwen-asr.md`) on the same runtime and contracts.
#[test]
fn the_v4_speech_packages_declare_their_values_and_runtime() {
    let read = |name: &str| -> ComponentManifestV1 {
        serde_json::from_str(
            &std::fs::read_to_string(
                repo_root().join("components").join(name).join("manifest.json"),
            )
            .unwrap(),
        )
        .unwrap()
    };
    let raw = |name: &str| -> serde_json::Value {
        serde_json::from_str(
            &std::fs::read_to_string(
                repo_root().join("components").join(name).join("manifest.json"),
            )
            .unwrap(),
        )
        .unwrap()
    };
    let mut media_1_only = host_range::host_range();
    media_1_only.contracts.insert("media".to_owned(), BTreeSet::from([1]));
    for (name, family, capabilities, keys) in [
        (
            "speech-qwen",
            "bailian-qwen-speech",
            vec!["artifact_fetch", "synthesize", "transcribe"],
            vec![],
        ),
        (
            "speech-vertex",
            "vertex-ai-speech",
            vec!["synthesize"],
            vec!["project", "project_id", "region"],
        ),
    ] {
        let manifest = read(name);
        assert_eq!(manifest.version, speech_version(name), "{name}");
        assert_eq!(manifest.api_version, south_provider_api::SPEECH_WORLD, "{name}");
        // `speech-qwen` 1.3.0 adds the `SpeechSynthesizer` family after its own
        // (`the_model_studio_speech_families_join_their_packages`).
        let families: Vec<&str> = match name {
            "speech-qwen" => vec![family, "bailian-speech-synthesizer"],
            _ => vec![family],
        };
        assert_eq!(manifest.providers.iter().collect::<Vec<_>>(), families, "{name}");
        assert_eq!(manifest.capabilities.iter().collect::<Vec<_>>(), capabilities, "{name}");
        assert_eq!(manifest.auth_arms.iter().collect::<Vec<_>>(), ["bearer"], "{name}");
        assert_eq!(manifest.declared_keys(family), keys.into_iter().collect(), "{name}");
        assert!(manifest.query_parameters.is_empty(), "{name}");
        assert_eq!(manifest.compatibility.south_runtime, declared_runtime_now(name), "{name}");
        assert_eq!(
            manifest.compatibility.contracts,
            std::collections::BTreeMap::from([("media".to_owned(), 1), ("speech".to_owned(), 1)]),
            "{name}"
        );
        assert_eq!(compatibility_admits(&manifest, &media_1_only), Ok(()), "{name}");
    }
    assert_eq!(raw("speech-qwen").get("credentials"), None);
    assert_eq!(raw("speech-vertex")["credentials"], raw("image-vertex")["credentials"]);
    assert_eq!(
        raw("speech-vertex")["config_schema"]["vertex-ai-speech"],
        raw("image-vertex")["config_schema"]["vertex-ai-image"]
    );
    let azure = read("speech-azure");
    assert_eq!(azure.version, SPEECH_VERSION);
    assert_eq!(azure.capabilities.iter().collect::<Vec<_>>(), ["synthesize", "transcribe"]);
}

/// Speech world batch V3-1 (record `2026-10-14-speech-v3-1-tts.md` §13) changes `south-contracts`
/// (0.55.0 → 0.56.0, `contracts.media` 3), `south-provider-api` (0.57.0 → 0.58.0, SV-Q5) and
/// `south-component-conformance` (0.63.0 → 0.64.0, the four speech references), which every guest
/// links, so every `component.wasm` changes: each identity published with 0.64.0 retires. No
/// published package changes behaviour: each takes a patch and keeps its `south_runtime` and its
/// `contracts`. The identity each package took here (published with 0.65.0) is no longer pinned:
/// `provider-vertex` gave every package one more
/// (`provider_vertex_retires_every_published_065_package_identity`).
#[test]
fn v3_1_retires_every_published_064_package_identity() {
    for (name, published, _v3_1) in [
        ("embeddings-gemini", "1.1.13", "1.1.14"),
        ("embeddings-openai-compatible", "1.0.16", "1.0.17"),
        ("embeddings-vertex", "1.0.15", "1.0.16"),
        ("image-azure", "1.0.12", "1.0.13"),
        ("image-gemini", "1.0.6", "1.0.7"),
        ("image-ideogram", "1.0.4", "1.0.5"),
        ("image-minimax", "1.0.7", "1.0.8"),
        ("image-qwen", "1.0.7", "1.0.8"),
        ("image-stability", "1.0.5", "1.0.6"),
        ("image-vertex", "1.0.1", "1.0.2"),
        ("provider-anthropic-bedrock-invoke", "1.1.8", "1.1.9"),
        ("provider-anthropic", "1.1.8", "1.1.9"),
        ("provider-bedrock-converse-bearer", "1.1.8", "1.1.9"),
        ("provider-bedrock-converse", "1.1.8", "1.1.9"),
        ("provider-gemini", "1.3.8", "1.3.9"),
        // The Kiro native rewrites (KR2–KR5, KD15) change behaviour: a minor version.
        ("provider-kiro", "1.0.3", "1.1.0"),
        ("provider-openai-compatible", "2.6.8", "2.6.9"),
        ("provider-openai-responses", "1.3.8", "1.3.9"),
        ("task-bailian-v2", "0.31.22", "0.31.23"),
        ("task-byteplus-v2", "0.36.22", "0.36.23"),
        ("task-gemini-omni-v2", "0.1.2", "0.1.3"),
        ("task-gmi-image-v2", "0.35.22", "0.35.23"),
        ("task-kling-v2", "0.32.23", "0.32.24"),
        ("task-kling", "1.0.25", "1.0.26"),
        ("task-minimax-v2", "0.33.0", "0.33.1"),
        ("task-veo-v2", "0.35.22", "0.35.23"),
        ("task-wan-image-v2", "0.35.22", "0.35.23"),
        ("task-xai-v2", "0.35.22", "0.35.23"),
    ] {
        let manifest: ComponentManifestV1 = serde_json::from_str(
            &std::fs::read_to_string(
                repo_root().join("components").join(name).join("manifest.json"),
            )
            .unwrap(),
        )
        .unwrap();
        assert_ne!(manifest.version, published, "{name} reused its published identity");
        let runtime = declared_runtime_now(name);
        assert_eq!(manifest.compatibility.south_runtime, runtime, "{name}: V3-1 moves no runtime");
        if manifest.api_version.starts_with("task") {
            let task = match name {
                "task-gemini-omni-v2" => 8,
                // A failure category since the served models round (contract 9).
                "task-veo-v2" => 9,
                _ => 7,
            };
            assert_eq!(manifest.compatibility.contracts.get("task"), Some(&task), "{name}");
        }
        if manifest.api_version == south_provider_api::IMAGE_WORLD {
            let media = if matches!(name, "image-gemini" | "image-vertex") { 2 } else { 1 };
            assert_eq!(manifest.compatibility.contracts.get("media"), Some(&media), "{name}");
        }
    }
}

/// `provider-vertex` (design record `2026-10-15-provider-vertex.md`) moves the Gemini reference's
/// shared pieces into the module `gemini_text` and adds the `provider-vertex` reference to
/// `south-component-conformance` (0.64.0 → 0.65.0), which every guest links, so every
/// `component.wasm` changes: each identity published with 0.65.0 retires. No published package
/// changes behaviour (`provider-gemini` only calls the shared pieces from their new module): each
/// takes a patch and keeps its `south_runtime` and its `contracts`. The identity each package took
/// here (published with 0.66.0) is no longer pinned: the speech `azure-openai` families gave every
/// package one more (`speech_azure_openai_retires_every_published_066_package_identity`).
#[test]
fn provider_vertex_retires_every_published_065_package_identity() {
    for (name, published, _provider_vertex) in [
        ("embeddings-gemini", "1.1.14", "1.1.15"),
        ("embeddings-openai-compatible", "1.0.17", "1.0.18"),
        ("embeddings-vertex", "1.0.16", "1.0.17"),
        ("image-azure", "1.0.13", "1.0.14"),
        ("image-gemini", "1.0.7", "1.0.8"),
        ("image-ideogram", "1.0.5", "1.0.6"),
        ("image-minimax", "1.0.8", "1.0.9"),
        ("image-qwen", "1.0.8", "1.0.9"),
        ("image-stability", "1.0.6", "1.0.7"),
        ("image-vertex", "1.0.2", "1.0.3"),
        // The Claude Code families then took the minor 1.2.0 over this patch (Claude Code record
        // §9, `claude_code_conformance_v1::the_claude_code_families_retire_the_patch_identity`).
        ("provider-anthropic", "1.1.9", "1.2.0"),
        ("provider-anthropic-bedrock-invoke", "1.1.9", "1.1.10"),
        ("provider-bedrock-converse", "1.1.9", "1.1.10"),
        ("provider-bedrock-converse-bearer", "1.1.9", "1.1.10"),
        ("provider-gemini", "1.3.9", "1.3.10"),
        ("provider-kiro", "1.1.0", "1.1.1"),
        // The T9 families then took the minor 2.7.0 over this patch (T9 record §8,
        // `openai_compatible_t9_v1::the_t9_families_retire_the_patch_identity`).
        ("provider-openai-compatible", "2.6.9", "2.7.0"),
        // The `bedrock-mantle` family (record `2026-10-15-bedrock-mantle.md` §11) adds behaviour in
        // the same unreleased cycle: a minor version.
        ("provider-openai-responses", "1.3.9", "1.4.0"),
        ("speech-azure", "1.0.0", "1.0.1"),
        ("speech-elevenlabs", "1.0.0", "1.0.1"),
        ("speech-groq", "1.0.0", "1.0.1"),
        ("speech-mimo", "1.0.0", "1.0.1"),
        ("speech-minimax", "1.0.0", "1.0.1"),
        ("speech-openai-compatible", "1.0.0", "1.0.1"),
        ("speech-qwen", "1.0.0", "1.0.1"),
        ("speech-vertex", "1.0.0", "1.0.1"),
        ("speech-xai", "1.0.0", "1.0.1"),
        ("task-bailian-v2", "0.31.23", "0.31.24"),
        ("task-byteplus-v2", "0.36.23", "0.36.24"),
        ("task-gemini-omni-v2", "0.1.3", "0.1.4"),
        ("task-gmi-image-v2", "0.35.23", "0.35.24"),
        ("task-kling", "1.0.26", "1.0.27"),
        ("task-kling-v2", "0.32.24", "0.32.25"),
        ("task-minimax-v2", "0.33.1", "0.33.2"),
        ("task-veo-v2", "0.35.23", "0.35.24"),
        ("task-wan-image-v2", "0.35.23", "0.35.24"),
        ("task-xai-v2", "0.35.23", "0.35.24"),
    ] {
        let manifest: ComponentManifestV1 = serde_json::from_str(
            &std::fs::read_to_string(
                repo_root().join("components").join(name).join("manifest.json"),
            )
            .unwrap(),
        )
        .unwrap();
        assert_ne!(manifest.version, published, "{name} reused its published identity");
        let runtime = declared_runtime_now(name);
        assert_eq!(
            manifest.compatibility.south_runtime, runtime,
            "{name}: provider-vertex moves no runtime"
        );
        if manifest.api_version.starts_with("task") {
            let task = match name {
                "task-gemini-omni-v2" => 8,
                // A failure category since the served models round (contract 9).
                "task-veo-v2" => 9,
                _ => 7,
            };
            assert_eq!(manifest.compatibility.contracts.get("task"), Some(&task), "{name}");
        }
        if manifest.api_version == south_provider_api::IMAGE_WORLD {
            let media = if matches!(name, "image-gemini" | "image-vertex") { 2 } else { 1 };
            assert_eq!(manifest.compatibility.contracts.get("media"), Some(&media), "{name}");
        }
        if manifest.api_version == south_provider_api::SPEECH_WORLD {
            let media = if name == "speech-elevenlabs" { 3 } else { 1 };
            assert_eq!(
                manifest.compatibility.contracts,
                std::collections::BTreeMap::from([
                    ("media".to_owned(), media),
                    ("speech".to_owned(), 1)
                ]),
                "{name}"
            );
        }
    }
}

/// Declaring immutable body paths changes what `task-minimax-v2` prepares (task contract 6: the
/// host may now inject request extras outside those paths, design record
/// `2026-10-14-task-minimax-immutable-paths.md`), so the package takes a minor version: the
/// published 0.32.0 identity and the unpublished S-S-1 patch 0.32.1 both retire. The runtime and
/// the contracts stay: every task-v2 runtime since contract 6 reads the field, and the poll
/// interval still needs 0.63.0.
#[test]
fn minimax_immutable_paths_retire_the_published_task_minimax_v2_identity() {
    let manifest: ComponentManifestV1 = serde_json::from_str(
        &std::fs::read_to_string(
            repo_root().join("components").join("task-minimax-v2").join("manifest.json"),
        )
        .unwrap(),
    )
    .unwrap();
    for retired in ["0.32.0", "0.32.1"] {
        assert_ne!(manifest.version, retired, "a changed package cannot reuse an identity");
    }
    // Published as 0.33.0 with 0.64.0; speech batch V3-1's Q47 bump made it 0.33.1 and
    // provider-vertex's 0.33.2 (`provider_vertex_retires_every_published_065_package_identity`),
    // then the speech Azure OpenAI families' Q47 bump 0.33.3.
    // Published as 0.33.3 with 0.67.0; the T9 cap field's Q47 bump made it 0.33.4
    // (`t9_cap_field_retires_every_published_067_package_identity`).
    // Published as 0.33.4 with 0.68.0; the glm-coding thinking switch's Q47 bump made it 0.33.5
    // (`glm_thinking_retires_every_published_068_package_identity`).
    // Published as 0.33.5 with 0.69.0; the kimi-code family's Q47 bump made it 0.33.6
    // (`kimi_code_retires_every_published_069_package_identity`).
    // Published as 0.33.6 with 0.70.0; the Vertex task credentials' Q47 bump made it 0.33.7
    // (`task_vertex_credentials_retires_every_published_070_package_identity`).
    // Published as 0.33.7 with 0.71.0; the explicit cache reads' Q47 bump made it 0.33.8
    // (`explicit_cache_reads_retires_every_published_071_package_identity`).
    // Published as 0.33.8 with 0.72.0; the Messages pass-through record's Q47 bump made it 0.33.9
    // (`messages_passthrough_retires_every_published_072_package_identity`).
    // Published as 0.33.9 with 0.73.1; the family model parameters record's Q47 bump made it 0.33.10
    // (`family_model_parameters_retires_every_published_0731_package_identity`).
    // Published as 0.33.10 with 0.74.0; the Kiro image input record's Q47 bump made it 0.33.11
    // (`kiro_images_retires_every_published_074_package_identity`).
    // Published as 0.33.11 with 0.75.0; the Bailian records' Q47 bump made it 0.33.12
    // (`bailian_retires_every_published_075_package_identity`).
    // Published as 0.33.12 with 0.76.0; the Gemini signatures re-pin made it 0.33.13
    // (`gemini_signatures_retires_every_published_076_package_identity`).
    // Published as 0.33.13 with 0.77.0; the Gemini placeholder signature round made it 0.33.14
    // (`gemini_placeholder_retires_every_published_077_package_identity`).
    // Published as 0.33.14 with 0.78.0; the 0.79.0 round made it 0.33.15
    // (`qwen_tier_and_responses_stop_retires_every_published_078_package_identity`).
    // Published as 0.33.15 with 0.79.0; the 0.80.0 round made it 0.33.16
    // (`veo_spelling_and_durationless_asr_retire_every_published_079_package_identity`).
    // Published as 0.33.16 with 0.80.0; the 0.81.0 round made it 0.34.0
    // (`served_models_retires_every_published_080_package_identity`).
    // Published as 0.34.0 with 0.81.0; the 0.82.0 round made it 0.34.1
    // (`sse_line_ends_retire_every_published_081_package_identity`).
    // Published as 0.34.1 with 0.82.0; the 0.83.0 round made it 0.34.2
    // (`client_policy_headers_retire_every_published_082_package_identity`).
    // Published as 0.34.2 with 0.83.0; the 0.83.1 round made it 0.34.3
    // (`first_error_retires_every_published_083_package_identity`).
    // Published as 0.34.3 with 0.85.0; the 0.85.1 round made it 0.34.4
    // (`truncated_tool_calls_retire_every_published_085_package_identity`).
    // Published as 0.34.4 with 0.85.1; the 0.87.0 round made it 0.34.5
    // (`served_model_exclusions_retire_every_published_086_package_identity`).
    // Published as 0.34.5 with 0.87.0; the 0.88.1 round made it 0.34.6
    // (`public_usage_rules_retire_every_published_088_package_identity`).
    // Published as 0.34.6 with 0.88.1; the structured-output round made it 0.34.7
    // (`structured_output_retires_every_published_0881_package_identity`).
    // Published as 0.34.7 with 0.89.0 and 0.90.0; the tool-schema round made it 0.34.8
    // (`tool_parameter_schemas_retire_every_published_0890_package_identity`).
    // Published as 0.34.8 with 0.91.0; the toolchain round made it 0.34.9
    // (`toolchain_197_retires_every_published_0910_package_identity`).
    // Published as 0.34.9 with 0.92.0; the blocked-prompt round made it 0.34.10
    // (`blocked_prompt_retires_every_published_0920_package_identity`).
    assert_eq!(manifest.version, "0.34.10");
    assert_eq!(manifest.compatibility.south_runtime, declared_runtime_now("task-minimax-v2"));
    assert_eq!(manifest.compatibility.contracts.get("task"), Some(&7));
}

/// Speech world step S-S-5 (speech record §14, §18): `compatibility.json` records `contracts.speech`
/// 1, which includes the `url` artifact form's optional `upgrade_insecure` member (V4, SV-Q10), and
/// every speech package declares it beside `media`. No published runtime (0.64.0 and older) records
/// the key, so a host linking one refuses every speech package; each therefore declares this tree's
/// release, which the release commit moves with the workspace version (the I3-2 /
/// `task-gemini-omni-v2` precedent). The packages are unpublished, so they stay 1.0.0 and declaring
/// the contract re-identifies no other package. A host range without `speech`, or one listing only
/// another number, refuses each package by the `speech` contract; one listing `speech` 1 admits it.
#[test]
fn the_speech_packages_declare_contracts_speech_1_and_this_release() {
    let speech = u32::from(south_contracts::speech::SPEECH_CONTRACT_VERSION);
    assert_eq!(speech, 1);
    let mut without_speech = host_range::host_range();
    assert_eq!(without_speech.contracts.remove("speech"), Some(BTreeSet::from([speech])));
    let mut speech_2_only = host_range::host_range();
    speech_2_only.contracts.insert("speech".to_owned(), BTreeSet::from([2]));
    let mut seen = Vec::new();
    for package in shipped_packages() {
        let manifest: ComponentManifestV1 =
            serde_json::from_str(&std::fs::read_to_string(package.join("manifest.json")).unwrap())
                .unwrap();
        if manifest.api_version != south_provider_api::SPEECH_WORLD {
            assert_eq!(manifest.compatibility.contracts.get("speech"), None, "{}", manifest.name);
            continue;
        }
        let name = manifest.name.clone();
        assert_eq!(manifest.version, speech_version(&name), "{name}");
        assert_eq!(manifest.compatibility.contracts.get("speech"), Some(&speech), "{name}");
        assert_eq!(
            manifest.compatibility.south_runtime,
            declared_runtime_now(&name),
            "{name}: declares 0.65.0, the first runtime that records contracts.speech, or later"
        );
        assert_eq!(compatibility_admits(&manifest, &host_range::host_range()), Ok(()), "{name}");
        for refusing in [&without_speech, &speech_2_only] {
            match compatibility_admits(&manifest, refusing) {
                Err(CompatibilityMismatchV2::Contract { name: contract, declared, .. }) => {
                    assert_eq!((contract.as_str(), declared), ("speech", speech), "{name}");
                }
                other => panic!("{name}: a host without speech 1 admitted it: {other:?}"),
            }
        }
        seen.push(name);
    }
    assert_eq!(
        seen,
        [
            "speech-azure",
            "speech-elevenlabs",
            "speech-groq",
            "speech-mimo",
            "speech-minimax",
            "speech-openai-compatible",
            "speech-qwen",
            "speech-vertex",
            "speech-xai",
        ]
    );
}

/// `speech-vertex` 1.1.0 (V4 record `2026-10-15-speech-v4-tts.md` §3.4; lv's Q7 ruling of
/// 2026-09-30, moved into 0.66.0 by lv on 2026-10-15): `mp3`, `opus`, `aac` and `flac`, which 1.0.x
/// served as WAV as native does, are refused before dispatch. A behaviour change is a minor
/// version (the `provider-kiro` 1.1.0 precedent): the published 1.0.0 identity and the unpublished
/// `provider-vertex` patch 1.0.1 both retire. This release cycle already did its Q47 round, so
/// nothing else moves. The manifest changes nothing but its version, so the runtime stays 0.65.0,
/// the first that records `contracts.speech` 1, and the contracts stay `{media: 1, speech: 1}`.
#[test]
fn speech_vertex_1_1_refuses_q7_and_retires_its_published_identity() {
    let manifest: ComponentManifestV1 = serde_json::from_str(
        &std::fs::read_to_string(repo_root().join("components/speech-vertex/manifest.json"))
            .unwrap(),
    )
    .unwrap();
    for retired in ["1.0.0", "1.0.1"] {
        assert_ne!(manifest.version, retired, "a changed package cannot reuse an identity");
    }
    // Published as 1.1.0 with 0.66.0; the speech Azure OpenAI families' Q47 bump made it 1.1.1.
    // Published as 1.1.1 with 0.67.0; the T9 cap field's Q47 bump made it 1.1.2
    // (`t9_cap_field_retires_every_published_067_package_identity`).
    // Published as 1.1.2 with 0.68.0; the glm-coding thinking switch's Q47 bump made it 1.1.3
    // (`glm_thinking_retires_every_published_068_package_identity`).
    // Published as 1.1.3 with 0.69.0; the kimi-code family's Q47 bump made it 1.1.4
    // (`kimi_code_retires_every_published_069_package_identity`).
    // Published as 1.1.4 with 0.70.0; the Vertex task credentials' Q47 bump made it 1.1.5
    // (`task_vertex_credentials_retires_every_published_070_package_identity`).
    // Published as 1.1.5 with 0.71.0; the explicit cache reads' Q47 bump made it 1.1.6
    // (`explicit_cache_reads_retires_every_published_071_package_identity`).
    // Published as 1.1.6 with 0.72.0; the Messages pass-through record's Q47 bump made it 1.1.7
    // (`messages_passthrough_retires_every_published_072_package_identity`).
    // Published as 1.1.7 with 0.73.1; the family model parameters record's Q47 bump made it 1.1.8
    // (`family_model_parameters_retires_every_published_0731_package_identity`).
    // Published as 1.1.8 with 0.74.0; the Kiro image input record's Q47 bump made it 1.1.9
    // (`kiro_images_retires_every_published_074_package_identity`).
    // Published as 1.1.9 with 0.75.0; the Bailian records' Q47 bump made it 1.1.10
    // (`bailian_retires_every_published_075_package_identity`).
    // Published as 1.1.10 with 0.76.0; the Gemini signatures re-pin made it 1.1.11
    // (`gemini_signatures_retires_every_published_076_package_identity`).
    // Published as 1.1.11 with 0.77.0; the Gemini placeholder signature round made it 1.1.12
    // (`gemini_placeholder_retires_every_published_077_package_identity`).
    // Published as 1.1.12 with 0.78.0; the 0.79.0 round made it 1.1.13
    // (`qwen_tier_and_responses_stop_retires_every_published_078_package_identity`).
    // Published as 1.1.13 with 0.79.0; the 0.80.0 round made it 1.1.14
    // (`veo_spelling_and_durationless_asr_retire_every_published_079_package_identity`).
    // Published as 1.1.14 with 0.80.0; the 0.81.0 round made it 1.2.0
    // (`served_models_retires_every_published_080_package_identity`).
    // Published as 1.2.0 with 0.81.0; the 0.82.0 round made it 1.2.1
    // (`sse_line_ends_retire_every_published_081_package_identity`).
    // Published as 1.2.1 with 0.82.0; the 0.83.0 round made it 1.2.2
    // (`client_policy_headers_retire_every_published_082_package_identity`).
    // Published as 1.2.2 with 0.83.0; the 0.83.1 round made it 1.2.3
    // (`first_error_retires_every_published_083_package_identity`).
    // Published as 1.2.3 with 0.85.0; the 0.85.1 round made it 1.2.4
    // (`truncated_tool_calls_retire_every_published_085_package_identity`).
    // Published as 1.2.4 with 0.85.1; the 0.87.0 round made it 1.3.0
    // (`served_model_exclusions_retire_every_published_086_package_identity`).
    // Published as 1.3.0 with 0.87.0; the 0.88.1 round made it 1.3.1
    // (`public_usage_rules_retire_every_published_088_package_identity`).
    // Published as 1.3.1 with 0.88.1; the structured-output round made it 1.3.2
    // (`structured_output_retires_every_published_0881_package_identity`).
    // Published as 1.3.2 with 0.89.0 and 0.90.0; the tool-schema round made it 1.3.3
    // (`tool_parameter_schemas_retire_every_published_0890_package_identity`).
    // Published as 1.3.3 with 0.91.0; the toolchain round made it 1.3.4
    // (`toolchain_197_retires_every_published_0910_package_identity`).
    // Published as 1.3.4 with 0.92.0; the blocked-prompt round made it 1.3.5
    // (`blocked_prompt_retires_every_published_0920_package_identity`).
    assert_eq!(manifest.version, "1.3.5");
    assert_eq!(
        manifest.version,
        south_component_conformance::reference_vertex_speech::VERSION,
        "the guest reports the reference's version"
    );
    assert_eq!(manifest.providers, ["vertex-ai-speech"]);
    assert_eq!(manifest.capabilities.iter().collect::<Vec<_>>(), ["synthesize"]);
    assert_eq!(manifest.compatibility.south_runtime, "0.81.0"); // served_models (release 0.81.0)
    assert_eq!(
        manifest.compatibility.contracts,
        std::collections::BTreeMap::from([("media".to_owned(), 1), ("speech".to_owned(), 1)])
    );
    let mut media_1_only = host_range::host_range();
    media_1_only.contracts.insert("media".to_owned(), BTreeSet::from([1]));
    assert_eq!(compatibility_admits(&manifest, &media_1_only), Ok(()));
}

/// The Vertex task credentials (design record `2026-10-16-task-vertex-credentials.md`): a task
/// package's `credentials` section applies to its Vertex family only (the Gemini API family keeps
/// its static `x-goog-api-key`) and is, apart from `families`, `image-vertex`'s section without
/// its exported `project_id` attribute, which the task world refuses (no value channel; the row
/// endpoint carries the project, record §2). The same stored service-account credential therefore
/// serves both packages, and gate ① admits the manifest.
fn assert_task_vertex_credentials(manifest: &ComponentManifestV1, vertex: &str, gemini: &str) {
    assert_eq!(manifest.validate(), Ok(()), "{}", manifest.name);
    let section = manifest.credentials.as_ref().expect("the Vertex family declares its recipe");
    assert_eq!(section.families.as_deref(), Some(&[vertex.to_owned()][..]));
    assert_eq!(manifest.credentials_for(vertex), Some(section));
    assert_eq!(manifest.credentials_for(gemini), None);
    let image: ComponentManifestV1 = serde_json::from_str(
        &std::fs::read_to_string(repo_root().join("components/image-vertex/manifest.json"))
            .unwrap(),
    )
    .unwrap();
    let mut expected = image.credentials.expect("image-vertex declares the Vertex recipe");
    assert_eq!(expected.families, None);
    assert_eq!(expected.recipes.keys().collect::<Vec<_>>(), ["vertex_sa"]);
    for recipe in expected.recipes.values_mut() {
        assert_eq!(recipe.attributes.keys().collect::<Vec<_>>(), ["project_id"]);
        recipe.attributes.clear();
    }
    expected.families = Some(vec![vertex.to_owned()]);
    assert_eq!(section, &expected);
}

/// `task-veo-v2` gains the `vertex-veo-video` family (design record
/// `docs/design/2026-10-15-veo-vertex-task-component.md` §4, §7; lv 2026-10-15, VV-Q1 (b)): the
/// native arm's Vertex logic in the same package, with the host-minted token presented as `bearer`
/// beside the Gemini API's `header_secret`. A new family and auth arm change behaviour, so the
/// package takes a minor version past the unpublished `provider-vertex` patch 0.35.24 (the same
/// unreleased cycle, so no further Q47 round); the clip stays an upstream URI, so the task contract stays 7 and
/// a task-7-only host still admits it, and the runtime stays the oldest that admits the manifest.
/// 0.37.0 (design record `2026-10-16-task-vertex-credentials.md`) adds the Vertex family's
/// `credentials` section, so the package mints its own token instead of the host's `vertex_ai` row
/// type doing it ([`assert_task_vertex_credentials`]); 0.57.0 still admits the manifest.
#[test]
fn task_veo_v2_gains_the_vertex_family_and_bearer() {
    let manifest: ComponentManifestV1 = serde_json::from_str(
        &std::fs::read_to_string(repo_root().join("components/task-veo-v2/manifest.json")).unwrap(),
    )
    .unwrap();
    // 0.36.0 was published with 0.66.0; Q-VV1's poll prefix rewrite (lv 2026-10-15) is a
    // behaviour fix in the same family, so the package takes a patch
    // (`veo_task_suite_v2::a_project_number_operation_name_is_polled_under_the_binding_prefix`).
    for retired in
        ["0.35.23", "0.35.24", "0.36.0", "0.36.1", "0.36.2", "0.36.3", "0.36.4", "0.37.0"]
    {
        assert_ne!(manifest.version, retired, "a changed package cannot reuse an identity");
    }
    // Published as 0.36.1 with 0.67.0; the T9 cap field's Q47 bump made it 0.36.2
    // (`t9_cap_field_retires_every_published_067_package_identity`).
    // Published as 0.36.2 with 0.68.0; the glm-coding thinking switch's Q47 bump made it 0.36.3
    // (`glm_thinking_retires_every_published_068_package_identity`).
    // Published as 0.36.3 with 0.69.0; the kimi-code family's Q47 bump made it 0.36.4
    // (`kimi_code_retires_every_published_069_package_identity`).
    // Published as 0.36.4 with 0.70.0; the Vertex task credentials' minor made it 0.37.0
    // (`task_vertex_credentials_retires_every_published_070_package_identity`).
    // Published as 0.37.0 with 0.71.0; the explicit cache reads' Q47 bump made it 0.37.1
    // (`explicit_cache_reads_retires_every_published_071_package_identity`).
    // Published as 0.37.1 with 0.72.0; the Messages pass-through record's Q47 bump made it 0.37.2
    // (`messages_passthrough_retires_every_published_072_package_identity`).
    // Published as 0.37.2 with 0.73.1; the family model parameters record's Q47 bump made it 0.37.3
    // (`family_model_parameters_retires_every_published_0731_package_identity`).
    // Published as 0.37.3 with 0.74.0; the Kiro image input record's Q47 bump made it 0.37.4
    // (`kiro_images_retires_every_published_074_package_identity`).
    // Published as 0.37.4 with 0.75.0; the Bailian records' Q47 bump made it 0.37.5
    // (`bailian_retires_every_published_075_package_identity`).
    // Published as 0.37.5 with 0.76.0; the Gemini signatures re-pin made it 0.37.6
    // (`gemini_signatures_retires_every_published_076_package_identity`).
    // Published as 0.37.6 with 0.77.0; the Gemini placeholder signature round made it 0.37.7
    // (`gemini_placeholder_retires_every_published_077_package_identity`).
    // Published as 0.37.7 with 0.78.0; the 0.79.0 round made it 0.37.8
    // (`qwen_tier_and_responses_stop_retires_every_published_078_package_identity`).
    // Published as 0.37.8 with 0.79.0; the 0.80.0 round made it 0.38.0
    // (`veo_spelling_and_durationless_asr_retire_every_published_079_package_identity`).
    // Published as 0.38.0 with 0.80.0; the 0.81.0 round made it 0.39.0
    // (`served_models_retires_every_published_080_package_identity`).
    // Published as 0.39.0 with 0.81.0; the 0.82.0 round made it 0.39.1
    // (`sse_line_ends_retire_every_published_081_package_identity`).
    // Published as 0.39.1 with 0.82.0; the 0.83.0 round made it 0.39.2
    // (`client_policy_headers_retire_every_published_082_package_identity`).
    // Published as 0.39.2 with 0.83.0; the 0.83.1 round made it 0.39.3
    // (`first_error_retires_every_published_083_package_identity`).
    // Published as 0.39.3 with 0.85.0; the 0.85.1 round made it 0.39.4
    // (`truncated_tool_calls_retire_every_published_085_package_identity`).
    // Published as 0.39.4 with 0.85.1; the 0.87.0 round made it 0.39.5
    // (`served_model_exclusions_retire_every_published_086_package_identity`).
    // Published as 0.39.5 with 0.87.0; the 0.88.1 round made it 0.39.6
    // (`public_usage_rules_retire_every_published_088_package_identity`).
    // Published as 0.39.6 with 0.88.1; the structured-output round made it 0.39.7
    // (`structured_output_retires_every_published_0881_package_identity`).
    // Published as 0.39.7 with 0.89.0 and 0.90.0; the tool-schema round made it 0.39.8
    // (`tool_parameter_schemas_retire_every_published_0890_package_identity`).
    // Published as 0.39.8 with 0.91.0; the toolchain round made it 0.39.9
    // (`toolchain_197_retires_every_published_0910_package_identity`).
    // Published as 0.39.9 with 0.92.0; the blocked-prompt round made it 0.39.10
    // (`blocked_prompt_retires_every_published_0920_package_identity`).
    assert_eq!(manifest.version, "0.39.10");
    assert_eq!(manifest.providers, ["veo-video", "vertex-veo-video"]);
    assert_eq!(manifest.auth_arms.iter().collect::<Vec<_>>(), ["bearer", "header_secret"]);
    assert_eq!(
        manifest.compatibility.contracts.get("task"),
        Some(&9),
        "a failure category (contract 9)"
    );
    assert_eq!(manifest.compatibility.south_runtime, declared_runtime_now("task-veo-v2"));
    assert_task_vertex_credentials(&manifest, "vertex-veo-video", "veo-video");
    assert!(manifest.declared_keys("vertex-veo-video").is_empty(), "no config_schema (record §2)");
    // Contract 9 since the served models round: a host whose range stops at 8 refuses it.
    let mut task_7_and_8 = host_range::host_range();
    task_7_and_8.contracts.insert("task".to_owned(), [7, 8].into());
    assert!(compatibility_admits(&manifest, &task_7_and_8).is_err());
    assert_eq!(compatibility_admits(&manifest, &host_range::host_range()), Ok(()));
}

/// The speech `azure-openai` families (design record `2026-10-15-speech-azure-openai.md` §8) change
/// `south-component-conformance` (0.65.0 → 0.66.0) after release 0.66.0, which every guest links,
/// so every `component.wasm` changes: each identity published with 0.66.0 retires. Only
/// `speech-openai-compatible` changes behaviour, a minor (1.0.1 → 1.1.0); every other package takes
/// a patch. No package moves its `south_runtime` or its `contracts`. The identity each package took
/// here was published with 0.67.0 and retires in turn: the T9 cap field gave every package one more
/// (`t9_cap_field_retires_every_published_067_package_identity`).
/// A package, an identity it published, the identity the round gave it, its `south_runtime` and its
/// `contracts`.
type RetiredIdentity<'a> = (&'a str, &'a str, &'a str, &'a str, &'a [(&'a str, u32)]);

#[test]
fn speech_azure_openai_retires_every_published_066_package_identity() {
    let rows: [RetiredIdentity<'_>; 40] = [
        ("embeddings-gemini", "1.1.15", "1.1.16", "0.77.0", &[("embeddings", 2)]),
        ("embeddings-openai-compatible", "1.0.18", "1.0.19", "0.77.0", &[("embeddings", 1)]),
        ("embeddings-vertex", "1.0.17", "1.0.18", "0.77.0", &[("embeddings", 1)]),
        ("image-azure", "1.0.14", "1.0.15", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-gemini", "1.0.8", "1.0.9", "0.81.0", &[("image", 1), ("media", 2)]),
        ("image-ideogram", "1.0.6", "1.0.7", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-minimax", "1.0.9", "1.0.10", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-qwen", "1.0.9", "1.0.10", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-reve", "1.0.0", "1.0.1", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-stability", "1.0.7", "1.0.8", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-vertex", "1.0.3", "1.0.4", "0.81.0", &[("image", 1), ("media", 2)]),
        ("image-xai", "1.0.0", "1.0.1", "0.81.0", &[("image", 1), ("media", 1)]),
        ("provider-anthropic", "1.2.0", "1.2.1", "0.77.0", &[]),
        ("provider-anthropic-bedrock-invoke", "1.1.10", "1.1.11", "0.77.0", &[]),
        ("provider-bedrock-converse", "1.1.10", "1.1.11", "0.77.0", &[]),
        ("provider-bedrock-converse-bearer", "1.1.10", "1.1.11", "0.77.0", &[]),
        ("provider-gemini", "1.3.10", "1.3.11", "0.77.0", &[]),
        ("provider-kiro", "1.1.1", "1.1.2", "0.77.0", &[]),
        ("provider-openai-compatible", "2.7.0", "2.7.1", "0.83.0", &[]),
        ("provider-openai-responses", "1.4.0", "1.4.1", "0.77.0", &[]),
        ("provider-vertex", "1.0.0", "1.0.1", "0.77.0", &[]),
        ("speech-azure", "1.0.1", "1.0.2", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-elevenlabs", "1.0.1", "1.0.2", "0.81.0", &[("media", 3), ("speech", 1)]),
        ("speech-groq", "1.0.1", "1.0.2", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-mimo", "1.0.1", "1.0.2", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-minimax", "1.0.1", "1.0.2", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-openai-compatible", "1.0.1", "1.1.0", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-qwen", "1.0.1", "1.0.2", "0.87.0", &[("media", 1), ("speech", 1)]),
        ("speech-vertex", "1.1.0", "1.1.1", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-xai", "1.0.1", "1.0.2", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("task-bailian-v2", "0.31.24", "0.31.25", "0.81.0", &[("task", 7)]),
        ("task-byteplus-v2", "0.36.24", "0.36.25", "0.81.0", &[("task", 7)]),
        ("task-gemini-omni-v2", "0.1.4", "0.1.5", "0.81.0", &[("media", 1), ("task", 8)]),
        ("task-gmi-image-v2", "0.35.24", "0.35.25", "0.81.0", &[("task", 7)]),
        ("task-kling", "1.0.27", "1.0.28", "0.81.0", &[("task", 7)]),
        ("task-kling-v2", "0.32.25", "0.32.26", "0.81.0", &[("task", 7)]),
        ("task-minimax-v2", "0.33.2", "0.33.3", "0.81.0", &[("task", 7)]),
        ("task-veo-v2", "0.36.0", "0.36.1", "0.81.0", &[("task", 9)]),
        ("task-wan-image-v2", "0.35.24", "0.35.25", "0.81.0", &[("task", 7)]),
        ("task-xai-v2", "0.35.24", "0.35.25", "0.81.0", &[("task", 7)]),
    ];
    let shipped: BTreeSet<&str> = rows.iter().map(|row| row.0).collect();
    assert_eq!(shipped, published_with_069(), "every official package takes the round");
    for (name, published, now, runtime, contracts) in rows {
        let manifest: ComponentManifestV1 = serde_json::from_str(
            &std::fs::read_to_string(
                repo_root().join("components").join(name).join("manifest.json"),
            )
            .unwrap(),
        )
        .unwrap();
        assert_ne!(manifest.version, published, "{name} reused its published identity");
        assert_ne!(manifest.version, now, "{name} reused its identity published with 0.67.0");
        assert_eq!(
            manifest.compatibility.south_runtime, runtime,
            "{name}: the round moves no runtime"
        );
        let contracts: std::collections::BTreeMap<String, u32> =
            contracts.iter().map(|(world, version)| ((*world).to_owned(), *version)).collect();
        assert_eq!(manifest.compatibility.contracts, contracts, "{name}");
    }
}

/// `speech-openai-compatible` 1.1.0 (design record `2026-10-15-speech-azure-openai.md` §3, §7):
/// the families `azure-openai-v1` and `azure-openai-dated` after `openai-compatible`, the
/// `header_secret` arm beside `bearer`, and the dated family's `api_version` key, byte for byte the
/// provider world's. The runtime and the contracts stay: `header_secret`, a key with a `default`
/// and the `api_version_date` syntax all predate the speech world.
#[test]
fn speech_openai_compatible_1_1_adds_the_azure_openai_families() {
    let read = |name: &str| -> serde_json::Value {
        serde_json::from_str(
            &std::fs::read_to_string(
                repo_root().join("components").join(name).join("manifest.json"),
            )
            .unwrap(),
        )
        .unwrap()
    };
    let manifest: ComponentManifestV1 =
        serde_json::from_value(read("speech-openai-compatible")).unwrap();
    for retired in ["1.0.0", "1.0.1", "1.0.2", "1.1.0", "1.1.1", "1.1.2", "1.1.3", "1.1.4"] {
        assert_ne!(manifest.version, retired, "a changed package cannot reuse an identity");
    }
    // Published as 1.1.0 with 0.67.0; the T9 cap field's Q47 bump made it 1.1.1
    // (`t9_cap_field_retires_every_published_067_package_identity`).
    // Published as 1.1.1 with 0.68.0; the glm-coding thinking switch's Q47 bump made it 1.1.2
    // (`glm_thinking_retires_every_published_068_package_identity`).
    // Published as 1.1.2 with 0.69.0; the kimi-code family's Q47 bump made it 1.1.3
    // (`kimi_code_retires_every_published_069_package_identity`).
    // Published as 1.1.3 with 0.70.0; the Vertex task credentials' Q47 bump made it 1.1.4
    // (`task_vertex_credentials_retires_every_published_070_package_identity`).
    // Published as 1.1.4 with 0.71.0; the explicit cache reads' Q47 bump made it 1.1.5
    // (`explicit_cache_reads_retires_every_published_071_package_identity`).
    // Published as 1.1.5 with 0.72.0; the Messages pass-through record's Q47 bump made it 1.1.6
    // (`messages_passthrough_retires_every_published_072_package_identity`).
    // Published as 1.1.6 with 0.73.1; the family model parameters record's Q47 bump made it 1.1.7
    // (`family_model_parameters_retires_every_published_0731_package_identity`).
    // Published as 1.1.7 with 0.74.0; the Kiro image input record's Q47 bump made it 1.1.8
    // (`kiro_images_retires_every_published_074_package_identity`).
    // Published as 1.1.8 with 0.75.0; the Bailian records' Q47 bump made it 1.1.9
    // (`bailian_retires_every_published_075_package_identity`).
    // Published as 1.1.9 with 0.76.0; the Gemini signatures re-pin made it 1.1.10
    // (`gemini_signatures_retires_every_published_076_package_identity`).
    // Published as 1.1.10 with 0.77.0; the Gemini placeholder signature round made it 1.1.11
    // (`gemini_placeholder_retires_every_published_077_package_identity`).
    // Published as 1.1.11 with 0.78.0; the 0.79.0 round made it 1.1.12
    // (`qwen_tier_and_responses_stop_retires_every_published_078_package_identity`).
    // Published as 1.1.12 with 0.79.0; the 0.80.0 round made it 1.2.0
    // (`veo_spelling_and_durationless_asr_retire_every_published_079_package_identity`).
    // Published as 1.2.0 with 0.80.0; the 0.81.0 round made it 1.3.0
    // (`served_models_retires_every_published_080_package_identity`).
    // Published as 1.3.0 with 0.81.0; the 0.82.0 round made it 1.3.1
    // (`sse_line_ends_retire_every_published_081_package_identity`).
    // Published as 1.3.1 with 0.82.0; the 0.83.0 round made it 1.3.2
    // (`client_policy_headers_retire_every_published_082_package_identity`).
    // Published as 1.3.2 with 0.83.0; the 0.83.1 round made it 1.3.3
    // (`first_error_retires_every_published_083_package_identity`).
    // Published as 1.3.3 with 0.85.0; the 0.85.1 round made it 1.3.4
    // (`truncated_tool_calls_retire_every_published_085_package_identity`).
    // Published as 1.3.4 with 0.85.1; the 0.87.0 round made it 1.3.5
    // (`served_model_exclusions_retire_every_published_086_package_identity`).
    // Published as 1.3.5 with 0.87.0; the 0.88.1 round made it 1.3.6
    // (`public_usage_rules_retire_every_published_088_package_identity`).
    // Published as 1.3.6 with 0.88.1; the structured-output round made it 1.3.7
    // (`structured_output_retires_every_published_0881_package_identity`).
    // Published as 1.3.7 with 0.89.0 and 0.90.0; the tool-schema round made it 1.3.8
    // (`tool_parameter_schemas_retire_every_published_0890_package_identity`).
    // Published as 1.3.8 with 0.91.0; the toolchain round made it 1.3.9
    // (`toolchain_197_retires_every_published_0910_package_identity`).
    // Published as 1.3.9 with 0.92.0; the blocked-prompt round made it 1.3.10
    // (`blocked_prompt_retires_every_published_0920_package_identity`).
    assert_eq!(manifest.version, "1.3.10");
    assert_eq!(
        manifest.version,
        south_component_conformance::reference_openai_compatible_speech::VERSION,
        "the guest reports the reference's version"
    );
    assert_eq!(
        manifest.providers.iter().collect::<Vec<_>>(),
        ["openai-compatible", "azure-openai-v1", "azure-openai-dated"]
    );
    assert_eq!(manifest.auth_arms.iter().collect::<Vec<_>>(), ["bearer", "header_secret"]);
    assert!(manifest.declared_keys("openai-compatible").is_empty());
    assert!(manifest.declared_keys("azure-openai-v1").is_empty());
    assert_eq!(manifest.declared_keys("azure-openai-dated"), BTreeSet::from(["api_version"]));
    // The provider world's family also declares `max_tokens_field` (T9 record §4 D6), which speech
    // has no use for: the shared key is the same byte for byte.
    assert_eq!(
        read("speech-openai-compatible")["config_schema"]["azure-openai-dated"]["api_version"],
        read("provider-openai-compatible")["config_schema"]["azure-openai-dated"]["api_version"]
    );
    assert!(manifest.query_parameters.is_empty());
    assert_eq!(manifest.compatibility.south_runtime, "0.81.0"); // served_models (release 0.81.0)
    assert_eq!(compatibility_admits(&manifest, &host_range::host_range()), Ok(()));
}

/// The T9 cap field (design record `2026-10-15-openai-compatible-t9.md` §4 D6, revision of
/// 2026-10-15) changes `south-component-conformance` (0.66.0 → 0.67.0) after release 0.67.0, which
/// every guest links, so every `component.wasm` changes: each identity published with 0.67.0
/// retires. Only `provider-openai-compatible` changes behaviour (the two Azure `OpenAI` families
/// write the cap as `max_completion_tokens` unless the row's `max_tokens_field` says otherwise), a
/// minor (2.7.1 → 2.8.0); every other package takes a patch. No package moves its `south_runtime`
/// or its `contracts`: an `enum` config key with a `default` predates 0.60.0. The identity each
/// package took here was published with 0.68.0 and retires in turn: the `glm-coding` thinking
/// switch gave every package one more (`glm_thinking_retires_every_published_068_package_identity`).
#[test]
fn t9_cap_field_retires_every_published_067_package_identity() {
    let rows: [RetiredIdentity<'_>; 40] = [
        ("embeddings-gemini", "1.1.16", "1.1.17", "0.77.0", &[("embeddings", 2)]),
        ("embeddings-openai-compatible", "1.0.19", "1.0.20", "0.77.0", &[("embeddings", 1)]),
        ("embeddings-vertex", "1.0.18", "1.0.19", "0.77.0", &[("embeddings", 1)]),
        ("image-azure", "1.0.15", "1.0.16", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-gemini", "1.0.9", "1.0.10", "0.81.0", &[("image", 1), ("media", 2)]),
        ("image-ideogram", "1.0.7", "1.0.8", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-minimax", "1.0.10", "1.0.11", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-qwen", "1.0.10", "1.0.11", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-reve", "1.0.1", "1.0.2", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-stability", "1.0.8", "1.0.9", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-vertex", "1.0.4", "1.0.5", "0.81.0", &[("image", 1), ("media", 2)]),
        ("image-xai", "1.0.1", "1.0.2", "0.81.0", &[("image", 1), ("media", 1)]),
        ("provider-anthropic", "1.2.1", "1.2.2", "0.77.0", &[]),
        ("provider-anthropic-bedrock-invoke", "1.1.11", "1.1.12", "0.77.0", &[]),
        ("provider-bedrock-converse", "1.1.11", "1.1.12", "0.77.0", &[]),
        ("provider-bedrock-converse-bearer", "1.1.11", "1.1.12", "0.77.0", &[]),
        ("provider-gemini", "1.3.11", "1.3.12", "0.77.0", &[]),
        ("provider-kiro", "1.1.2", "1.1.3", "0.77.0", &[]),
        ("provider-openai-compatible", "2.7.1", "2.8.0", "0.83.0", &[]),
        ("provider-openai-responses", "1.4.1", "1.4.2", "0.77.0", &[]),
        ("provider-vertex", "1.0.1", "1.0.2", "0.77.0", &[]),
        ("speech-azure", "1.0.2", "1.0.3", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-elevenlabs", "1.0.2", "1.0.3", "0.81.0", &[("media", 3), ("speech", 1)]),
        ("speech-groq", "1.0.2", "1.0.3", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-mimo", "1.0.2", "1.0.3", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-minimax", "1.0.2", "1.0.3", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-openai-compatible", "1.1.0", "1.1.1", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-qwen", "1.0.2", "1.0.3", "0.87.0", &[("media", 1), ("speech", 1)]),
        ("speech-vertex", "1.1.1", "1.1.2", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-xai", "1.0.2", "1.0.3", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("task-bailian-v2", "0.31.25", "0.31.26", "0.81.0", &[("task", 7)]),
        ("task-byteplus-v2", "0.36.25", "0.36.26", "0.81.0", &[("task", 7)]),
        ("task-gemini-omni-v2", "0.1.5", "0.1.6", "0.81.0", &[("media", 1), ("task", 8)]),
        ("task-gmi-image-v2", "0.35.25", "0.35.26", "0.81.0", &[("task", 7)]),
        ("task-kling", "1.0.28", "1.0.29", "0.81.0", &[("task", 7)]),
        ("task-kling-v2", "0.32.26", "0.32.27", "0.81.0", &[("task", 7)]),
        ("task-minimax-v2", "0.33.3", "0.33.4", "0.81.0", &[("task", 7)]),
        ("task-veo-v2", "0.36.1", "0.36.2", "0.81.0", &[("task", 9)]),
        ("task-wan-image-v2", "0.35.25", "0.35.26", "0.81.0", &[("task", 7)]),
        ("task-xai-v2", "0.35.25", "0.35.26", "0.81.0", &[("task", 7)]),
    ];
    let shipped: BTreeSet<&str> = rows.iter().map(|row| row.0).collect();
    assert_eq!(shipped, published_with_069(), "every official package takes the round");
    for (name, published, now, runtime, contracts) in rows {
        let manifest: ComponentManifestV1 = serde_json::from_str(
            &std::fs::read_to_string(
                repo_root().join("components").join(name).join("manifest.json"),
            )
            .unwrap(),
        )
        .unwrap();
        assert_ne!(manifest.version, published, "{name} reused its identity published with 0.67.0");
        assert_ne!(manifest.version, now, "{name} reused its identity published with 0.68.0");
        assert_eq!(
            manifest.compatibility.south_runtime, runtime,
            "{name}: the round moves no runtime"
        );
        let contracts: std::collections::BTreeMap<String, u32> =
            contracts.iter().map(|(world, version)| ((*world).to_owned(), *version)).collect();
        assert_eq!(manifest.compatibility.contracts, contracts, "{name}");
    }
}

/// The `glm-coding` thinking switch (design record `2026-10-16-glm-coding-messages.md` §5 O1 and
/// §6 Q-GM2 (a), lv 2026-10-16; option A+ of `2026-10-15-openai-compatible-t9.md` §10) changes
/// `south-component-conformance` (0.67.0 → 0.68.0) after release 0.68.0, which every guest links,
/// so every `component.wasm` changes: each identity published with 0.68.0 retires. Only
/// `provider-openai-compatible` changes behaviour (`glm-coding` renders `reasoning.mode` `enabled` /
/// `disabled` as Z.ai's `thinking.type`), a minor (2.8.0 → 2.9.0); every other package takes a
/// patch. No package moves its `south_runtime` or its `contracts`. The identity each package took
/// here was published with 0.69.0 and retires in turn: the `kimi-code` family gave every package
/// one more (`kimi_code_retires_every_published_069_package_identity`).
#[test]
fn glm_thinking_retires_every_published_068_package_identity() {
    let rows: [RetiredIdentity<'_>; 40] = [
        ("embeddings-gemini", "1.1.17", "1.1.18", "0.77.0", &[("embeddings", 2)]),
        ("embeddings-openai-compatible", "1.0.20", "1.0.21", "0.77.0", &[("embeddings", 1)]),
        ("embeddings-vertex", "1.0.19", "1.0.20", "0.77.0", &[("embeddings", 1)]),
        ("image-azure", "1.0.16", "1.0.17", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-gemini", "1.0.10", "1.0.11", "0.81.0", &[("image", 1), ("media", 2)]),
        ("image-ideogram", "1.0.8", "1.0.9", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-minimax", "1.0.11", "1.0.12", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-qwen", "1.0.11", "1.0.12", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-reve", "1.0.2", "1.0.3", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-stability", "1.0.9", "1.0.10", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-vertex", "1.0.5", "1.0.6", "0.81.0", &[("image", 1), ("media", 2)]),
        ("image-xai", "1.0.2", "1.0.3", "0.81.0", &[("image", 1), ("media", 1)]),
        ("provider-anthropic", "1.2.2", "1.2.3", "0.77.0", &[]),
        ("provider-anthropic-bedrock-invoke", "1.1.12", "1.1.13", "0.77.0", &[]),
        ("provider-bedrock-converse", "1.1.12", "1.1.13", "0.77.0", &[]),
        ("provider-bedrock-converse-bearer", "1.1.12", "1.1.13", "0.77.0", &[]),
        ("provider-gemini", "1.3.12", "1.3.13", "0.77.0", &[]),
        ("provider-kiro", "1.1.3", "1.1.4", "0.77.0", &[]),
        ("provider-openai-compatible", "2.8.0", "2.9.0", "0.83.0", &[]),
        ("provider-openai-responses", "1.4.2", "1.4.3", "0.77.0", &[]),
        ("provider-vertex", "1.0.2", "1.0.3", "0.77.0", &[]),
        ("speech-azure", "1.0.3", "1.0.4", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-elevenlabs", "1.0.3", "1.0.4", "0.81.0", &[("media", 3), ("speech", 1)]),
        ("speech-groq", "1.0.3", "1.0.4", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-mimo", "1.0.3", "1.0.4", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-minimax", "1.0.3", "1.0.4", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-openai-compatible", "1.1.1", "1.1.2", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-qwen", "1.0.3", "1.0.4", "0.87.0", &[("media", 1), ("speech", 1)]),
        ("speech-vertex", "1.1.2", "1.1.3", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-xai", "1.0.3", "1.0.4", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("task-bailian-v2", "0.31.26", "0.31.27", "0.81.0", &[("task", 7)]),
        ("task-byteplus-v2", "0.36.26", "0.36.27", "0.81.0", &[("task", 7)]),
        ("task-gemini-omni-v2", "0.1.6", "0.1.7", "0.81.0", &[("media", 1), ("task", 8)]),
        ("task-gmi-image-v2", "0.35.26", "0.35.27", "0.81.0", &[("task", 7)]),
        ("task-kling", "1.0.29", "1.0.30", "0.81.0", &[("task", 7)]),
        ("task-kling-v2", "0.32.27", "0.32.28", "0.81.0", &[("task", 7)]),
        ("task-minimax-v2", "0.33.4", "0.33.5", "0.81.0", &[("task", 7)]),
        ("task-veo-v2", "0.36.2", "0.36.3", "0.81.0", &[("task", 9)]),
        ("task-wan-image-v2", "0.35.26", "0.35.27", "0.81.0", &[("task", 7)]),
        ("task-xai-v2", "0.35.26", "0.35.27", "0.81.0", &[("task", 7)]),
    ];
    let shipped: BTreeSet<&str> = rows.iter().map(|row| row.0).collect();
    assert_eq!(shipped, published_with_069(), "every official package takes the round");
    for (name, published, now, runtime, contracts) in rows {
        let manifest: ComponentManifestV1 = serde_json::from_str(
            &std::fs::read_to_string(
                repo_root().join("components").join(name).join("manifest.json"),
            )
            .unwrap(),
        )
        .unwrap();
        assert_ne!(manifest.version, published, "{name} reused its identity published with 0.68.0");
        assert_ne!(manifest.version, now, "{name} reused its identity published with 0.69.0");
        assert_eq!(
            manifest.compatibility.south_runtime, runtime,
            "{name}: the round moves no runtime"
        );
        let contracts: std::collections::BTreeMap<String, u32> =
            contracts.iter().map(|(world, version)| ((*world).to_owned(), *version)).collect();
        assert_eq!(manifest.compatibility.contracts, contracts, "{name}");
    }
}

/// The `kimi-code` family (design record `2026-10-16-kimi-code-family.md`, lv 2026-10-16) changes
/// `south-component-conformance` (0.68.0 → 0.69.0) after release 0.69.0, which every guest links,
/// so every `component.wasm` changes: each identity published with 0.69.0 retires. Only
/// `provider-openai-compatible` changes behaviour (it declares the new family), a minor
/// (2.9.0 → 2.10.0); every other package takes a patch. No package moves its `south_runtime` or
/// its `contracts`. The identity each package took here was published with 0.70.0 and retires in
/// turn: the Vertex task credentials gave every package one more
/// (`task_vertex_credentials_retires_every_published_070_package_identity`).
#[test]
fn kimi_code_retires_every_published_069_package_identity() {
    let rows: [RetiredIdentity<'_>; 40] = [
        ("embeddings-gemini", "1.1.18", "1.1.19", "0.77.0", &[("embeddings", 2)]),
        ("embeddings-openai-compatible", "1.0.21", "1.0.22", "0.77.0", &[("embeddings", 1)]),
        ("embeddings-vertex", "1.0.20", "1.0.21", "0.77.0", &[("embeddings", 1)]),
        ("image-azure", "1.0.17", "1.0.18", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-gemini", "1.0.11", "1.0.12", "0.81.0", &[("image", 1), ("media", 2)]),
        ("image-ideogram", "1.0.9", "1.0.10", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-minimax", "1.0.12", "1.0.13", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-qwen", "1.0.12", "1.0.13", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-reve", "1.0.3", "1.0.4", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-stability", "1.0.10", "1.0.11", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-vertex", "1.0.6", "1.0.7", "0.81.0", &[("image", 1), ("media", 2)]),
        ("image-xai", "1.0.3", "1.0.4", "0.81.0", &[("image", 1), ("media", 1)]),
        ("provider-anthropic", "1.2.3", "1.2.4", "0.77.0", &[]),
        ("provider-anthropic-bedrock-invoke", "1.1.13", "1.1.14", "0.77.0", &[]),
        ("provider-bedrock-converse", "1.1.13", "1.1.14", "0.77.0", &[]),
        ("provider-bedrock-converse-bearer", "1.1.13", "1.1.14", "0.77.0", &[]),
        ("provider-gemini", "1.3.13", "1.3.14", "0.77.0", &[]),
        ("provider-kiro", "1.1.4", "1.1.5", "0.77.0", &[]),
        ("provider-openai-compatible", "2.9.0", "2.10.0", "0.83.0", &[]),
        ("provider-openai-responses", "1.4.3", "1.4.4", "0.77.0", &[]),
        ("provider-vertex", "1.0.3", "1.0.4", "0.77.0", &[]),
        ("speech-azure", "1.0.4", "1.0.5", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-elevenlabs", "1.0.4", "1.0.5", "0.81.0", &[("media", 3), ("speech", 1)]),
        ("speech-groq", "1.0.4", "1.0.5", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-mimo", "1.0.4", "1.0.5", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-minimax", "1.0.4", "1.0.5", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-openai-compatible", "1.1.2", "1.1.3", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-qwen", "1.0.4", "1.0.5", "0.87.0", &[("media", 1), ("speech", 1)]),
        ("speech-vertex", "1.1.3", "1.1.4", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-xai", "1.0.4", "1.0.5", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("task-bailian-v2", "0.31.27", "0.31.28", "0.81.0", &[("task", 7)]),
        ("task-byteplus-v2", "0.36.27", "0.36.28", "0.81.0", &[("task", 7)]),
        ("task-gemini-omni-v2", "0.1.7", "0.1.8", "0.81.0", &[("media", 1), ("task", 8)]),
        ("task-gmi-image-v2", "0.35.27", "0.35.28", "0.81.0", &[("task", 7)]),
        ("task-kling", "1.0.30", "1.0.31", "0.81.0", &[("task", 7)]),
        ("task-kling-v2", "0.32.28", "0.32.29", "0.81.0", &[("task", 7)]),
        ("task-minimax-v2", "0.33.5", "0.33.6", "0.81.0", &[("task", 7)]),
        ("task-veo-v2", "0.36.3", "0.36.4", "0.81.0", &[("task", 9)]),
        ("task-wan-image-v2", "0.35.27", "0.35.28", "0.81.0", &[("task", 7)]),
        ("task-xai-v2", "0.35.27", "0.35.28", "0.81.0", &[("task", 7)]),
    ];
    let shipped: BTreeSet<&str> = rows.iter().map(|row| row.0).collect();
    assert_eq!(shipped, published_with_069(), "every official package takes the round");
    for (name, published, now, runtime, contracts) in rows {
        let manifest: ComponentManifestV1 = serde_json::from_str(
            &std::fs::read_to_string(
                repo_root().join("components").join(name).join("manifest.json"),
            )
            .unwrap(),
        )
        .unwrap();
        assert_ne!(manifest.version, published, "{name} reused its identity published with 0.69.0");
        assert_ne!(manifest.version, now, "{name} reused its identity published with 0.70.0");
        assert_eq!(
            manifest.compatibility.south_runtime, runtime,
            "{name}: the round moves no runtime"
        );
        let contracts: std::collections::BTreeMap<String, u32> =
            contracts.iter().map(|(world, version)| ((*world).to_owned(), *version)).collect();
        assert_eq!(manifest.compatibility.contracts, contracts, "{name}");
    }
}

/// The Vertex task credentials (design record `2026-10-16-task-vertex-credentials.md`, lv
/// 2026-10-16) change `south-component-conformance` (0.69.0 → 0.70.0) after release 0.70.0, which
/// every guest links, so every `component.wasm` changes: each identity published with 0.70.0
/// retires, `image-openai-compatible`'s first one included. Only `task-veo-v2` and
/// `task-gemini-omni-v2` change what they declare (a `credentials` section scoped to their Vertex
/// family), a minor each (0.36.4 → 0.37.0, 0.1.8 → 0.2.0); every other package takes a patch. No
/// package moves its `south_runtime` or its `contracts`. The identity each package took here was
/// published with 0.71.0 and retires in turn: the explicit cache reads gave every package one more
/// (`explicit_cache_reads_retires_every_published_071_package_identity`).
#[test]
fn task_vertex_credentials_retires_every_published_070_package_identity() {
    let rows: [RetiredIdentity<'_>; 41] = [
        ("embeddings-gemini", "1.1.19", "1.1.20", "0.77.0", &[("embeddings", 2)]),
        ("embeddings-openai-compatible", "1.0.22", "1.0.23", "0.77.0", &[("embeddings", 1)]),
        ("embeddings-vertex", "1.0.21", "1.0.22", "0.77.0", &[("embeddings", 1)]),
        ("image-azure", "1.0.18", "1.0.19", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-gemini", "1.0.12", "1.0.13", "0.81.0", &[("image", 1), ("media", 2)]),
        ("image-ideogram", "1.0.10", "1.0.11", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-minimax", "1.0.13", "1.0.14", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-openai-compatible", "1.0.0", "1.0.1", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-qwen", "1.0.13", "1.0.14", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-reve", "1.0.4", "1.0.5", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-stability", "1.0.11", "1.0.12", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-vertex", "1.0.7", "1.0.8", "0.81.0", &[("image", 1), ("media", 2)]),
        ("image-xai", "1.0.4", "1.0.5", "0.81.0", &[("image", 1), ("media", 1)]),
        ("provider-anthropic", "1.2.4", "1.2.5", "0.77.0", &[]),
        ("provider-anthropic-bedrock-invoke", "1.1.14", "1.1.15", "0.77.0", &[]),
        ("provider-bedrock-converse", "1.1.14", "1.1.15", "0.77.0", &[]),
        ("provider-bedrock-converse-bearer", "1.1.14", "1.1.15", "0.77.0", &[]),
        ("provider-gemini", "1.3.14", "1.3.15", "0.77.0", &[]),
        ("provider-kiro", "1.1.5", "1.1.6", "0.77.0", &[]),
        ("provider-openai-compatible", "2.10.0", "2.10.1", "0.83.0", &[]),
        ("provider-openai-responses", "1.4.4", "1.4.5", "0.77.0", &[]),
        ("provider-vertex", "1.0.4", "1.0.5", "0.77.0", &[]),
        ("speech-azure", "1.0.5", "1.0.6", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-elevenlabs", "1.0.5", "1.0.6", "0.81.0", &[("media", 3), ("speech", 1)]),
        ("speech-groq", "1.0.5", "1.0.6", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-mimo", "1.0.5", "1.0.6", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-minimax", "1.0.5", "1.0.6", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-openai-compatible", "1.1.3", "1.1.4", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-qwen", "1.0.5", "1.0.6", "0.87.0", &[("media", 1), ("speech", 1)]),
        ("speech-vertex", "1.1.4", "1.1.5", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-xai", "1.0.5", "1.0.6", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("task-bailian-v2", "0.31.28", "0.31.29", "0.81.0", &[("task", 7)]),
        ("task-byteplus-v2", "0.36.28", "0.36.29", "0.81.0", &[("task", 7)]),
        ("task-gemini-omni-v2", "0.1.8", "0.2.0", "0.81.0", &[("media", 1), ("task", 8)]),
        ("task-gmi-image-v2", "0.35.28", "0.35.29", "0.81.0", &[("task", 7)]),
        ("task-kling", "1.0.31", "1.0.32", "0.81.0", &[("task", 7)]),
        ("task-kling-v2", "0.32.29", "0.32.30", "0.81.0", &[("task", 7)]),
        ("task-minimax-v2", "0.33.6", "0.33.7", "0.81.0", &[("task", 7)]),
        ("task-veo-v2", "0.36.4", "0.37.0", "0.81.0", &[("task", 9)]),
        ("task-wan-image-v2", "0.35.28", "0.35.29", "0.81.0", &[("task", 7)]),
        ("task-xai-v2", "0.35.28", "0.35.29", "0.81.0", &[("task", 7)]),
    ];
    let shipped: BTreeSet<&str> = rows.iter().map(|row| row.0).collect();
    assert_eq!(
        shipped,
        BTreeSet::from(OFFICIAL_COMPONENTS),
        "every official package takes the round"
    );
    for (name, published, now, runtime, contracts) in rows {
        let manifest: ComponentManifestV1 = serde_json::from_str(
            &std::fs::read_to_string(
                repo_root().join("components").join(name).join("manifest.json"),
            )
            .unwrap(),
        )
        .unwrap();
        assert_ne!(manifest.version, published, "{name} reused its identity published with 0.70.0");
        assert_ne!(manifest.version, now, "{name} reused its identity published with 0.71.0");
        assert_eq!(
            manifest.compatibility.south_runtime, runtime,
            "{name}: the round moves no runtime"
        );
        let contracts: std::collections::BTreeMap<String, u32> =
            contracts.iter().map(|(world, version)| ((*world).to_owned(), *version)).collect();
        assert_eq!(manifest.compatibility.contracts, contracts, "{name}");
    }
}

/// The explicit cache reads (design record `2026-10-17-explicit-cache-reads.md`, lv 2026-10-17)
/// change `south-component-conformance` (0.70.0 → 0.71.0) after release 0.71.0, which every guest
/// links, so every `component.wasm` changes: each identity published with 0.71.0 retires. Only
/// `provider-openai-compatible` changes behaviour (it reports Bailian's explicit-cache reads as the
/// IR's `explicit_cache_read_tokens`, a new reported bucket), a minor (2.10.1 → 2.11.0); every
/// other package takes a patch. No package moves its `south_runtime` or its `contracts`.
#[test]
fn explicit_cache_reads_retires_every_published_071_package_identity() {
    let rows: [RetiredIdentity<'_>; 41] = [
        ("embeddings-gemini", "1.1.20", "1.1.21", "0.77.0", &[("embeddings", 2)]),
        ("embeddings-openai-compatible", "1.0.23", "1.0.24", "0.77.0", &[("embeddings", 1)]),
        ("embeddings-vertex", "1.0.22", "1.0.23", "0.77.0", &[("embeddings", 1)]),
        ("image-azure", "1.0.19", "1.0.20", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-gemini", "1.0.13", "1.0.14", "0.81.0", &[("image", 1), ("media", 2)]),
        ("image-ideogram", "1.0.11", "1.0.12", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-minimax", "1.0.14", "1.0.15", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-openai-compatible", "1.0.1", "1.0.2", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-qwen", "1.0.14", "1.0.15", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-reve", "1.0.5", "1.0.6", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-stability", "1.0.12", "1.0.13", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-vertex", "1.0.8", "1.0.9", "0.81.0", &[("image", 1), ("media", 2)]),
        ("image-xai", "1.0.5", "1.0.6", "0.81.0", &[("image", 1), ("media", 1)]),
        ("provider-anthropic", "1.2.5", "1.2.6", "0.77.0", &[]),
        ("provider-anthropic-bedrock-invoke", "1.1.15", "1.1.16", "0.77.0", &[]),
        ("provider-bedrock-converse", "1.1.15", "1.1.16", "0.77.0", &[]),
        ("provider-bedrock-converse-bearer", "1.1.15", "1.1.16", "0.77.0", &[]),
        ("provider-gemini", "1.3.15", "1.3.16", "0.77.0", &[]),
        ("provider-kiro", "1.1.6", "1.1.7", "0.77.0", &[]),
        ("provider-openai-compatible", "2.10.1", "2.11.0", "0.83.0", &[]),
        ("provider-openai-responses", "1.4.5", "1.4.6", "0.77.0", &[]),
        ("provider-vertex", "1.0.5", "1.0.6", "0.77.0", &[]),
        ("speech-azure", "1.0.6", "1.0.7", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-elevenlabs", "1.0.6", "1.0.7", "0.81.0", &[("media", 3), ("speech", 1)]),
        ("speech-groq", "1.0.6", "1.0.7", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-mimo", "1.0.6", "1.0.7", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-minimax", "1.0.6", "1.0.7", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-openai-compatible", "1.1.4", "1.1.5", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-qwen", "1.0.6", "1.0.7", "0.87.0", &[("media", 1), ("speech", 1)]),
        ("speech-vertex", "1.1.5", "1.1.6", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-xai", "1.0.6", "1.0.7", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("task-bailian-v2", "0.31.29", "0.31.30", "0.81.0", &[("task", 7)]),
        ("task-byteplus-v2", "0.36.29", "0.36.30", "0.81.0", &[("task", 7)]),
        ("task-gemini-omni-v2", "0.2.0", "0.2.1", "0.81.0", &[("media", 1), ("task", 8)]),
        ("task-gmi-image-v2", "0.35.29", "0.35.30", "0.81.0", &[("task", 7)]),
        ("task-kling", "1.0.32", "1.0.33", "0.81.0", &[("task", 7)]),
        ("task-kling-v2", "0.32.30", "0.32.31", "0.81.0", &[("task", 7)]),
        ("task-minimax-v2", "0.33.7", "0.33.8", "0.81.0", &[("task", 7)]),
        ("task-veo-v2", "0.37.0", "0.37.1", "0.81.0", &[("task", 9)]),
        ("task-wan-image-v2", "0.35.29", "0.35.30", "0.81.0", &[("task", 7)]),
        ("task-xai-v2", "0.35.29", "0.35.30", "0.81.0", &[("task", 7)]),
    ];
    let shipped: BTreeSet<&str> = rows.iter().map(|row| row.0).collect();
    assert_eq!(
        shipped,
        BTreeSet::from(OFFICIAL_COMPONENTS),
        "every official package takes the round"
    );
    for (name, published, now, runtime, contracts) in rows {
        let manifest: ComponentManifestV1 = serde_json::from_str(
            &std::fs::read_to_string(
                repo_root().join("components").join(name).join("manifest.json"),
            )
            .unwrap(),
        )
        .unwrap();
        assert_ne!(manifest.version, published, "{name} reused its identity published with 0.71.0");
        assert_ne!(manifest.version, now, "{name} reused its identity published with 0.72.0");
        assert_eq!(
            manifest.compatibility.south_runtime, runtime,
            "{name}: the round moves no runtime"
        );
        let contracts: std::collections::BTreeMap<String, u32> =
            contracts.iter().map(|(world, version)| ((*world).to_owned(), *version)).collect();
        assert_eq!(manifest.compatibility.contracts, contracts, "{name}");
    }
}

/// The Messages pass-through record (`2026-10-17-messages-passthrough-and-count-tokens.md`) changes
/// `south-provider-api` (0.60.0 → 0.61.0) and `south-component-conformance` (0.71.0 → 0.72.0) after
/// release 0.72.0, which every guest links, so every `component.wasm` changes: each identity
/// published with 0.72.0 retires. Three packages change what they declare and take a minor:
/// `provider-anthropic` (1.2.6 → 1.3.0: `messages` pass-through both ways, `forwarded_client_headers`
/// and `count_tokens` for `anthropic`), `provider-gemini` (1.3.16 → 1.4.0) and `provider-vertex`
/// (1.0.6 → 1.1.0), both `count_tokens`. No package moves its `south_runtime` or its `contracts` in
/// this change: the three raise theirs to 0.73.0 in the release that ships the declarations (record
/// §8.1), as D7's packages did in 0.60.0.
#[test]
fn messages_passthrough_retires_every_published_072_package_identity() {
    let rows: [RetiredIdentity<'_>; 41] = [
        ("embeddings-gemini", "1.1.21", "1.1.22", "0.77.0", &[("embeddings", 2)]),
        ("embeddings-openai-compatible", "1.0.24", "1.0.25", "0.77.0", &[("embeddings", 1)]),
        ("embeddings-vertex", "1.0.23", "1.0.24", "0.77.0", &[("embeddings", 1)]),
        ("image-azure", "1.0.20", "1.0.21", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-gemini", "1.0.14", "1.0.15", "0.81.0", &[("image", 1), ("media", 2)]),
        ("image-ideogram", "1.0.12", "1.0.13", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-minimax", "1.0.15", "1.0.16", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-openai-compatible", "1.0.2", "1.0.3", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-qwen", "1.0.15", "1.0.16", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-reve", "1.0.6", "1.0.7", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-stability", "1.0.13", "1.0.14", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-vertex", "1.0.9", "1.0.10", "0.81.0", &[("image", 1), ("media", 2)]),
        ("image-xai", "1.0.6", "1.0.7", "0.81.0", &[("image", 1), ("media", 1)]),
        ("provider-anthropic-bedrock-invoke", "1.1.16", "1.1.17", "0.77.0", &[]),
        ("provider-anthropic", "1.2.6", "1.3.0", "0.77.0", &[]),
        ("provider-bedrock-converse-bearer", "1.1.16", "1.1.17", "0.77.0", &[]),
        ("provider-bedrock-converse", "1.1.16", "1.1.17", "0.77.0", &[]),
        ("provider-gemini", "1.3.16", "1.4.0", "0.77.0", &[]),
        ("provider-kiro", "1.1.7", "1.1.8", "0.77.0", &[]),
        ("provider-openai-compatible", "2.11.0", "2.11.1", "0.83.0", &[]),
        ("provider-openai-responses", "1.4.6", "1.4.7", "0.77.0", &[]),
        ("provider-vertex", "1.0.6", "1.1.0", "0.77.0", &[]),
        ("speech-azure", "1.0.7", "1.0.8", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-elevenlabs", "1.0.7", "1.0.8", "0.81.0", &[("media", 3), ("speech", 1)]),
        ("speech-groq", "1.0.7", "1.0.8", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-mimo", "1.0.7", "1.0.8", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-minimax", "1.0.7", "1.0.8", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-openai-compatible", "1.1.5", "1.1.6", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-qwen", "1.0.7", "1.0.8", "0.87.0", &[("media", 1), ("speech", 1)]),
        ("speech-vertex", "1.1.6", "1.1.7", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-xai", "1.0.7", "1.0.8", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("task-bailian-v2", "0.31.30", "0.31.31", "0.81.0", &[("task", 7)]),
        ("task-byteplus-v2", "0.36.30", "0.36.31", "0.81.0", &[("task", 7)]),
        ("task-gemini-omni-v2", "0.2.1", "0.2.2", "0.81.0", &[("media", 1), ("task", 8)]),
        ("task-gmi-image-v2", "0.35.30", "0.35.31", "0.81.0", &[("task", 7)]),
        ("task-kling-v2", "0.32.31", "0.32.32", "0.81.0", &[("task", 7)]),
        ("task-kling", "1.0.33", "1.0.34", "0.81.0", &[("task", 7)]),
        ("task-minimax-v2", "0.33.8", "0.33.9", "0.81.0", &[("task", 7)]),
        ("task-veo-v2", "0.37.1", "0.37.2", "0.81.0", &[("task", 9)]),
        ("task-wan-image-v2", "0.35.30", "0.35.31", "0.81.0", &[("task", 7)]),
        ("task-xai-v2", "0.35.30", "0.35.31", "0.81.0", &[("task", 7)]),
    ];
    let shipped: BTreeSet<&str> = rows.iter().map(|row| row.0).collect();
    assert_eq!(
        shipped,
        BTreeSet::from(OFFICIAL_COMPONENTS),
        "every official package takes the round"
    );
    for (name, published, now, runtime, contracts) in rows {
        let manifest: ComponentManifestV1 = serde_json::from_str(
            &std::fs::read_to_string(
                repo_root().join("components").join(name).join("manifest.json"),
            )
            .unwrap(),
        )
        .unwrap();
        assert_ne!(manifest.version, published, "{name} reused its identity published with 0.72.0");
        assert_ne!(manifest.version, now, "{name} reused its identity published with 0.73.1");
        assert_eq!(
            manifest.compatibility.south_runtime, runtime,
            "{name}: the round moves no runtime"
        );
        let contracts: std::collections::BTreeMap<String, u32> =
            contracts.iter().map(|(world, version)| ((*world).to_owned(), *version)).collect();
        assert_eq!(manifest.compatibility.contracts, contracts, "{name}");
    }
}

/// The family model parameters record (`2026-10-18-family-model-parameters.md`) changes
/// `south-provider-api` (0.61.0 → 0.62.0) and `south-component-conformance` (0.72.0 → 0.73.0) after
/// release 0.73.1 (which republished 0.73.0's identities unchanged), which every guest links, so
/// every `component.wasm` changes: each identity published with 0.73.1 retires. Nine packages
/// change what they declare and take a minor: `provider-anthropic` (1.3.0 → 1.4.0:
/// `model_parameters`, `drops_unsigned_thinking`, `anthropic-version` protected on `anthropic`),
/// `provider-anthropic-bedrock-invoke`, `provider-bedrock-converse`,
/// `provider-bedrock-converse-bearer` (1.1.17 → 1.2.0), `provider-kiro` (1.1.8 → 1.2.0, which also
/// refuses a forced tool choice itself), `provider-openai-compatible` (2.11.1 → 2.12.0, likewise),
/// `provider-openai-responses` (1.4.7 → 1.5.0, likewise), `provider-gemini` (1.4.0 → 1.5.0) and
/// `provider-vertex` (1.1.0 → 1.2.0), which declare and refuse a forced tool choice too (lv,
/// 2026-10-18). The section attributes record
/// (`2026-10-18-section-attributes-and-task-values.md`), in the same release, makes
/// `task-gmi-image-v2` 0.35.31 → 0.36.0 (a `credentials` section exporting `organization_id`). No
/// package moves its `south_runtime` or its `contracts` in this change: the ten raise theirs in
/// the release that ships the declarations (records §7 and §6), as the Messages pass-through
/// record's three did in 0.73.0.
#[test]
fn family_model_parameters_retires_every_published_0731_package_identity() {
    let rows: [RetiredIdentity<'_>; 41] = [
        ("embeddings-gemini", "1.1.22", "1.1.23", "0.77.0", &[("embeddings", 2)]),
        ("embeddings-openai-compatible", "1.0.25", "1.0.26", "0.77.0", &[("embeddings", 1)]),
        ("embeddings-vertex", "1.0.24", "1.0.25", "0.77.0", &[("embeddings", 1)]),
        ("image-azure", "1.0.21", "1.0.22", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-gemini", "1.0.15", "1.0.16", "0.81.0", &[("image", 1), ("media", 2)]),
        ("image-ideogram", "1.0.13", "1.0.14", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-minimax", "1.0.16", "1.0.17", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-openai-compatible", "1.0.3", "1.0.4", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-qwen", "1.0.16", "1.0.17", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-reve", "1.0.7", "1.0.8", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-stability", "1.0.14", "1.0.15", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-vertex", "1.0.10", "1.0.11", "0.81.0", &[("image", 1), ("media", 2)]),
        ("image-xai", "1.0.7", "1.0.8", "0.81.0", &[("image", 1), ("media", 1)]),
        ("provider-anthropic-bedrock-invoke", "1.1.17", "1.2.0", "0.77.0", &[]),
        ("provider-anthropic", "1.3.0", "1.4.0", "0.77.0", &[]),
        ("provider-bedrock-converse-bearer", "1.1.17", "1.2.0", "0.77.0", &[]),
        ("provider-bedrock-converse", "1.1.17", "1.2.0", "0.77.0", &[]),
        ("provider-gemini", "1.4.0", "1.5.0", "0.77.0", &[]),
        ("provider-kiro", "1.1.8", "1.2.0", "0.77.0", &[]),
        ("provider-openai-compatible", "2.11.1", "2.12.0", "0.83.0", &[]),
        ("provider-openai-responses", "1.4.7", "1.5.0", "0.77.0", &[]),
        ("provider-vertex", "1.1.0", "1.2.0", "0.77.0", &[]),
        ("speech-azure", "1.0.8", "1.0.9", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-elevenlabs", "1.0.8", "1.0.9", "0.81.0", &[("media", 3), ("speech", 1)]),
        ("speech-groq", "1.0.8", "1.0.9", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-mimo", "1.0.8", "1.0.9", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-minimax", "1.0.8", "1.0.9", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-openai-compatible", "1.1.6", "1.1.7", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-qwen", "1.0.8", "1.0.9", "0.87.0", &[("media", 1), ("speech", 1)]),
        ("speech-vertex", "1.1.7", "1.1.8", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-xai", "1.0.8", "1.0.9", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("task-bailian-v2", "0.31.31", "0.31.32", "0.81.0", &[("task", 7)]),
        ("task-byteplus-v2", "0.36.31", "0.36.32", "0.81.0", &[("task", 7)]),
        ("task-gemini-omni-v2", "0.2.2", "0.2.3", "0.81.0", &[("media", 1), ("task", 8)]),
        ("task-gmi-image-v2", "0.35.31", "0.36.0", "0.81.0", &[("task", 7)]),
        ("task-kling-v2", "0.32.32", "0.32.33", "0.81.0", &[("task", 7)]),
        ("task-kling", "1.0.34", "1.0.35", "0.81.0", &[("task", 7)]),
        ("task-minimax-v2", "0.33.9", "0.33.10", "0.81.0", &[("task", 7)]),
        ("task-veo-v2", "0.37.2", "0.37.3", "0.81.0", &[("task", 9)]),
        ("task-wan-image-v2", "0.35.31", "0.35.32", "0.81.0", &[("task", 7)]),
        ("task-xai-v2", "0.35.31", "0.35.32", "0.81.0", &[("task", 7)]),
    ];
    let shipped: BTreeSet<&str> = rows.iter().map(|row| row.0).collect();
    assert_eq!(
        shipped,
        BTreeSet::from(OFFICIAL_COMPONENTS),
        "every official package takes the round"
    );
    for (name, published, now, runtime, contracts) in rows {
        let manifest: ComponentManifestV1 = serde_json::from_str(
            &std::fs::read_to_string(
                repo_root().join("components").join(name).join("manifest.json"),
            )
            .unwrap(),
        )
        .unwrap();
        assert_ne!(manifest.version, published, "{name} reused its identity published with 0.73.1");
        assert_ne!(manifest.version, now, "{name} reused its identity published with 0.74.0");
        assert_eq!(
            manifest.compatibility.south_runtime, runtime,
            "{name}: the round moves no runtime"
        );
        let contracts: std::collections::BTreeMap<String, u32> =
            contracts.iter().map(|(world, version)| ((*world).to_owned(), *version)).collect();
        assert_eq!(manifest.compatibility.contracts, contracts, "{name}");
    }
}

/// The Kiro image input record (`2026-10-19-kiro-image-input.md`) changes
/// `south-component-conformance` (0.73.0 → 0.74.0) after release 0.74.0, which every guest links, so
/// every `component.wasm` changes: each identity published with 0.74.0 retires. `provider-kiro`
/// changes what it sends and takes a minor (1.2.0 → 1.3.0: images in user turns); every other
/// package takes the Q47 patch. No package moves its `south_runtime` or its `contracts`: the new
/// behaviour needs nothing a 0.74.0 runtime lacks.
#[test]
fn kiro_images_retires_every_published_074_package_identity() {
    let rows: [RetiredIdentity<'_>; 41] = [
        ("embeddings-gemini", "1.1.23", "1.1.24", "0.77.0", &[("embeddings", 2)]),
        ("embeddings-openai-compatible", "1.0.26", "1.0.27", "0.77.0", &[("embeddings", 1)]),
        ("embeddings-vertex", "1.0.25", "1.0.26", "0.77.0", &[("embeddings", 1)]),
        ("image-azure", "1.0.22", "1.0.23", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-gemini", "1.0.16", "1.0.17", "0.81.0", &[("image", 1), ("media", 2)]),
        ("image-ideogram", "1.0.14", "1.0.15", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-minimax", "1.0.17", "1.0.18", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-openai-compatible", "1.0.4", "1.0.5", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-qwen", "1.0.17", "1.0.18", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-reve", "1.0.8", "1.0.9", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-stability", "1.0.15", "1.0.16", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-vertex", "1.0.11", "1.0.12", "0.81.0", &[("image", 1), ("media", 2)]),
        ("image-xai", "1.0.8", "1.0.9", "0.81.0", &[("image", 1), ("media", 1)]),
        ("provider-anthropic-bedrock-invoke", "1.2.0", "1.2.1", "0.77.0", &[]),
        ("provider-anthropic", "1.4.0", "1.4.1", "0.77.0", &[]),
        ("provider-bedrock-converse-bearer", "1.2.0", "1.2.1", "0.77.0", &[]),
        ("provider-bedrock-converse", "1.2.0", "1.2.1", "0.77.0", &[]),
        ("provider-gemini", "1.5.0", "1.5.1", "0.77.0", &[]),
        ("provider-kiro", "1.2.0", "1.3.0", "0.77.0", &[]),
        ("provider-openai-compatible", "2.12.0", "2.12.1", "0.83.0", &[]),
        ("provider-openai-responses", "1.5.0", "1.5.1", "0.77.0", &[]),
        ("provider-vertex", "1.2.0", "1.2.1", "0.77.0", &[]),
        ("speech-azure", "1.0.9", "1.0.10", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-elevenlabs", "1.0.9", "1.0.10", "0.81.0", &[("media", 3), ("speech", 1)]),
        ("speech-groq", "1.0.9", "1.0.10", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-mimo", "1.0.9", "1.0.10", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-minimax", "1.0.9", "1.0.10", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-openai-compatible", "1.1.7", "1.1.8", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-qwen", "1.0.9", "1.0.10", "0.87.0", &[("media", 1), ("speech", 1)]),
        ("speech-vertex", "1.1.8", "1.1.9", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-xai", "1.0.9", "1.0.10", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("task-bailian-v2", "0.31.32", "0.31.33", "0.81.0", &[("task", 7)]),
        ("task-byteplus-v2", "0.36.32", "0.36.33", "0.81.0", &[("task", 7)]),
        ("task-gemini-omni-v2", "0.2.3", "0.2.4", "0.81.0", &[("media", 1), ("task", 8)]),
        ("task-gmi-image-v2", "0.36.0", "0.36.1", "0.81.0", &[("task", 7)]),
        ("task-kling-v2", "0.32.33", "0.32.34", "0.81.0", &[("task", 7)]),
        ("task-kling", "1.0.35", "1.0.36", "0.81.0", &[("task", 7)]),
        ("task-minimax-v2", "0.33.10", "0.33.11", "0.81.0", &[("task", 7)]),
        ("task-veo-v2", "0.37.3", "0.37.4", "0.81.0", &[("task", 9)]),
        ("task-wan-image-v2", "0.35.32", "0.35.33", "0.81.0", &[("task", 7)]),
        ("task-xai-v2", "0.35.32", "0.35.33", "0.81.0", &[("task", 7)]),
    ];
    let shipped: BTreeSet<&str> = rows.iter().map(|row| row.0).collect();
    assert_eq!(
        shipped,
        BTreeSet::from(OFFICIAL_COMPONENTS),
        "every official package takes the round"
    );
    for (name, published, now, runtime, contracts) in rows {
        let manifest: ComponentManifestV1 = serde_json::from_str(
            &std::fs::read_to_string(
                repo_root().join("components").join(name).join("manifest.json"),
            )
            .unwrap(),
        )
        .unwrap();
        assert_ne!(manifest.version, published, "{name} reused its identity published with 0.74.0");
        assert_ne!(manifest.version, now, "{name} reused its identity published with 0.75.0");
        assert_eq!(
            manifest.compatibility.south_runtime, runtime,
            "{name}: the round moves no runtime"
        );
        let contracts: std::collections::BTreeMap<String, u32> =
            contracts.iter().map(|(world, version)| ((*world).to_owned(), *version)).collect();
        assert_eq!(manifest.compatibility.contracts, contracts, "{name}");
    }
}

/// The Bailian records — the thinking cap (`2026-10-21-bailian-thinking-cap.md`), Wan media
/// (`2026-10-21-bailian-wan-media.md`) and Qwen-ASR (`2026-10-21-speech-qwen-asr.md`) — change
/// `south-provider-api` (0.62.0 → 0.63.0: `RequestFactsV1` gains `reasoning_cap` and `cap_overhead`)
/// and `south-component-conformance` (0.74.0 → 0.75.0) after release 0.75.0. Every guest links the
/// latter, so every `component.wasm` changes: each identity published with 0.75.0 retires.
/// `provider-openai-compatible` (2.12.1 → 2.13.0: the `bailian-openai-compatible` family),
/// `speech-qwen` (1.0.10 → 1.1.0: `transcribe`) and `task-bailian-v2` (0.31.33 → 0.32.0: Wan
/// `input.media[]`) take a minor; every other package takes the Q47 patch. No package moves its
/// `contracts`. Release 0.76.0 raises `provider-openai-compatible`'s runtime from 0.74.0 to 0.76.0,
/// the first that parses `reasoning_cap` (thinking cap record §7); every other runtime stays.
#[test]
fn bailian_retires_every_published_075_package_identity() {
    let rows: [RetiredIdentity<'_>; 41] = [
        ("embeddings-gemini", "1.1.24", "1.1.25", "0.77.0", &[("embeddings", 2)]),
        ("embeddings-openai-compatible", "1.0.27", "1.0.28", "0.77.0", &[("embeddings", 1)]),
        ("embeddings-vertex", "1.0.26", "1.0.27", "0.77.0", &[("embeddings", 1)]),
        ("image-azure", "1.0.23", "1.0.24", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-gemini", "1.0.17", "1.0.18", "0.81.0", &[("image", 1), ("media", 2)]),
        ("image-ideogram", "1.0.15", "1.0.16", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-minimax", "1.0.18", "1.0.19", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-openai-compatible", "1.0.5", "1.0.6", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-qwen", "1.0.18", "1.0.19", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-reve", "1.0.9", "1.0.10", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-stability", "1.0.16", "1.0.17", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-vertex", "1.0.12", "1.0.13", "0.81.0", &[("image", 1), ("media", 2)]),
        ("image-xai", "1.0.9", "1.0.10", "0.81.0", &[("image", 1), ("media", 1)]),
        ("provider-anthropic-bedrock-invoke", "1.2.1", "1.2.2", "0.77.0", &[]),
        ("provider-anthropic", "1.4.1", "1.4.2", "0.77.0", &[]),
        ("provider-bedrock-converse-bearer", "1.2.1", "1.2.2", "0.77.0", &[]),
        ("provider-bedrock-converse", "1.2.1", "1.2.2", "0.77.0", &[]),
        ("provider-gemini", "1.5.1", "1.5.2", "0.77.0", &[]),
        ("provider-kiro", "1.3.0", "1.3.1", "0.77.0", &[]),
        ("provider-openai-compatible", "2.12.1", "2.13.0", "0.83.0", &[]),
        ("provider-openai-responses", "1.5.1", "1.5.2", "0.77.0", &[]),
        ("provider-vertex", "1.2.1", "1.2.2", "0.77.0", &[]),
        ("speech-azure", "1.0.10", "1.0.11", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-elevenlabs", "1.0.10", "1.0.11", "0.81.0", &[("media", 3), ("speech", 1)]),
        ("speech-groq", "1.0.10", "1.0.11", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-mimo", "1.0.10", "1.0.11", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-minimax", "1.0.10", "1.0.11", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-openai-compatible", "1.1.8", "1.1.9", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-qwen", "1.0.10", "1.1.0", "0.87.0", &[("media", 1), ("speech", 1)]),
        ("speech-vertex", "1.1.9", "1.1.10", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-xai", "1.0.10", "1.0.11", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("task-bailian-v2", "0.31.33", "0.32.0", "0.81.0", &[("task", 7)]),
        ("task-byteplus-v2", "0.36.33", "0.36.34", "0.81.0", &[("task", 7)]),
        ("task-gemini-omni-v2", "0.2.4", "0.2.5", "0.81.0", &[("media", 1), ("task", 8)]),
        ("task-gmi-image-v2", "0.36.1", "0.36.2", "0.81.0", &[("task", 7)]),
        ("task-kling-v2", "0.32.34", "0.32.35", "0.81.0", &[("task", 7)]),
        ("task-kling", "1.0.36", "1.0.37", "0.81.0", &[("task", 7)]),
        ("task-minimax-v2", "0.33.11", "0.33.12", "0.81.0", &[("task", 7)]),
        ("task-veo-v2", "0.37.4", "0.37.5", "0.81.0", &[("task", 9)]),
        ("task-wan-image-v2", "0.35.33", "0.35.34", "0.81.0", &[("task", 7)]),
        ("task-xai-v2", "0.35.33", "0.35.34", "0.81.0", &[("task", 7)]),
    ];
    let shipped: BTreeSet<&str> = rows.iter().map(|row| row.0).collect();
    assert_eq!(
        shipped,
        BTreeSet::from(OFFICIAL_COMPONENTS),
        "every official package takes the round"
    );
    for (name, published, now, runtime, contracts) in rows {
        let manifest: ComponentManifestV1 = serde_json::from_str(
            &std::fs::read_to_string(
                repo_root().join("components").join(name).join("manifest.json"),
            )
            .unwrap(),
        )
        .unwrap();
        assert_ne!(manifest.version, published, "{name} reused its identity published with 0.75.0");
        assert_ne!(manifest.version, now, "{name} reused its identity published with 0.76.0");
        assert_eq!(
            manifest.compatibility.south_runtime, runtime,
            "{name}: the round moves no runtime"
        );
        let contracts: std::collections::BTreeMap<String, u32> =
            contracts.iter().map(|(world, version)| ((*world).to_owned(), *version)).collect();
        assert_eq!(manifest.compatibility.contracts, contracts, "{name}");
    }
}

/// The Gemini 3 tool-call signatures record (`2026-10-26-gemini-tool-call-signatures.md`) re-pins
/// the kernel to mirror `v0.6.0` (protocol 0.7.0, `canonical_ir` 5, `stream` 3: `ToolCall` and
/// `ToolCallDelta` carry a per-call signature) and changes `south-component-conformance` (0.75.0 →
/// 0.76.0: `gemini_text.rs` carries the signature and merges parallel tool results). The kernel
/// tuple is package content and every guest links the conformance crate, so every `component.wasm`
/// changes: each identity published with 0.76.0 retires. `provider-gemini` (1.5.2 → 1.6.0) and
/// `provider-vertex` (1.2.2 → 1.3.0) change behaviour and take a minor; every other package takes the
/// Q47 patch. No package moves its `contracts`; the release that ships this record raises every
/// runtime to the first that records `canonical_ir` 5 (record §5).
#[test]
fn gemini_signatures_retires_every_published_076_package_identity() {
    let rows: [RetiredIdentity<'_>; 41] = [
        ("embeddings-gemini", "1.1.25", "1.1.26", "0.77.0", &[("embeddings", 2)]),
        ("embeddings-openai-compatible", "1.0.28", "1.0.29", "0.77.0", &[("embeddings", 1)]),
        ("embeddings-vertex", "1.0.27", "1.0.28", "0.77.0", &[("embeddings", 1)]),
        ("image-azure", "1.0.24", "1.0.25", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-gemini", "1.0.18", "1.0.19", "0.81.0", &[("image", 1), ("media", 2)]),
        ("image-ideogram", "1.0.16", "1.0.17", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-minimax", "1.0.19", "1.0.20", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-openai-compatible", "1.0.6", "1.0.7", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-qwen", "1.0.19", "1.0.20", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-reve", "1.0.10", "1.0.11", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-stability", "1.0.17", "1.0.18", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-vertex", "1.0.13", "1.0.14", "0.81.0", &[("image", 1), ("media", 2)]),
        ("image-xai", "1.0.10", "1.0.11", "0.81.0", &[("image", 1), ("media", 1)]),
        ("provider-anthropic-bedrock-invoke", "1.2.2", "1.2.3", "0.77.0", &[]),
        ("provider-anthropic", "1.4.2", "1.4.3", "0.77.0", &[]),
        ("provider-bedrock-converse-bearer", "1.2.2", "1.2.3", "0.77.0", &[]),
        ("provider-bedrock-converse", "1.2.2", "1.2.3", "0.77.0", &[]),
        ("provider-gemini", "1.5.2", "1.6.0", "0.77.0", &[]),
        ("provider-kiro", "1.3.1", "1.3.2", "0.77.0", &[]),
        ("provider-openai-compatible", "2.13.0", "2.13.1", "0.83.0", &[]),
        ("provider-openai-responses", "1.5.2", "1.5.3", "0.77.0", &[]),
        ("provider-vertex", "1.2.2", "1.3.0", "0.77.0", &[]),
        ("speech-azure", "1.0.11", "1.0.12", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-elevenlabs", "1.0.11", "1.0.12", "0.81.0", &[("media", 3), ("speech", 1)]),
        ("speech-groq", "1.0.11", "1.0.12", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-mimo", "1.0.11", "1.0.12", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-minimax", "1.0.11", "1.0.12", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-openai-compatible", "1.1.9", "1.1.10", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-qwen", "1.1.0", "1.1.1", "0.87.0", &[("media", 1), ("speech", 1)]),
        ("speech-vertex", "1.1.10", "1.1.11", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-xai", "1.0.11", "1.0.12", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("task-bailian-v2", "0.32.0", "0.32.1", "0.81.0", &[("task", 7)]),
        ("task-byteplus-v2", "0.36.34", "0.36.35", "0.81.0", &[("task", 7)]),
        ("task-gemini-omni-v2", "0.2.5", "0.2.6", "0.81.0", &[("media", 1), ("task", 8)]),
        ("task-gmi-image-v2", "0.36.2", "0.36.3", "0.81.0", &[("task", 7)]),
        ("task-kling-v2", "0.32.35", "0.32.36", "0.81.0", &[("task", 7)]),
        ("task-kling", "1.0.37", "1.0.38", "0.81.0", &[("task", 7)]),
        ("task-minimax-v2", "0.33.12", "0.33.13", "0.81.0", &[("task", 7)]),
        ("task-veo-v2", "0.37.5", "0.37.6", "0.81.0", &[("task", 9)]),
        ("task-wan-image-v2", "0.35.34", "0.35.35", "0.81.0", &[("task", 7)]),
        ("task-xai-v2", "0.35.34", "0.35.35", "0.81.0", &[("task", 7)]),
    ];
    let shipped: BTreeSet<&str> = rows.iter().map(|row| row.0).collect();
    assert_eq!(
        shipped,
        BTreeSet::from(OFFICIAL_COMPONENTS),
        "every official package takes the round"
    );
    for (name, published, now, runtime, contracts) in rows {
        let manifest: ComponentManifestV1 = serde_json::from_str(
            &std::fs::read_to_string(
                repo_root().join("components").join(name).join("manifest.json"),
            )
            .unwrap(),
        )
        .unwrap();
        assert_ne!(manifest.version, published, "{name} reused its identity published with 0.76.0");
        assert_ne!(manifest.version, now, "{name} reused its identity published with 0.77.0");
        assert_eq!(
            manifest.compatibility.south_runtime, runtime,
            "{name}: the round moves no runtime"
        );
        let contracts: std::collections::BTreeMap<String, u32> =
            contracts.iter().map(|(world, version)| ((*world).to_owned(), *version)).collect();
        assert_eq!(manifest.compatibility.contracts, contracts, "{name}");
        assert_eq!(
            manifest.compatibility.ir_schema_id, "token-station-protocol@0.7.0/v0.6.0",
            "{name}"
        );
        assert_eq!(manifest.compatibility.kernel_version, "0.6.0", "{name}");
        assert_eq!(
            manifest.compatibility.kernel_revision, "a04925518b95c6557374252db7fbe7f026688bde",
            "{name}: the upstream kernel-v0.7.0 commit the mirror records"
        );
        assert_eq!(
            manifest.compatibility.kernel_contracts.get("canonical_ir"),
            Some(&5),
            "{name}: built against protocol 0.7.0"
        );
        assert_eq!(manifest.compatibility.kernel_contracts.get("stream"), Some(&3), "{name}");
    }
}

/// The Gemini placeholder signature record (`2026-10-27-gemini-placeholder-signature.md`) makes
/// `gemini_text.rs` write Google's placeholder on the first call of a replayed turn that has no
/// signature, and moves `south-component-conformance` 0.76.0 → 0.76.1. Every guest links that crate,
/// so every `component.wasm` changes: each identity published with 0.77.0 retires.
/// `provider-gemini` (1.6.0 → 1.7.0) and `provider-vertex` (1.3.0 → 1.4.0) change behaviour and take
/// a minor; every other package takes the Q47 patch. The round moves no runtime, no contract and no
/// kernel tuple (record §6).
#[test]
fn gemini_placeholder_retires_every_published_077_package_identity() {
    let rows: [RetiredIdentity<'_>; 41] = [
        ("embeddings-gemini", "1.1.26", "1.1.27", "0.77.0", &[("embeddings", 2)]),
        ("embeddings-openai-compatible", "1.0.29", "1.0.30", "0.77.0", &[("embeddings", 1)]),
        ("embeddings-vertex", "1.0.28", "1.0.29", "0.77.0", &[("embeddings", 1)]),
        ("image-azure", "1.0.25", "1.0.26", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-gemini", "1.0.19", "1.0.20", "0.81.0", &[("image", 1), ("media", 2)]),
        ("image-ideogram", "1.0.17", "1.0.18", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-minimax", "1.0.20", "1.0.21", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-openai-compatible", "1.0.7", "1.0.8", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-qwen", "1.0.20", "1.0.21", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-reve", "1.0.11", "1.0.12", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-stability", "1.0.18", "1.0.19", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-vertex", "1.0.14", "1.0.15", "0.81.0", &[("image", 1), ("media", 2)]),
        ("image-xai", "1.0.11", "1.0.12", "0.81.0", &[("image", 1), ("media", 1)]),
        ("provider-anthropic-bedrock-invoke", "1.2.3", "1.2.4", "0.77.0", &[]),
        ("provider-anthropic", "1.4.3", "1.4.4", "0.77.0", &[]),
        ("provider-bedrock-converse-bearer", "1.2.3", "1.2.4", "0.77.0", &[]),
        ("provider-bedrock-converse", "1.2.3", "1.2.4", "0.77.0", &[]),
        ("provider-gemini", "1.6.0", "1.7.0", "0.77.0", &[]),
        ("provider-kiro", "1.3.2", "1.3.3", "0.77.0", &[]),
        ("provider-openai-compatible", "2.13.1", "2.13.2", "0.83.0", &[]),
        ("provider-openai-responses", "1.5.3", "1.5.4", "0.77.0", &[]),
        ("provider-vertex", "1.3.0", "1.4.0", "0.77.0", &[]),
        ("speech-azure", "1.0.12", "1.0.13", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-elevenlabs", "1.0.12", "1.0.13", "0.81.0", &[("media", 3), ("speech", 1)]),
        ("speech-groq", "1.0.12", "1.0.13", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-mimo", "1.0.12", "1.0.13", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-minimax", "1.0.12", "1.0.13", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-openai-compatible", "1.1.10", "1.1.11", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-qwen", "1.1.1", "1.1.2", "0.87.0", &[("media", 1), ("speech", 1)]),
        ("speech-vertex", "1.1.11", "1.1.12", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-xai", "1.0.12", "1.0.13", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("task-bailian-v2", "0.32.1", "0.32.2", "0.81.0", &[("task", 7)]),
        ("task-byteplus-v2", "0.36.35", "0.36.36", "0.81.0", &[("task", 7)]),
        ("task-gemini-omni-v2", "0.2.6", "0.2.7", "0.81.0", &[("media", 1), ("task", 8)]),
        ("task-gmi-image-v2", "0.36.3", "0.36.4", "0.81.0", &[("task", 7)]),
        ("task-kling-v2", "0.32.36", "0.32.37", "0.81.0", &[("task", 7)]),
        ("task-kling", "1.0.38", "1.0.39", "0.81.0", &[("task", 7)]),
        ("task-minimax-v2", "0.33.13", "0.33.14", "0.81.0", &[("task", 7)]),
        ("task-veo-v2", "0.37.6", "0.37.7", "0.81.0", &[("task", 9)]),
        ("task-wan-image-v2", "0.35.35", "0.35.36", "0.81.0", &[("task", 7)]),
        ("task-xai-v2", "0.35.35", "0.35.36", "0.81.0", &[("task", 7)]),
    ];
    let shipped: BTreeSet<&str> = rows.iter().map(|row| row.0).collect();
    assert_eq!(
        shipped,
        BTreeSet::from(OFFICIAL_COMPONENTS),
        "every official package takes the round"
    );
    for (name, published, now, runtime, contracts) in rows {
        let manifest: ComponentManifestV1 = serde_json::from_str(
            &std::fs::read_to_string(
                repo_root().join("components").join(name).join("manifest.json"),
            )
            .unwrap(),
        )
        .unwrap();
        assert_ne!(manifest.version, published, "{name} reused its identity published with 0.77.0");
        assert_ne!(manifest.version, now, "{name} reused its identity published with 0.78.0");
        assert_eq!(
            manifest.compatibility.south_runtime, runtime,
            "{name}: the round moves no runtime"
        );
        let contracts: std::collections::BTreeMap<String, u32> =
            contracts.iter().map(|(world, version)| ((*world).to_owned(), *version)).collect();
        assert_eq!(manifest.compatibility.contracts, contracts, "{name}");
        assert_eq!(
            manifest.compatibility.ir_schema_id, "token-station-protocol@0.7.0/v0.6.0",
            "{name}"
        );
        assert_eq!(manifest.compatibility.kernel_version, "0.6.0", "{name}");
        assert_eq!(
            manifest.compatibility.kernel_revision, "a04925518b95c6557374252db7fbe7f026688bde",
            "{name}: the upstream kernel-v0.7.0 commit the mirror records"
        );
        assert_eq!(
            manifest.compatibility.kernel_contracts.get("canonical_ir"),
            Some(&5),
            "{name}: built against protocol 0.7.0"
        );
        assert_eq!(manifest.compatibility.kernel_contracts.get("stream"), Some(&3), "{name}");
    }
}

/// The 0.79.0 round (south #297 and #298) changes `reference_qwen_image.rs` (a resolution tier word
/// on every request) and `reference_openai_responses.rs` (a non-empty `stop` is refused), and moves
/// `south-component-conformance` 0.76.1 → 0.77.0. Every guest links that crate, so every
/// `component.wasm` changes: each identity published with 0.78.0 retires. `image-qwen`
/// (1.0.21 → 1.1.0) and `provider-openai-responses` (1.5.4 → 1.6.0) change behaviour and take a
/// minor; every other package takes the Q47 patch. The round moves no runtime, no contract and no
/// kernel tuple.
#[test]
fn qwen_tier_and_responses_stop_retires_every_published_078_package_identity() {
    let rows: [RetiredIdentity<'_>; 41] = [
        ("embeddings-gemini", "1.1.27", "1.1.28", "0.77.0", &[("embeddings", 2)]),
        ("embeddings-openai-compatible", "1.0.30", "1.0.31", "0.77.0", &[("embeddings", 1)]),
        ("embeddings-vertex", "1.0.29", "1.0.30", "0.77.0", &[("embeddings", 1)]),
        ("image-azure", "1.0.26", "1.0.27", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-gemini", "1.0.20", "1.0.21", "0.81.0", &[("image", 1), ("media", 2)]),
        ("image-ideogram", "1.0.18", "1.0.19", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-minimax", "1.0.21", "1.0.22", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-openai-compatible", "1.0.8", "1.0.9", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-qwen", "1.0.21", "1.1.0", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-reve", "1.0.12", "1.0.13", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-stability", "1.0.19", "1.0.20", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-vertex", "1.0.15", "1.0.16", "0.81.0", &[("image", 1), ("media", 2)]),
        ("image-xai", "1.0.12", "1.0.13", "0.81.0", &[("image", 1), ("media", 1)]),
        ("provider-anthropic-bedrock-invoke", "1.2.4", "1.2.5", "0.77.0", &[]),
        ("provider-anthropic", "1.4.4", "1.4.5", "0.77.0", &[]),
        ("provider-bedrock-converse-bearer", "1.2.4", "1.2.5", "0.77.0", &[]),
        ("provider-bedrock-converse", "1.2.4", "1.2.5", "0.77.0", &[]),
        ("provider-gemini", "1.7.0", "1.7.1", "0.77.0", &[]),
        ("provider-kiro", "1.3.3", "1.3.4", "0.77.0", &[]),
        ("provider-openai-compatible", "2.13.2", "2.13.3", "0.83.0", &[]),
        ("provider-openai-responses", "1.5.4", "1.6.0", "0.77.0", &[]),
        ("provider-vertex", "1.4.0", "1.4.1", "0.77.0", &[]),
        ("speech-azure", "1.0.13", "1.0.14", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-elevenlabs", "1.0.13", "1.0.14", "0.81.0", &[("media", 3), ("speech", 1)]),
        ("speech-groq", "1.0.13", "1.0.14", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-mimo", "1.0.13", "1.0.14", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-minimax", "1.0.13", "1.0.14", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-openai-compatible", "1.1.11", "1.1.12", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-qwen", "1.1.2", "1.1.3", "0.87.0", &[("media", 1), ("speech", 1)]),
        ("speech-vertex", "1.1.12", "1.1.13", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-xai", "1.0.13", "1.0.14", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("task-bailian-v2", "0.32.2", "0.32.3", "0.81.0", &[("task", 7)]),
        ("task-byteplus-v2", "0.36.36", "0.36.37", "0.81.0", &[("task", 7)]),
        ("task-gemini-omni-v2", "0.2.7", "0.2.8", "0.81.0", &[("media", 1), ("task", 8)]),
        ("task-gmi-image-v2", "0.36.4", "0.36.5", "0.81.0", &[("task", 7)]),
        ("task-kling-v2", "0.32.37", "0.32.38", "0.81.0", &[("task", 7)]),
        ("task-kling", "1.0.39", "1.0.40", "0.81.0", &[("task", 7)]),
        ("task-minimax-v2", "0.33.14", "0.33.15", "0.81.0", &[("task", 7)]),
        ("task-veo-v2", "0.37.7", "0.37.8", "0.81.0", &[("task", 9)]),
        ("task-wan-image-v2", "0.35.36", "0.35.37", "0.81.0", &[("task", 7)]),
        ("task-xai-v2", "0.35.36", "0.35.37", "0.81.0", &[("task", 7)]),
    ];
    let shipped: BTreeSet<&str> = rows.iter().map(|row| row.0).collect();
    assert_eq!(
        shipped,
        BTreeSet::from(OFFICIAL_COMPONENTS),
        "every official package takes the round"
    );
    for (name, published, now, runtime, contracts) in rows {
        let manifest: ComponentManifestV1 = serde_json::from_str(
            &std::fs::read_to_string(
                repo_root().join("components").join(name).join("manifest.json"),
            )
            .unwrap(),
        )
        .unwrap();
        assert_ne!(manifest.version, published, "{name} reused its identity published with 0.78.0");
        assert_ne!(manifest.version, now, "{name} reused its identity published with 0.79.0");
        assert_eq!(
            manifest.compatibility.south_runtime, runtime,
            "{name}: the round moves no runtime"
        );
        let contracts: std::collections::BTreeMap<String, u32> =
            contracts.iter().map(|(world, version)| ((*world).to_owned(), *version)).collect();
        assert_eq!(manifest.compatibility.contracts, contracts, "{name}");
        assert_eq!(
            manifest.compatibility.ir_schema_id, "token-station-protocol@0.7.0/v0.6.0",
            "{name}"
        );
        assert_eq!(manifest.compatibility.kernel_version, "0.6.0", "{name}");
        assert_eq!(
            manifest.compatibility.kernel_revision, "a04925518b95c6557374252db7fbe7f026688bde",
            "{name}: the upstream kernel-v0.7.0 commit the mirror records"
        );
        assert_eq!(
            manifest.compatibility.kernel_contracts.get("canonical_ir"),
            Some(&5),
            "{name}: built against protocol 0.7.0"
        );
        assert_eq!(manifest.compatibility.kernel_contracts.get("stream"), Some(&3), "{name}");
    }
}

/// The 0.80.0 round (south #294 and #293) changes `reference_veo_task_v2.rs` (the `resolution` fact
/// in the client's spelling) and `asr_shared.rs` (a durationless transcription format is asked for as
/// `verbose_json`), and moves `south-component-conformance` 0.77.0 → 0.78.0. Every guest links that
/// crate, so every `component.wasm` changes: each identity published with 0.79.0 retires.
/// `task-veo-v2` (0.37.8 → 0.38.0), `speech-openai-compatible` (1.1.12 → 1.2.0) and `speech-xai`
/// (1.0.14 → 1.1.0) change behaviour and take a minor; every other package takes the Q47 patch. The
/// round moves no runtime, no contract and no kernel tuple.
#[test]
fn veo_spelling_and_durationless_asr_retire_every_published_079_package_identity() {
    let rows: [RetiredIdentity<'_>; 41] = [
        ("embeddings-gemini", "1.1.28", "1.1.29", "0.77.0", &[("embeddings", 2)]),
        ("embeddings-openai-compatible", "1.0.31", "1.0.32", "0.77.0", &[("embeddings", 1)]),
        ("embeddings-vertex", "1.0.30", "1.0.31", "0.77.0", &[("embeddings", 1)]),
        ("image-azure", "1.0.27", "1.0.28", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-gemini", "1.0.21", "1.0.22", "0.81.0", &[("image", 1), ("media", 2)]),
        ("image-ideogram", "1.0.19", "1.0.20", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-minimax", "1.0.22", "1.0.23", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-openai-compatible", "1.0.9", "1.0.10", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-qwen", "1.1.0", "1.1.1", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-reve", "1.0.13", "1.0.14", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-stability", "1.0.20", "1.0.21", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-vertex", "1.0.16", "1.0.17", "0.81.0", &[("image", 1), ("media", 2)]),
        ("image-xai", "1.0.13", "1.0.14", "0.81.0", &[("image", 1), ("media", 1)]),
        ("provider-anthropic-bedrock-invoke", "1.2.5", "1.2.6", "0.77.0", &[]),
        ("provider-anthropic", "1.4.5", "1.4.6", "0.77.0", &[]),
        ("provider-bedrock-converse-bearer", "1.2.5", "1.2.6", "0.77.0", &[]),
        ("provider-bedrock-converse", "1.2.5", "1.2.6", "0.77.0", &[]),
        ("provider-gemini", "1.7.1", "1.7.2", "0.77.0", &[]),
        ("provider-kiro", "1.3.4", "1.3.5", "0.77.0", &[]),
        ("provider-openai-compatible", "2.13.3", "2.13.4", "0.83.0", &[]),
        ("provider-openai-responses", "1.6.0", "1.6.1", "0.77.0", &[]),
        ("provider-vertex", "1.4.1", "1.4.2", "0.77.0", &[]),
        ("speech-azure", "1.0.14", "1.0.15", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-elevenlabs", "1.0.14", "1.0.15", "0.81.0", &[("media", 3), ("speech", 1)]),
        ("speech-groq", "1.0.14", "1.0.15", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-mimo", "1.0.14", "1.0.15", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-minimax", "1.0.14", "1.0.15", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-openai-compatible", "1.1.12", "1.2.0", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-qwen", "1.1.3", "1.1.4", "0.87.0", &[("media", 1), ("speech", 1)]),
        ("speech-vertex", "1.1.13", "1.1.14", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-xai", "1.0.14", "1.1.0", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("task-bailian-v2", "0.32.3", "0.32.4", "0.81.0", &[("task", 7)]),
        ("task-byteplus-v2", "0.36.37", "0.36.38", "0.81.0", &[("task", 7)]),
        ("task-gemini-omni-v2", "0.2.8", "0.2.9", "0.81.0", &[("media", 1), ("task", 8)]),
        ("task-gmi-image-v2", "0.36.5", "0.36.6", "0.81.0", &[("task", 7)]),
        ("task-kling-v2", "0.32.38", "0.32.39", "0.81.0", &[("task", 7)]),
        ("task-kling", "1.0.40", "1.0.41", "0.81.0", &[("task", 7)]),
        ("task-minimax-v2", "0.33.15", "0.33.16", "0.81.0", &[("task", 7)]),
        ("task-veo-v2", "0.37.8", "0.38.0", "0.81.0", &[("task", 9)]),
        ("task-wan-image-v2", "0.35.37", "0.35.38", "0.81.0", &[("task", 7)]),
        ("task-xai-v2", "0.35.37", "0.35.38", "0.81.0", &[("task", 7)]),
    ];
    let shipped: BTreeSet<&str> = rows.iter().map(|row| row.0).collect();
    assert_eq!(
        shipped,
        BTreeSet::from(OFFICIAL_COMPONENTS),
        "every official package takes the round"
    );
    for (name, published, now, runtime, contracts) in rows {
        let manifest: ComponentManifestV1 = serde_json::from_str(
            &std::fs::read_to_string(
                repo_root().join("components").join(name).join("manifest.json"),
            )
            .unwrap(),
        )
        .unwrap();
        assert_ne!(manifest.version, published, "{name} reused its identity published with 0.79.0");
        assert_ne!(manifest.version, now, "{name} reused its identity published with 0.80.0");
        assert_eq!(
            manifest.compatibility.south_runtime, runtime,
            "{name}: the round moves no runtime"
        );
        let contracts: std::collections::BTreeMap<String, u32> =
            contracts.iter().map(|(world, version)| ((*world).to_owned(), *version)).collect();
        assert_eq!(manifest.compatibility.contracts, contracts, "{name}");
        assert_eq!(
            manifest.compatibility.ir_schema_id, "token-station-protocol@0.7.0/v0.6.0",
            "{name}"
        );
        assert_eq!(manifest.compatibility.kernel_version, "0.6.0", "{name}");
        assert_eq!(
            manifest.compatibility.kernel_revision, "a04925518b95c6557374252db7fbe7f026688bde",
            "{name}: the upstream kernel-v0.7.0 commit the mirror records"
        );
        assert_eq!(
            manifest.compatibility.kernel_contracts.get("canonical_ir"),
            Some(&5),
            "{name}: built against protocol 0.7.0"
        );
        assert_eq!(manifest.compatibility.kernel_contracts.get("stream"), Some(&3), "{name}");
    }
}

/// The 0.81.0 round (south #299 and #302, the served models record
/// `2026-10-28-served-models-prefetch-and-failure-category.md`) adds `served_models` to every task,
/// image and speech manifest, `required_prefetch` to the Veo and Vertex Omni families and a failure
/// category to `task-veo-v2` (task contract 9), and moves `south-contracts` (0.56.1 → 0.57.0),
/// `south-provider-api` (0.63.1 → 0.64.0) and `south-component-conformance` (0.78.0 → 0.79.0).
/// Every guest links them, so each identity published with 0.80.0 retires: every task, image and
/// speech package declares something new and takes a minor; every provider and embeddings package
/// takes the Q47 patch. The round moves no kernel tuple; the release commit raises `south_runtime`
/// on the packages that declare the new fields.
#[test]
fn served_models_retires_every_published_080_package_identity() {
    let rows: [RetiredIdentity<'_>; 41] = [
        ("embeddings-gemini", "1.1.29", "1.1.30", "0.77.0", &[("embeddings", 2)]),
        ("embeddings-openai-compatible", "1.0.32", "1.0.33", "0.77.0", &[("embeddings", 1)]),
        ("embeddings-vertex", "1.0.31", "1.0.32", "0.77.0", &[("embeddings", 1)]),
        ("image-azure", "1.0.28", "1.1.0", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-gemini", "1.0.22", "1.1.0", "0.81.0", &[("image", 1), ("media", 2)]),
        ("image-ideogram", "1.0.20", "1.1.0", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-minimax", "1.0.23", "1.1.0", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-openai-compatible", "1.0.10", "1.1.0", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-qwen", "1.1.1", "1.2.0", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-reve", "1.0.14", "1.1.0", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-stability", "1.0.21", "1.1.0", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-vertex", "1.0.17", "1.1.0", "0.81.0", &[("image", 1), ("media", 2)]),
        ("image-xai", "1.0.14", "1.1.0", "0.81.0", &[("image", 1), ("media", 1)]),
        ("provider-anthropic-bedrock-invoke", "1.2.6", "1.2.7", "0.77.0", &[]),
        ("provider-anthropic", "1.4.6", "1.4.7", "0.77.0", &[]),
        ("provider-bedrock-converse-bearer", "1.2.6", "1.2.7", "0.77.0", &[]),
        ("provider-bedrock-converse", "1.2.6", "1.2.7", "0.77.0", &[]),
        ("provider-gemini", "1.7.2", "1.7.3", "0.77.0", &[]),
        ("provider-kiro", "1.3.5", "1.3.6", "0.77.0", &[]),
        ("provider-openai-compatible", "2.13.4", "2.13.5", "0.83.0", &[]),
        ("provider-openai-responses", "1.6.1", "1.6.2", "0.77.0", &[]),
        ("provider-vertex", "1.4.2", "1.4.3", "0.77.0", &[]),
        ("speech-azure", "1.0.15", "1.1.0", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-elevenlabs", "1.0.15", "1.1.0", "0.81.0", &[("media", 3), ("speech", 1)]),
        ("speech-groq", "1.0.15", "1.1.0", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-mimo", "1.0.15", "1.1.0", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-minimax", "1.0.15", "1.1.0", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-openai-compatible", "1.2.0", "1.3.0", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-qwen", "1.1.4", "1.2.0", "0.87.0", &[("media", 1), ("speech", 1)]),
        ("speech-vertex", "1.1.14", "1.2.0", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-xai", "1.1.0", "1.2.0", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("task-bailian-v2", "0.32.4", "0.33.0", "0.81.0", &[("task", 7)]),
        ("task-byteplus-v2", "0.36.38", "0.37.0", "0.81.0", &[("task", 7)]),
        ("task-gemini-omni-v2", "0.2.9", "0.3.0", "0.81.0", &[("media", 1), ("task", 8)]),
        ("task-gmi-image-v2", "0.36.6", "0.37.0", "0.81.0", &[("task", 7)]),
        ("task-kling-v2", "0.32.39", "0.33.0", "0.81.0", &[("task", 7)]),
        ("task-kling", "1.0.41", "1.1.0", "0.81.0", &[("task", 7)]),
        ("task-minimax-v2", "0.33.16", "0.34.0", "0.81.0", &[("task", 7)]),
        ("task-veo-v2", "0.38.0", "0.39.0", "0.81.0", &[("task", 9)]),
        ("task-wan-image-v2", "0.35.38", "0.36.0", "0.81.0", &[("task", 7)]),
        ("task-xai-v2", "0.35.38", "0.36.0", "0.81.0", &[("task", 7)]),
    ];
    let shipped: BTreeSet<&str> = rows.iter().map(|row| row.0).collect();
    assert_eq!(
        shipped,
        BTreeSet::from(OFFICIAL_COMPONENTS),
        "every official package takes the round"
    );
    for (name, published, now, runtime, contracts) in rows {
        let manifest: ComponentManifestV1 = serde_json::from_str(
            &std::fs::read_to_string(
                repo_root().join("components").join(name).join("manifest.json"),
            )
            .unwrap(),
        )
        .unwrap();
        assert_ne!(manifest.version, published, "{name} reused its identity published with 0.80.0");
        assert_ne!(manifest.version, now, "{name} reused its identity published with 0.81.0");
        assert_eq!(
            manifest.compatibility.south_runtime, runtime,
            "{name}: the round moves no runtime"
        );
        let contracts: std::collections::BTreeMap<String, u32> =
            contracts.iter().map(|(world, version)| ((*world).to_owned(), *version)).collect();
        assert_eq!(manifest.compatibility.contracts, contracts, "{name}");
        assert_eq!(
            manifest.compatibility.ir_schema_id, "token-station-protocol@0.7.0/v0.6.0",
            "{name}"
        );
        assert_eq!(manifest.compatibility.kernel_version, "0.6.0", "{name}");
        assert_eq!(
            manifest.compatibility.kernel_revision, "a04925518b95c6557374252db7fbe7f026688bde",
            "{name}: the upstream kernel-v0.7.0 commit the mirror records"
        );
        assert_eq!(
            manifest.compatibility.kernel_contracts.get("canonical_ir"),
            Some(&5),
            "{name}: built against protocol 0.7.0"
        );
        assert_eq!(manifest.compatibility.kernel_contracts.get("stream"), Some(&3), "{name}");
    }
}

/// The 0.82.0 round (south #316 follow-up, the 2026-10-22 server send-path finding) moves the
/// SSE-bodied provider parsers (`provider-openai-compatible`, `provider-anthropic`,
/// `provider-gemini` and `provider-vertex`) onto `SseSplitterV1`, so a frame the host cut on a
/// lone-CR or mixed line end is a frame to the component too, and moves
/// `south-component-conformance` (0.79.0 → 0.79.1). Every guest links it, so each identity
/// published with 0.81.0 retires with the Q47 patch. The round moves no runtime, contract or
/// kernel tuple.
#[test]
fn sse_line_ends_retire_every_published_081_package_identity() {
    let rows: [RetiredIdentity<'_>; 41] = [
        ("embeddings-gemini", "1.1.30", "1.1.31", "0.77.0", &[("embeddings", 2)]),
        ("embeddings-openai-compatible", "1.0.33", "1.0.34", "0.77.0", &[("embeddings", 1)]),
        ("embeddings-vertex", "1.0.32", "1.0.33", "0.77.0", &[("embeddings", 1)]),
        ("image-azure", "1.1.0", "1.1.1", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-gemini", "1.1.0", "1.1.1", "0.81.0", &[("image", 1), ("media", 2)]),
        ("image-ideogram", "1.1.0", "1.1.1", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-minimax", "1.1.0", "1.1.1", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-openai-compatible", "1.1.0", "1.1.1", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-qwen", "1.2.0", "1.2.1", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-reve", "1.1.0", "1.1.1", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-stability", "1.1.0", "1.1.1", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-vertex", "1.1.0", "1.1.1", "0.81.0", &[("image", 1), ("media", 2)]),
        ("image-xai", "1.1.0", "1.1.1", "0.81.0", &[("image", 1), ("media", 1)]),
        ("provider-anthropic-bedrock-invoke", "1.2.7", "1.2.8", "0.77.0", &[]),
        ("provider-anthropic", "1.4.7", "1.4.8", "0.77.0", &[]),
        ("provider-bedrock-converse-bearer", "1.2.7", "1.2.8", "0.77.0", &[]),
        ("provider-bedrock-converse", "1.2.7", "1.2.8", "0.77.0", &[]),
        ("provider-gemini", "1.7.3", "1.7.4", "0.77.0", &[]),
        ("provider-kiro", "1.3.6", "1.3.7", "0.77.0", &[]),
        ("provider-openai-compatible", "2.13.5", "2.13.6", "0.83.0", &[]),
        ("provider-openai-responses", "1.6.2", "1.6.3", "0.77.0", &[]),
        ("provider-vertex", "1.4.3", "1.4.4", "0.77.0", &[]),
        ("speech-azure", "1.1.0", "1.1.1", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-elevenlabs", "1.1.0", "1.1.1", "0.81.0", &[("media", 3), ("speech", 1)]),
        ("speech-groq", "1.1.0", "1.1.1", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-mimo", "1.1.0", "1.1.1", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-minimax", "1.1.0", "1.1.1", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-openai-compatible", "1.3.0", "1.3.1", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-qwen", "1.2.0", "1.2.1", "0.87.0", &[("media", 1), ("speech", 1)]),
        ("speech-vertex", "1.2.0", "1.2.1", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-xai", "1.2.0", "1.2.1", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("task-bailian-v2", "0.33.0", "0.33.1", "0.81.0", &[("task", 7)]),
        ("task-byteplus-v2", "0.37.0", "0.37.1", "0.81.0", &[("task", 7)]),
        ("task-gemini-omni-v2", "0.3.0", "0.3.1", "0.81.0", &[("media", 1), ("task", 8)]),
        ("task-gmi-image-v2", "0.37.0", "0.37.1", "0.81.0", &[("task", 7)]),
        ("task-kling-v2", "0.33.0", "0.33.1", "0.81.0", &[("task", 7)]),
        ("task-kling", "1.1.0", "1.1.1", "0.81.0", &[("task", 7)]),
        ("task-minimax-v2", "0.34.0", "0.34.1", "0.81.0", &[("task", 7)]),
        ("task-veo-v2", "0.39.0", "0.39.1", "0.81.0", &[("task", 9)]),
        ("task-wan-image-v2", "0.36.0", "0.36.1", "0.81.0", &[("task", 7)]),
        ("task-xai-v2", "0.36.0", "0.36.1", "0.81.0", &[("task", 7)]),
    ];
    let shipped: BTreeSet<&str> = rows.iter().map(|row| row.0).collect();
    assert_eq!(
        shipped,
        BTreeSet::from(OFFICIAL_COMPONENTS),
        "every official package takes the round"
    );
    for (name, published, now, runtime, contracts) in rows {
        let manifest: ComponentManifestV1 = serde_json::from_str(
            &std::fs::read_to_string(
                repo_root().join("components").join(name).join("manifest.json"),
            )
            .unwrap(),
        )
        .unwrap();
        assert_ne!(manifest.version, published, "{name} reused its identity published with 0.81.0");
        assert_ne!(manifest.version, now, "{name} reused its identity published with 0.82.0");
        assert_eq!(
            manifest.compatibility.south_runtime, runtime,
            "{name}: the round moves no runtime"
        );
        let contracts: std::collections::BTreeMap<String, u32> =
            contracts.iter().map(|(world, version)| ((*world).to_owned(), *version)).collect();
        assert_eq!(manifest.compatibility.contracts, contracts, "{name}");
        assert_eq!(
            manifest.compatibility.ir_schema_id, "token-station-protocol@0.7.0/v0.6.0",
            "{name}"
        );
        assert_eq!(manifest.compatibility.kernel_version, "0.6.0", "{name}");
        assert_eq!(
            manifest.compatibility.kernel_revision, "a04925518b95c6557374252db7fbe7f026688bde",
            "{name}: the upstream kernel-v0.7.0 commit the mirror records"
        );
        assert_eq!(
            manifest.compatibility.kernel_contracts.get("canonical_ir"),
            Some(&5),
            "{name}: built against protocol 0.7.0"
        );
        assert_eq!(manifest.compatibility.kernel_contracts.get("stream"), Some(&3), "{name}");
    }
}

/// The 0.83.0 round (record `2026-10-31-client-policy-headers.md`) adds
/// `forwarded_client_policy_headers`, the declaration of a client header whose meaning does not
/// depend on the body, and moves `south-provider-api` (0.64.0 → 0.65.0) and
/// `south-component-conformance` (0.79.1 → 0.80.0). Every guest links them, so each identity
/// published with 0.82.0 retires: `provider-openai-compatible` declares the field and takes a minor,
/// every other package takes the Q47 patch. The round moves no contract or kernel tuple. No runtime
/// parses the field before the release that carries it, and a package may not name a future
/// release ([`every_shipped_package_agrees_with_its_crate_and_names_no_future_release`]), so the
/// release commit raises `south_runtime` on `provider-openai-compatible`.
#[test]
fn client_policy_headers_retire_every_published_082_package_identity() {
    let rows: [RetiredIdentity<'_>; 41] = [
        ("embeddings-gemini", "1.1.31", "1.1.32", "0.77.0", &[("embeddings", 2)]),
        ("embeddings-openai-compatible", "1.0.34", "1.0.35", "0.77.0", &[("embeddings", 1)]),
        ("embeddings-vertex", "1.0.33", "1.0.34", "0.77.0", &[("embeddings", 1)]),
        ("image-azure", "1.1.1", "1.1.2", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-gemini", "1.1.1", "1.1.2", "0.81.0", &[("image", 1), ("media", 2)]),
        ("image-ideogram", "1.1.1", "1.1.2", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-minimax", "1.1.1", "1.1.2", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-openai-compatible", "1.1.1", "1.1.2", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-qwen", "1.2.1", "1.2.2", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-reve", "1.1.1", "1.1.2", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-stability", "1.1.1", "1.1.2", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-vertex", "1.1.1", "1.1.2", "0.81.0", &[("image", 1), ("media", 2)]),
        ("image-xai", "1.1.1", "1.1.2", "0.81.0", &[("image", 1), ("media", 1)]),
        ("provider-anthropic-bedrock-invoke", "1.2.8", "1.2.9", "0.77.0", &[]),
        ("provider-anthropic", "1.4.8", "1.4.9", "0.77.0", &[]),
        ("provider-bedrock-converse-bearer", "1.2.8", "1.2.9", "0.77.0", &[]),
        ("provider-bedrock-converse", "1.2.8", "1.2.9", "0.77.0", &[]),
        ("provider-gemini", "1.7.4", "1.7.5", "0.77.0", &[]),
        ("provider-kiro", "1.3.7", "1.3.8", "0.77.0", &[]),
        ("provider-openai-compatible", "2.13.6", "2.14.0", "0.83.0", &[]),
        ("provider-openai-responses", "1.6.3", "1.6.4", "0.77.0", &[]),
        ("provider-vertex", "1.4.4", "1.4.5", "0.77.0", &[]),
        ("speech-azure", "1.1.1", "1.1.2", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-elevenlabs", "1.1.1", "1.1.2", "0.81.0", &[("media", 3), ("speech", 1)]),
        ("speech-groq", "1.1.1", "1.1.2", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-mimo", "1.1.1", "1.1.2", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-minimax", "1.1.1", "1.1.2", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-openai-compatible", "1.3.1", "1.3.2", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-qwen", "1.2.1", "1.2.2", "0.87.0", &[("media", 1), ("speech", 1)]),
        ("speech-vertex", "1.2.1", "1.2.2", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-xai", "1.2.1", "1.2.2", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("task-bailian-v2", "0.33.1", "0.33.2", "0.81.0", &[("task", 7)]),
        ("task-byteplus-v2", "0.37.1", "0.37.2", "0.81.0", &[("task", 7)]),
        ("task-gemini-omni-v2", "0.3.1", "0.3.2", "0.81.0", &[("media", 1), ("task", 8)]),
        ("task-gmi-image-v2", "0.37.1", "0.37.2", "0.81.0", &[("task", 7)]),
        ("task-kling-v2", "0.33.1", "0.33.2", "0.81.0", &[("task", 7)]),
        ("task-kling", "1.1.1", "1.1.2", "0.81.0", &[("task", 7)]),
        ("task-minimax-v2", "0.34.1", "0.34.2", "0.81.0", &[("task", 7)]),
        ("task-veo-v2", "0.39.1", "0.39.2", "0.81.0", &[("task", 9)]),
        ("task-wan-image-v2", "0.36.1", "0.36.2", "0.81.0", &[("task", 7)]),
        ("task-xai-v2", "0.36.1", "0.36.2", "0.81.0", &[("task", 7)]),
    ];
    let shipped: BTreeSet<&str> = rows.iter().map(|row| row.0).collect();
    assert_eq!(
        shipped,
        BTreeSet::from(OFFICIAL_COMPONENTS),
        "every official package takes the round"
    );
    for (name, published, now, runtime, contracts) in rows {
        let manifest: ComponentManifestV1 = serde_json::from_str(
            &std::fs::read_to_string(
                repo_root().join("components").join(name).join("manifest.json"),
            )
            .unwrap(),
        )
        .unwrap();
        assert_ne!(manifest.version, published, "{name} reused its identity published with 0.82.0");
        assert_ne!(manifest.version, now, "{name} reused its identity published with 0.83.0");
        assert_eq!(
            manifest.compatibility.south_runtime, runtime,
            "{name}: the round moves no runtime; the release commit does"
        );
        let contracts: std::collections::BTreeMap<String, u32> =
            contracts.iter().map(|(world, version)| ((*world).to_owned(), *version)).collect();
        assert_eq!(manifest.compatibility.contracts, contracts, "{name}");
        assert_eq!(
            manifest.compatibility.ir_schema_id, "token-station-protocol@0.7.0/v0.6.0",
            "{name}"
        );
        assert_eq!(manifest.compatibility.kernel_version, "0.6.0", "{name}");
        assert_eq!(
            manifest.compatibility.kernel_revision, "a04925518b95c6557374252db7fbe7f026688bde",
            "{name}: the upstream kernel-v0.7.0 commit the mirror records"
        );
        assert_eq!(
            manifest.compatibility.kernel_contracts.get("canonical_ir"),
            Some(&5),
            "{name}: built against protocol 0.7.0"
        );
        assert_eq!(manifest.compatibility.kernel_contracts.get("stream"), Some(&3), "{name}");
    }
}

/// The 0.83.1 round (record `2026-11-04-stream-parser-first-error.md`, F2) changes
/// `SseSplitterV1::push` to return the frames it completed before a refusal, so the four SSE stream
/// parsers report the first error of a stream in byte order, and moves `south-component-conformance`
/// (0.80.0 → 0.81.0). Every guest links it, so each identity published with 0.83.0 retires: every
/// package takes the Q47 patch, including the five whose stream error changes
/// (`provider-openai-compatible`, `provider-anthropic`, `provider-gemini`, `provider-vertex`,
/// `provider-openai-responses`). The round moves no runtime, contract or kernel tuple.
#[test]
fn first_error_retires_every_published_083_package_identity() {
    let rows: [RetiredIdentity<'_>; 41] = [
        ("embeddings-gemini", "1.1.32", "1.1.33", "0.77.0", &[("embeddings", 2)]),
        ("embeddings-openai-compatible", "1.0.35", "1.0.36", "0.77.0", &[("embeddings", 1)]),
        ("embeddings-vertex", "1.0.34", "1.0.35", "0.77.0", &[("embeddings", 1)]),
        ("image-azure", "1.1.2", "1.1.3", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-gemini", "1.1.2", "1.1.3", "0.81.0", &[("image", 1), ("media", 2)]),
        ("image-ideogram", "1.1.2", "1.1.3", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-minimax", "1.1.2", "1.1.3", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-openai-compatible", "1.1.2", "1.1.3", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-qwen", "1.2.2", "1.2.3", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-reve", "1.1.2", "1.1.3", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-stability", "1.1.2", "1.1.3", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-vertex", "1.1.2", "1.1.3", "0.81.0", &[("image", 1), ("media", 2)]),
        ("image-xai", "1.1.2", "1.1.3", "0.81.0", &[("image", 1), ("media", 1)]),
        ("provider-anthropic-bedrock-invoke", "1.2.9", "1.2.10", "0.77.0", &[]),
        ("provider-anthropic", "1.4.9", "1.4.10", "0.77.0", &[]),
        ("provider-bedrock-converse-bearer", "1.2.9", "1.2.10", "0.77.0", &[]),
        ("provider-bedrock-converse", "1.2.9", "1.2.10", "0.77.0", &[]),
        ("provider-gemini", "1.7.5", "1.7.6", "0.77.0", &[]),
        ("provider-kiro", "1.3.8", "1.3.9", "0.77.0", &[]),
        ("provider-openai-compatible", "2.14.0", "2.14.1", "0.83.0", &[]),
        ("provider-openai-responses", "1.6.4", "1.6.5", "0.77.0", &[]),
        ("provider-vertex", "1.4.5", "1.4.6", "0.77.0", &[]),
        ("speech-azure", "1.1.2", "1.1.3", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-elevenlabs", "1.1.2", "1.1.3", "0.81.0", &[("media", 3), ("speech", 1)]),
        ("speech-groq", "1.1.2", "1.1.3", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-mimo", "1.1.2", "1.1.3", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-minimax", "1.1.2", "1.1.3", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-openai-compatible", "1.3.2", "1.3.3", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-qwen", "1.2.2", "1.2.3", "0.87.0", &[("media", 1), ("speech", 1)]),
        ("speech-vertex", "1.2.2", "1.2.3", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-xai", "1.2.2", "1.2.3", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("task-bailian-v2", "0.33.2", "0.33.3", "0.81.0", &[("task", 7)]),
        ("task-byteplus-v2", "0.37.2", "0.37.3", "0.81.0", &[("task", 7)]),
        ("task-gemini-omni-v2", "0.3.2", "0.3.3", "0.81.0", &[("media", 1), ("task", 8)]),
        ("task-gmi-image-v2", "0.37.2", "0.37.3", "0.81.0", &[("task", 7)]),
        ("task-kling-v2", "0.33.2", "0.33.3", "0.81.0", &[("task", 7)]),
        ("task-kling", "1.1.2", "1.1.3", "0.81.0", &[("task", 7)]),
        ("task-minimax-v2", "0.34.2", "0.34.3", "0.81.0", &[("task", 7)]),
        ("task-veo-v2", "0.39.2", "0.39.3", "0.81.0", &[("task", 9)]),
        ("task-wan-image-v2", "0.36.2", "0.36.3", "0.81.0", &[("task", 7)]),
        ("task-xai-v2", "0.36.2", "0.36.3", "0.81.0", &[("task", 7)]),
    ];
    let shipped: BTreeSet<&str> = rows.iter().map(|row| row.0).collect();
    assert_eq!(
        shipped,
        BTreeSet::from(OFFICIAL_COMPONENTS),
        "every official package takes the round"
    );
    for (name, published, now, runtime, contracts) in rows {
        let manifest: ComponentManifestV1 = serde_json::from_str(
            &std::fs::read_to_string(
                repo_root().join("components").join(name).join("manifest.json"),
            )
            .unwrap(),
        )
        .unwrap();
        assert_ne!(manifest.version, published, "{name} reused its identity published with 0.83.0");
        assert_ne!(manifest.version, now, "{name} reused its identity published with 0.83.1");
        assert_eq!(
            manifest.compatibility.south_runtime, runtime,
            "{name}: the round moves no runtime; the release commit does"
        );
        let contracts: std::collections::BTreeMap<String, u32> =
            contracts.iter().map(|(world, version)| ((*world).to_owned(), *version)).collect();
        assert_eq!(manifest.compatibility.contracts, contracts, "{name}");
        assert_eq!(
            manifest.compatibility.ir_schema_id, "token-station-protocol@0.7.0/v0.6.0",
            "{name}"
        );
        assert_eq!(manifest.compatibility.kernel_version, "0.6.0", "{name}");
        assert_eq!(
            manifest.compatibility.kernel_revision, "a04925518b95c6557374252db7fbe7f026688bde",
            "{name}: the upstream kernel-v0.7.0 commit the mirror records"
        );
        assert_eq!(
            manifest.compatibility.kernel_contracts.get("canonical_ir"),
            Some(&5),
            "{name}: built against protocol 0.7.0"
        );
        assert_eq!(manifest.compatibility.kernel_contracts.get("stream"), Some(&3), "{name}");
    }
}

/// The 0.85.1 round (record `2026-11-19-truncated-tool-call-arguments.md`) keeps an `incomplete`
/// Responses answer's finish reason when the output holds a function call, so a call the output cap
/// cut off reaches the client under `length`, and moves `south-component-conformance`
/// (0.81.0 → 0.81.1). Every guest links it, so each identity published with 0.85.0 retires:
/// `provider-openai-responses` takes the minor 1.7.0 because its answers change, and every other
/// package takes the Q47 patch. The round moves no runtime, contract or kernel tuple.
#[test]
fn truncated_tool_calls_retire_every_published_085_package_identity() {
    let rows: [RetiredIdentity<'_>; 41] = [
        ("embeddings-gemini", "1.1.33", "1.1.34", "0.77.0", &[("embeddings", 2)]),
        ("embeddings-openai-compatible", "1.0.36", "1.0.37", "0.77.0", &[("embeddings", 1)]),
        ("embeddings-vertex", "1.0.35", "1.0.36", "0.77.0", &[("embeddings", 1)]),
        ("image-azure", "1.1.3", "1.1.4", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-gemini", "1.1.3", "1.1.4", "0.81.0", &[("image", 1), ("media", 2)]),
        ("image-ideogram", "1.1.3", "1.1.4", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-minimax", "1.1.3", "1.1.4", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-openai-compatible", "1.1.3", "1.1.4", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-qwen", "1.2.3", "1.2.4", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-reve", "1.1.3", "1.1.4", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-stability", "1.1.3", "1.1.4", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-vertex", "1.1.3", "1.1.4", "0.81.0", &[("image", 1), ("media", 2)]),
        ("image-xai", "1.1.3", "1.1.4", "0.81.0", &[("image", 1), ("media", 1)]),
        ("provider-anthropic-bedrock-invoke", "1.2.10", "1.2.11", "0.77.0", &[]),
        ("provider-anthropic", "1.4.10", "1.4.11", "0.77.0", &[]),
        ("provider-bedrock-converse-bearer", "1.2.10", "1.2.11", "0.77.0", &[]),
        ("provider-bedrock-converse", "1.2.10", "1.2.11", "0.77.0", &[]),
        ("provider-gemini", "1.7.6", "1.7.7", "0.77.0", &[]),
        ("provider-kiro", "1.3.9", "1.3.10", "0.77.0", &[]),
        ("provider-openai-compatible", "2.14.1", "2.14.2", "0.83.0", &[]),
        ("provider-openai-responses", "1.6.5", "1.7.0", "0.77.0", &[]),
        ("provider-vertex", "1.4.6", "1.4.7", "0.77.0", &[]),
        ("speech-azure", "1.1.3", "1.1.4", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-elevenlabs", "1.1.3", "1.1.4", "0.81.0", &[("media", 3), ("speech", 1)]),
        ("speech-groq", "1.1.3", "1.1.4", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-mimo", "1.1.3", "1.1.4", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-minimax", "1.2.0", "1.2.1", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-openai-compatible", "1.3.3", "1.3.4", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-qwen", "1.3.0", "1.3.1", "0.87.0", &[("media", 1), ("speech", 1)]),
        ("speech-vertex", "1.2.3", "1.2.4", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-xai", "1.2.3", "1.2.4", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("task-bailian-v2", "0.33.3", "0.33.4", "0.81.0", &[("task", 7)]),
        ("task-byteplus-v2", "0.37.3", "0.37.4", "0.81.0", &[("task", 7)]),
        ("task-gemini-omni-v2", "0.3.3", "0.3.4", "0.81.0", &[("media", 1), ("task", 8)]),
        ("task-gmi-image-v2", "0.37.3", "0.37.4", "0.81.0", &[("task", 7)]),
        ("task-kling-v2", "0.33.3", "0.33.4", "0.81.0", &[("task", 7)]),
        ("task-kling", "1.1.3", "1.1.4", "0.81.0", &[("task", 7)]),
        ("task-minimax-v2", "0.34.3", "0.34.4", "0.81.0", &[("task", 7)]),
        ("task-veo-v2", "0.39.3", "0.39.4", "0.81.0", &[("task", 9)]),
        ("task-wan-image-v2", "0.36.3", "0.36.4", "0.81.0", &[("task", 7)]),
        ("task-xai-v2", "0.36.3", "0.36.4", "0.81.0", &[("task", 7)]),
    ];
    let shipped: BTreeSet<&str> = rows.iter().map(|row| row.0).collect();
    assert_eq!(
        shipped,
        BTreeSet::from(OFFICIAL_COMPONENTS),
        "every official package takes the round"
    );
    for (name, published, now, runtime, contracts) in rows {
        let manifest: ComponentManifestV1 = serde_json::from_str(
            &std::fs::read_to_string(
                repo_root().join("components").join(name).join("manifest.json"),
            )
            .unwrap(),
        )
        .unwrap();
        assert_ne!(manifest.version, published, "{name} reused its identity published with 0.85.0");
        assert_ne!(manifest.version, now, "{name} reused its identity published with 0.85.1");
        assert_eq!(
            manifest.compatibility.south_runtime, runtime,
            "{name}: the round moves no runtime; the release commit does"
        );
        let contracts: std::collections::BTreeMap<String, u32> =
            contracts.iter().map(|(world, version)| ((*world).to_owned(), *version)).collect();
        assert_eq!(manifest.compatibility.contracts, contracts, "{name}");
        assert_eq!(
            manifest.compatibility.ir_schema_id, "token-station-protocol@0.7.0/v0.6.0",
            "{name}"
        );
        assert_eq!(manifest.compatibility.kernel_version, "0.6.0", "{name}");
        assert_eq!(
            manifest.compatibility.kernel_revision, "a04925518b95c6557374252db7fbe7f026688bde",
            "{name}: the upstream kernel-v0.7.0 commit the mirror records"
        );
        assert_eq!(
            manifest.compatibility.kernel_contracts.get("canonical_ir"),
            Some(&5),
            "{name}: built against protocol 0.7.0"
        );
        assert_eq!(manifest.compatibility.kernel_contracts.get("stream"), Some(&3), "{name}");
    }
}

/// The 0.87.0 round (south #357) adds `exclude_suffixes` to a served-models declaration, so a
/// `prefixes` family can leave out the ids that end in a suffix, and moves `south-provider-api`
/// (0.65.0 → 0.66.0) and `south-component-conformance` (0.81.1 → 0.82.0). Every guest links them, so
/// each identity published with 0.85.1, and again unchanged with 0.86.0, retires: `speech-qwen`
/// takes the minor 1.4.0 (it serves the token-billed `qwen-audio-3.1-tts-flash` and excludes Model
/// Studio's `*-realtime` ids), `speech-vertex` the minor 1.3.0 (Gemini 3.8 speech generation), and
/// every other package the Q47 patch. Each component lockfile also takes `url` 2.5.9
/// (RUSTSEC-2026-0592). The round moves no contract or kernel tuple, and no runtime but
/// `speech-qwen`'s: `exclude_suffixes` is first parsed by 0.87.0.
#[test]
fn served_model_exclusions_retire_every_published_086_package_identity() {
    let rows: [RetiredIdentity<'_>; 41] = [
        ("embeddings-gemini", "1.1.34", "1.1.35", "0.77.0", &[("embeddings", 2)]),
        ("embeddings-openai-compatible", "1.0.37", "1.0.38", "0.77.0", &[("embeddings", 1)]),
        ("embeddings-vertex", "1.0.36", "1.0.37", "0.77.0", &[("embeddings", 1)]),
        ("image-azure", "1.1.4", "1.1.5", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-gemini", "1.1.4", "1.1.5", "0.81.0", &[("image", 1), ("media", 2)]),
        ("image-ideogram", "1.1.4", "1.1.5", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-minimax", "1.1.4", "1.1.5", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-openai-compatible", "1.1.4", "1.1.5", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-qwen", "1.2.4", "1.2.5", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-reve", "1.1.4", "1.1.5", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-stability", "1.1.4", "1.1.5", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-vertex", "1.1.4", "1.1.5", "0.81.0", &[("image", 1), ("media", 2)]),
        ("image-xai", "1.1.4", "1.1.5", "0.81.0", &[("image", 1), ("media", 1)]),
        ("provider-anthropic-bedrock-invoke", "1.2.11", "1.2.12", "0.77.0", &[]),
        ("provider-anthropic", "1.4.11", "1.4.12", "0.77.0", &[]),
        ("provider-bedrock-converse-bearer", "1.2.11", "1.2.12", "0.77.0", &[]),
        ("provider-bedrock-converse", "1.2.11", "1.2.12", "0.77.0", &[]),
        ("provider-gemini", "1.7.7", "1.7.8", "0.77.0", &[]),
        ("provider-kiro", "1.3.10", "1.3.11", "0.77.0", &[]),
        ("provider-openai-compatible", "2.14.2", "2.14.3", "0.83.0", &[]),
        ("provider-openai-responses", "1.7.0", "1.7.1", "0.77.0", &[]),
        ("provider-vertex", "1.4.7", "1.4.8", "0.77.0", &[]),
        ("speech-azure", "1.1.4", "1.1.5", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-elevenlabs", "1.1.4", "1.1.5", "0.81.0", &[("media", 3), ("speech", 1)]),
        ("speech-groq", "1.1.4", "1.1.5", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-mimo", "1.1.4", "1.1.5", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-minimax", "1.2.1", "1.2.2", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-openai-compatible", "1.3.4", "1.3.5", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-qwen", "1.3.1", "1.4.0", "0.87.0", &[("media", 1), ("speech", 1)]),
        ("speech-vertex", "1.2.4", "1.3.0", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-xai", "1.2.4", "1.2.5", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("task-bailian-v2", "0.33.4", "0.33.5", "0.81.0", &[("task", 7)]),
        ("task-byteplus-v2", "0.37.4", "0.37.5", "0.81.0", &[("task", 7)]),
        ("task-gemini-omni-v2", "0.3.4", "0.3.5", "0.81.0", &[("media", 1), ("task", 8)]),
        ("task-gmi-image-v2", "0.37.4", "0.37.5", "0.81.0", &[("task", 7)]),
        ("task-kling-v2", "0.33.4", "0.33.5", "0.81.0", &[("task", 7)]),
        ("task-kling", "1.1.4", "1.1.5", "0.81.0", &[("task", 7)]),
        ("task-minimax-v2", "0.34.4", "0.34.5", "0.81.0", &[("task", 7)]),
        ("task-veo-v2", "0.39.4", "0.39.5", "0.81.0", &[("task", 9)]),
        ("task-wan-image-v2", "0.36.4", "0.36.5", "0.81.0", &[("task", 7)]),
        ("task-xai-v2", "0.36.4", "0.36.5", "0.81.0", &[("task", 7)]),
    ];
    let shipped: BTreeSet<&str> = rows.iter().map(|row| row.0).collect();
    assert_eq!(
        shipped,
        BTreeSet::from(OFFICIAL_COMPONENTS),
        "every official package takes the round"
    );
    for (name, published, now, runtime, contracts) in rows {
        let manifest: ComponentManifestV1 = serde_json::from_str(
            &std::fs::read_to_string(
                repo_root().join("components").join(name).join("manifest.json"),
            )
            .unwrap(),
        )
        .unwrap();
        assert_ne!(
            manifest.version, published,
            "{name} reused its identity published with 0.85.1 and 0.86.0"
        );
        assert_ne!(
            manifest.version, now,
            "{name} reused its identity published with 0.87.0, 0.87.1 and 0.88.0"
        );
        assert_eq!(
            manifest.compatibility.south_runtime, runtime,
            "{name}: the round moves no runtime but speech-qwen's"
        );
        let contracts: std::collections::BTreeMap<String, u32> =
            contracts.iter().map(|(world, version)| ((*world).to_owned(), *version)).collect();
        assert_eq!(manifest.compatibility.contracts, contracts, "{name}");
        assert_eq!(
            manifest.compatibility.ir_schema_id, "token-station-protocol@0.7.0/v0.6.0",
            "{name}"
        );
        assert_eq!(manifest.compatibility.kernel_version, "0.6.0", "{name}");
        assert_eq!(
            manifest.compatibility.kernel_revision, "a04925518b95c6557374252db7fbe7f026688bde",
            "{name}: the upstream kernel-v0.7.0 commit the mirror records"
        );
        assert_eq!(
            manifest.compatibility.kernel_contracts.get("canonical_ir"),
            Some(&5),
            "{name}: built against protocol 0.7.0"
        );
        assert_eq!(manifest.compatibility.kernel_contracts.get("stream"), Some(&3), "{name}");
    }
}

/// The 0.88.1 round (south #364) makes the `OpenAI` Responses and Gemini usage rules public, which
/// moves `south-component-conformance` (0.82.0 → 0.82.1). Every guest links it, so each identity
/// published with 0.87.0, and again unchanged with 0.87.1 and 0.88.0, retires: every package takes
/// the Q47 patch. The round moves no runtime, contract or kernel tuple.
#[test]
fn public_usage_rules_retire_every_published_088_package_identity() {
    let rows: [RetiredIdentity<'_>; 41] = [
        ("embeddings-gemini", "1.1.35", "1.1.36", "0.77.0", &[("embeddings", 2)]),
        ("embeddings-openai-compatible", "1.0.38", "1.0.39", "0.77.0", &[("embeddings", 1)]),
        ("embeddings-vertex", "1.0.37", "1.0.38", "0.77.0", &[("embeddings", 1)]),
        ("image-azure", "1.1.5", "1.1.6", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-gemini", "1.1.5", "1.1.6", "0.81.0", &[("image", 1), ("media", 2)]),
        ("image-ideogram", "1.1.5", "1.1.6", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-minimax", "1.1.5", "1.1.6", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-openai-compatible", "1.1.5", "1.1.6", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-qwen", "1.2.5", "1.2.6", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-reve", "1.1.5", "1.1.6", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-stability", "1.1.5", "1.1.6", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-vertex", "1.1.5", "1.1.6", "0.81.0", &[("image", 1), ("media", 2)]),
        ("image-xai", "1.1.5", "1.1.6", "0.81.0", &[("image", 1), ("media", 1)]),
        ("provider-anthropic", "1.4.12", "1.4.13", "0.77.0", &[]),
        ("provider-anthropic-bedrock-invoke", "1.2.12", "1.2.13", "0.77.0", &[]),
        ("provider-bedrock-converse", "1.2.12", "1.2.13", "0.77.0", &[]),
        ("provider-bedrock-converse-bearer", "1.2.12", "1.2.13", "0.77.0", &[]),
        ("provider-gemini", "1.7.8", "1.7.9", "0.77.0", &[]),
        ("provider-kiro", "1.3.11", "1.3.12", "0.77.0", &[]),
        ("provider-openai-compatible", "2.14.3", "2.14.4", "0.83.0", &[]),
        ("provider-openai-responses", "1.7.1", "1.7.2", "0.77.0", &[]),
        ("provider-vertex", "1.4.8", "1.4.9", "0.77.0", &[]),
        ("speech-azure", "1.1.5", "1.1.6", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-elevenlabs", "1.1.5", "1.1.6", "0.81.0", &[("media", 3), ("speech", 1)]),
        ("speech-groq", "1.1.5", "1.1.6", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-mimo", "1.1.5", "1.1.6", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-minimax", "1.2.2", "1.2.3", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-openai-compatible", "1.3.5", "1.3.6", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-qwen", "1.4.0", "1.4.1", "0.87.0", &[("media", 1), ("speech", 1)]),
        ("speech-vertex", "1.3.0", "1.3.1", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-xai", "1.2.5", "1.2.6", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("task-bailian-v2", "0.33.5", "0.33.6", "0.81.0", &[("task", 7)]),
        ("task-byteplus-v2", "0.37.5", "0.37.6", "0.81.0", &[("task", 7)]),
        ("task-gemini-omni-v2", "0.3.5", "0.3.6", "0.81.0", &[("media", 1), ("task", 8)]),
        ("task-gmi-image-v2", "0.37.5", "0.37.6", "0.81.0", &[("task", 7)]),
        ("task-kling", "1.1.5", "1.1.6", "0.81.0", &[("task", 7)]),
        ("task-kling-v2", "0.33.5", "0.33.6", "0.81.0", &[("task", 7)]),
        ("task-minimax-v2", "0.34.5", "0.34.6", "0.81.0", &[("task", 7)]),
        ("task-veo-v2", "0.39.5", "0.39.6", "0.81.0", &[("task", 9)]),
        ("task-wan-image-v2", "0.36.5", "0.36.6", "0.81.0", &[("task", 7)]),
        ("task-xai-v2", "0.36.5", "0.36.6", "0.81.0", &[("task", 7)]),
    ];
    let shipped: BTreeSet<&str> = rows.iter().map(|row| row.0).collect();
    assert_eq!(
        shipped,
        BTreeSet::from(OFFICIAL_COMPONENTS),
        "every official package takes the round"
    );
    for (name, published, now, runtime, contracts) in rows {
        let manifest: ComponentManifestV1 = serde_json::from_str(
            &std::fs::read_to_string(
                repo_root().join("components").join(name).join("manifest.json"),
            )
            .unwrap(),
        )
        .unwrap();
        assert_ne!(
            manifest.version, published,
            "{name} reused its identity published with 0.87.0, 0.87.1 and 0.88.0"
        );
        assert_ne!(manifest.version, now, "{name} reused its identity published with 0.88.1");
        assert_eq!(
            manifest.compatibility.south_runtime, runtime,
            "{name}: the round moves no runtime"
        );
        let contracts: std::collections::BTreeMap<String, u32> =
            contracts.iter().map(|(world, version)| ((*world).to_owned(), *version)).collect();
        assert_eq!(manifest.compatibility.contracts, contracts, "{name}");
        assert_eq!(
            manifest.compatibility.ir_schema_id, "token-station-protocol@0.7.0/v0.6.0",
            "{name}"
        );
        assert_eq!(manifest.compatibility.kernel_version, "0.6.0", "{name}");
        assert_eq!(
            manifest.compatibility.kernel_revision, "a04925518b95c6557374252db7fbe7f026688bde",
            "{name}: the upstream kernel-v0.7.0 commit the mirror records"
        );
        assert_eq!(
            manifest.compatibility.kernel_contracts.get("canonical_ir"),
            Some(&5),
            "{name}: built against protocol 0.7.0"
        );
        assert_eq!(manifest.compatibility.kernel_contracts.get("stream"), Some(&3), "{name}");
    }
}

/// The structured-output round (record `2026-11-30-gemini-structured-output.md` §7) sends Gemini
/// and Vertex structured output as `responseMimeType` and `responseJsonSchema`, which moves
/// `south-component-conformance` (0.82.1 → 0.82.2). Every guest links it, so each identity
/// published with 0.88.1 retires: `provider-gemini` and `provider-vertex` take the minor for the
/// `json_schema` capability they now declare, and every other package takes the Q47 patch. The
/// round moves no runtime, contract or kernel tuple.
#[test]
fn structured_output_retires_every_published_0881_package_identity() {
    let rows: [RetiredIdentity<'_>; 41] = [
        ("embeddings-gemini", "1.1.36", "1.1.37", "0.77.0", &[("embeddings", 2)]),
        ("embeddings-openai-compatible", "1.0.39", "1.0.40", "0.77.0", &[("embeddings", 1)]),
        ("embeddings-vertex", "1.0.38", "1.0.39", "0.77.0", &[("embeddings", 1)]),
        ("image-azure", "1.1.6", "1.1.7", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-gemini", "1.1.6", "1.1.7", "0.81.0", &[("image", 1), ("media", 2)]),
        ("image-ideogram", "1.1.6", "1.1.7", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-minimax", "1.1.6", "1.1.7", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-openai-compatible", "1.1.6", "1.1.7", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-qwen", "1.2.6", "1.2.7", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-reve", "1.1.6", "1.1.7", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-stability", "1.1.6", "1.1.7", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-vertex", "1.1.6", "1.1.7", "0.81.0", &[("image", 1), ("media", 2)]),
        ("image-xai", "1.1.6", "1.1.7", "0.81.0", &[("image", 1), ("media", 1)]),
        ("provider-anthropic", "1.4.13", "1.4.14", "0.77.0", &[]),
        ("provider-anthropic-bedrock-invoke", "1.2.13", "1.2.14", "0.77.0", &[]),
        ("provider-bedrock-converse", "1.2.13", "1.2.14", "0.77.0", &[]),
        ("provider-bedrock-converse-bearer", "1.2.13", "1.2.14", "0.77.0", &[]),
        ("provider-gemini", "1.7.9", "1.8.0", "0.77.0", &[]),
        ("provider-kiro", "1.3.12", "1.3.13", "0.77.0", &[]),
        ("provider-openai-compatible", "2.14.4", "2.14.5", "0.83.0", &[]),
        ("provider-openai-responses", "1.7.2", "1.7.3", "0.77.0", &[]),
        ("provider-vertex", "1.4.9", "1.5.0", "0.77.0", &[]),
        ("speech-azure", "1.1.6", "1.1.7", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-elevenlabs", "1.1.6", "1.1.7", "0.81.0", &[("media", 3), ("speech", 1)]),
        ("speech-groq", "1.1.6", "1.1.7", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-mimo", "1.1.6", "1.1.7", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-minimax", "1.2.3", "1.2.4", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-openai-compatible", "1.3.6", "1.3.7", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-qwen", "1.4.1", "1.4.2", "0.87.0", &[("media", 1), ("speech", 1)]),
        ("speech-vertex", "1.3.1", "1.3.2", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-xai", "1.2.6", "1.2.7", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("task-bailian-v2", "0.33.6", "0.33.7", "0.81.0", &[("task", 7)]),
        ("task-byteplus-v2", "0.37.6", "0.37.7", "0.81.0", &[("task", 7)]),
        ("task-gemini-omni-v2", "0.3.6", "0.3.7", "0.81.0", &[("media", 1), ("task", 8)]),
        ("task-gmi-image-v2", "0.37.6", "0.37.7", "0.81.0", &[("task", 7)]),
        ("task-kling", "1.1.6", "1.1.7", "0.81.0", &[("task", 7)]),
        ("task-kling-v2", "0.33.6", "0.33.7", "0.81.0", &[("task", 7)]),
        ("task-minimax-v2", "0.34.6", "0.34.7", "0.81.0", &[("task", 7)]),
        ("task-veo-v2", "0.39.6", "0.39.7", "0.81.0", &[("task", 9)]),
        ("task-wan-image-v2", "0.36.6", "0.36.7", "0.81.0", &[("task", 7)]),
        ("task-xai-v2", "0.36.6", "0.36.7", "0.81.0", &[("task", 7)]),
    ];
    let shipped: BTreeSet<&str> = rows.iter().map(|row| row.0).collect();
    assert_eq!(
        shipped,
        BTreeSet::from(OFFICIAL_COMPONENTS),
        "every official package takes the round"
    );
    for (name, published, now, runtime, contracts) in rows {
        let manifest: ComponentManifestV1 = serde_json::from_str(
            &std::fs::read_to_string(
                repo_root().join("components").join(name).join("manifest.json"),
            )
            .unwrap(),
        )
        .unwrap();
        assert_ne!(manifest.version, published, "{name} reused its identity published with 0.88.1");
        assert_ne!(
            manifest.version, now,
            "{name} reused its identity published with 0.89.0 and 0.90.0"
        );
        assert_eq!(
            manifest.compatibility.south_runtime, runtime,
            "{name}: the round moves no runtime"
        );
        let contracts: std::collections::BTreeMap<String, u32> =
            contracts.iter().map(|(world, version)| ((*world).to_owned(), *version)).collect();
        assert_eq!(manifest.compatibility.contracts, contracts, "{name}");
        assert_eq!(
            manifest.compatibility.ir_schema_id, "token-station-protocol@0.7.0/v0.6.0",
            "{name}"
        );
        assert_eq!(manifest.compatibility.kernel_version, "0.6.0", "{name}");
        assert_eq!(
            manifest.compatibility.kernel_revision, "a04925518b95c6557374252db7fbe7f026688bde",
            "{name}: the upstream kernel-v0.7.0 commit the mirror records"
        );
        assert_eq!(
            manifest.compatibility.kernel_contracts.get("canonical_ir"),
            Some(&5),
            "{name}: built against protocol 0.7.0"
        );
        assert_eq!(manifest.compatibility.kernel_contracts.get("stream"), Some(&3), "{name}");
    }
}

/// The tool-schema round (record `2026-12-04-gemini-tool-parameter-schemas.md` D7) sends a Gemini or
/// Vertex tool schema the typed `Schema` cannot hold as `parametersJsonSchema`, which moves
/// `south-component-conformance` (0.82.2 → 0.82.3). Every guest links it, so each identity
/// published with 0.89.0 (and again with 0.90.0, which moved no package) retires: every package,
/// `provider-gemini` and `provider-vertex` included, takes the patch, since no capability changes.
/// The round moves no runtime, contract or kernel tuple.
#[test]
fn tool_parameter_schemas_retire_every_published_0890_package_identity() {
    let rows: [RetiredIdentity<'_>; 41] = [
        ("embeddings-gemini", "1.1.37", "1.1.38", "0.77.0", &[("embeddings", 2)]),
        ("embeddings-openai-compatible", "1.0.40", "1.0.41", "0.77.0", &[("embeddings", 1)]),
        ("embeddings-vertex", "1.0.39", "1.0.40", "0.77.0", &[("embeddings", 1)]),
        ("image-azure", "1.1.7", "1.1.8", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-gemini", "1.1.7", "1.1.8", "0.81.0", &[("image", 1), ("media", 2)]),
        ("image-ideogram", "1.1.7", "1.1.8", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-minimax", "1.1.7", "1.1.8", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-openai-compatible", "1.1.7", "1.1.8", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-qwen", "1.2.7", "1.2.8", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-reve", "1.1.7", "1.1.8", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-stability", "1.1.7", "1.1.8", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-vertex", "1.1.7", "1.1.8", "0.81.0", &[("image", 1), ("media", 2)]),
        ("image-xai", "1.1.7", "1.1.8", "0.81.0", &[("image", 1), ("media", 1)]),
        ("provider-anthropic", "1.4.14", "1.4.15", "0.77.0", &[]),
        ("provider-anthropic-bedrock-invoke", "1.2.14", "1.2.15", "0.77.0", &[]),
        ("provider-bedrock-converse", "1.2.14", "1.2.15", "0.77.0", &[]),
        ("provider-bedrock-converse-bearer", "1.2.14", "1.2.15", "0.77.0", &[]),
        ("provider-gemini", "1.8.0", "1.8.1", "0.77.0", &[]),
        ("provider-kiro", "1.3.13", "1.3.14", "0.77.0", &[]),
        ("provider-openai-compatible", "2.14.5", "2.14.6", "0.83.0", &[]),
        ("provider-openai-responses", "1.7.3", "1.7.4", "0.77.0", &[]),
        ("provider-vertex", "1.5.0", "1.5.1", "0.77.0", &[]),
        ("speech-azure", "1.1.7", "1.1.8", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-elevenlabs", "1.1.7", "1.1.8", "0.81.0", &[("media", 3), ("speech", 1)]),
        ("speech-groq", "1.1.7", "1.1.8", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-mimo", "1.1.7", "1.1.8", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-minimax", "1.2.4", "1.2.5", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-openai-compatible", "1.3.7", "1.3.8", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-qwen", "1.4.2", "1.4.3", "0.87.0", &[("media", 1), ("speech", 1)]),
        ("speech-vertex", "1.3.2", "1.3.3", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-xai", "1.2.7", "1.2.8", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("task-bailian-v2", "0.33.7", "0.33.8", "0.81.0", &[("task", 7)]),
        ("task-byteplus-v2", "0.37.7", "0.37.8", "0.81.0", &[("task", 7)]),
        ("task-gemini-omni-v2", "0.3.7", "0.3.8", "0.81.0", &[("media", 1), ("task", 8)]),
        ("task-gmi-image-v2", "0.37.7", "0.37.8", "0.81.0", &[("task", 7)]),
        ("task-kling", "1.1.7", "1.1.8", "0.81.0", &[("task", 7)]),
        ("task-kling-v2", "0.33.7", "0.33.8", "0.81.0", &[("task", 7)]),
        ("task-minimax-v2", "0.34.7", "0.34.8", "0.81.0", &[("task", 7)]),
        ("task-veo-v2", "0.39.7", "0.39.8", "0.81.0", &[("task", 9)]),
        ("task-wan-image-v2", "0.36.7", "0.36.8", "0.81.0", &[("task", 7)]),
        ("task-xai-v2", "0.36.7", "0.36.8", "0.81.0", &[("task", 7)]),
    ];
    let shipped: BTreeSet<&str> = rows.iter().map(|row| row.0).collect();
    assert_eq!(
        shipped,
        BTreeSet::from(OFFICIAL_COMPONENTS),
        "every official package takes the round"
    );
    for (name, published, now, runtime, contracts) in rows {
        let manifest: ComponentManifestV1 = serde_json::from_str(
            &std::fs::read_to_string(
                repo_root().join("components").join(name).join("manifest.json"),
            )
            .unwrap(),
        )
        .unwrap();
        assert_ne!(
            manifest.version, published,
            "{name} reused its identity published with 0.89.0 and 0.90.0"
        );
        assert_ne!(manifest.version, now, "{name} reused its identity published with 0.91.0");
        assert_eq!(
            manifest.compatibility.south_runtime, runtime,
            "{name}: the round moves no runtime"
        );
        let contracts: std::collections::BTreeMap<String, u32> =
            contracts.iter().map(|(world, version)| ((*world).to_owned(), *version)).collect();
        assert_eq!(manifest.compatibility.contracts, contracts, "{name}");
        assert_eq!(
            manifest.compatibility.ir_schema_id, "token-station-protocol@0.7.0/v0.6.0",
            "{name}"
        );
        assert_eq!(manifest.compatibility.kernel_version, "0.6.0", "{name}");
        assert_eq!(
            manifest.compatibility.kernel_revision, "a04925518b95c6557374252db7fbe7f026688bde",
            "{name}: the upstream kernel-v0.7.0 commit the mirror records"
        );
        assert_eq!(
            manifest.compatibility.kernel_contracts.get("canonical_ir"),
            Some(&5),
            "{name}: built against protocol 0.7.0"
        );
        assert_eq!(manifest.compatibility.kernel_contracts.get("stream"), Some(&3), "{name}");
    }
}

/// The toolchain round (release record `2026-12-05-release-0.92.0.md`) builds every guest with rustc
/// 1.97 (wasmtime 51 needs it), and rustc records its version in each component's `producers`
/// section, so every `component.wasm` changes. Each identity published with 0.91.0 retires: every
/// package takes the patch, since no capability changes. The round moves no runtime, contract or
/// kernel tuple.
#[test]
fn toolchain_197_retires_every_published_0910_package_identity() {
    let rows: [RetiredIdentity<'_>; 41] = [
        ("embeddings-gemini", "1.1.38", "1.1.39", "0.77.0", &[("embeddings", 2)]),
        ("embeddings-openai-compatible", "1.0.41", "1.0.42", "0.77.0", &[("embeddings", 1)]),
        ("embeddings-vertex", "1.0.40", "1.0.41", "0.77.0", &[("embeddings", 1)]),
        ("image-azure", "1.1.8", "1.1.9", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-gemini", "1.1.8", "1.1.9", "0.81.0", &[("image", 1), ("media", 2)]),
        ("image-ideogram", "1.1.8", "1.1.9", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-minimax", "1.1.8", "1.1.9", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-openai-compatible", "1.1.8", "1.1.9", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-qwen", "1.2.8", "1.2.9", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-reve", "1.1.8", "1.1.9", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-stability", "1.1.8", "1.1.9", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-vertex", "1.1.8", "1.1.9", "0.81.0", &[("image", 1), ("media", 2)]),
        ("image-xai", "1.1.8", "1.1.9", "0.81.0", &[("image", 1), ("media", 1)]),
        ("provider-anthropic-bedrock-invoke", "1.2.15", "1.2.16", "0.77.0", &[]),
        ("provider-anthropic", "1.4.15", "1.4.16", "0.77.0", &[]),
        ("provider-bedrock-converse-bearer", "1.2.15", "1.2.16", "0.77.0", &[]),
        ("provider-bedrock-converse", "1.2.15", "1.2.16", "0.77.0", &[]),
        ("provider-gemini", "1.8.1", "1.8.2", "0.77.0", &[]),
        ("provider-kiro", "1.3.14", "1.3.15", "0.77.0", &[]),
        ("provider-openai-compatible", "2.14.6", "2.14.7", "0.83.0", &[]),
        ("provider-openai-responses", "1.7.4", "1.7.5", "0.77.0", &[]),
        ("provider-vertex", "1.5.1", "1.5.2", "0.77.0", &[]),
        ("speech-azure", "1.1.8", "1.1.9", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-elevenlabs", "1.1.8", "1.1.9", "0.81.0", &[("media", 3), ("speech", 1)]),
        ("speech-groq", "1.1.8", "1.1.9", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-mimo", "1.1.8", "1.1.9", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-minimax", "1.2.5", "1.2.6", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-openai-compatible", "1.3.8", "1.3.9", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-qwen", "1.4.3", "1.4.4", "0.87.0", &[("media", 1), ("speech", 1)]),
        ("speech-vertex", "1.3.3", "1.3.4", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-xai", "1.2.8", "1.2.9", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("task-bailian-v2", "0.33.8", "0.33.9", "0.81.0", &[("task", 7)]),
        ("task-byteplus-v2", "0.37.8", "0.37.9", "0.81.0", &[("task", 7)]),
        ("task-gemini-omni-v2", "0.3.8", "0.3.9", "0.81.0", &[("media", 1), ("task", 8)]),
        ("task-gmi-image-v2", "0.37.8", "0.37.9", "0.81.0", &[("task", 7)]),
        ("task-kling-v2", "0.33.8", "0.33.9", "0.81.0", &[("task", 7)]),
        ("task-kling", "1.1.8", "1.1.9", "0.81.0", &[("task", 7)]),
        ("task-minimax-v2", "0.34.8", "0.34.9", "0.81.0", &[("task", 7)]),
        ("task-veo-v2", "0.39.8", "0.39.9", "0.81.0", &[("task", 9)]),
        ("task-wan-image-v2", "0.36.8", "0.36.9", "0.81.0", &[("task", 7)]),
        ("task-xai-v2", "0.36.8", "0.36.9", "0.81.0", &[("task", 7)]),
    ];
    let shipped: BTreeSet<&str> = rows.iter().map(|row| row.0).collect();
    assert_eq!(
        shipped,
        BTreeSet::from(OFFICIAL_COMPONENTS),
        "every official package takes the round"
    );
    for (name, published, now, runtime, contracts) in rows {
        let manifest: ComponentManifestV1 = serde_json::from_str(
            &std::fs::read_to_string(
                repo_root().join("components").join(name).join("manifest.json"),
            )
            .unwrap(),
        )
        .unwrap();
        assert_ne!(manifest.version, published, "{name} reused its identity published with 0.91.0");
        assert_ne!(manifest.version, now, "{name} reused its identity published with 0.92.0");
        assert_eq!(
            manifest.compatibility.south_runtime, runtime,
            "{name}: the round moves no runtime"
        );
        let contracts: std::collections::BTreeMap<String, u32> =
            contracts.iter().map(|(world, version)| ((*world).to_owned(), *version)).collect();
        assert_eq!(manifest.compatibility.contracts, contracts, "{name}");
        assert_eq!(
            manifest.compatibility.ir_schema_id, "token-station-protocol@0.7.0/v0.6.0",
            "{name}"
        );
        assert_eq!(manifest.compatibility.kernel_version, "0.6.0", "{name}");
        assert_eq!(
            manifest.compatibility.kernel_revision, "a04925518b95c6557374252db7fbe7f026688bde",
            "{name}: the upstream kernel-v0.7.0 commit the mirror records"
        );
        assert_eq!(
            manifest.compatibility.kernel_contracts.get("canonical_ir"),
            Some(&5),
            "{name}: built against protocol 0.7.0"
        );
        assert_eq!(manifest.compatibility.kernel_contracts.get("stream"), Some(&3), "{name}");
    }
}

/// The blocked-prompt round (design record `2026-12-07-gemini-blocked-prompt.md`) edits
/// `south-component-conformance` (0.82.4 -> 0.82.5) and `south-provider-api`'s WIT (0.66.0 -> 0.66.1),
/// which every guest links, so every `component.wasm` changes. Each identity published with 0.92.0
/// retires: every package takes the patch, `provider-gemini` and `provider-vertex` included, since
/// no package gains or loses a capability. The round moves no runtime, contract or kernel tuple.
#[test]
fn blocked_prompt_retires_every_published_0920_package_identity() {
    let rows: [RetiredIdentity<'_>; 41] = [
        ("embeddings-gemini", "1.1.39", "1.1.40", "0.77.0", &[("embeddings", 2)]),
        ("embeddings-openai-compatible", "1.0.42", "1.0.43", "0.77.0", &[("embeddings", 1)]),
        ("embeddings-vertex", "1.0.41", "1.0.42", "0.77.0", &[("embeddings", 1)]),
        ("image-azure", "1.1.9", "1.1.10", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-gemini", "1.1.9", "1.1.10", "0.81.0", &[("image", 1), ("media", 2)]),
        ("image-ideogram", "1.1.9", "1.1.10", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-minimax", "1.1.9", "1.1.10", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-openai-compatible", "1.1.9", "1.1.10", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-qwen", "1.2.9", "1.2.10", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-reve", "1.1.9", "1.1.10", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-stability", "1.1.9", "1.1.10", "0.81.0", &[("image", 1), ("media", 1)]),
        ("image-vertex", "1.1.9", "1.1.10", "0.81.0", &[("image", 1), ("media", 2)]),
        ("image-xai", "1.1.9", "1.1.10", "0.81.0", &[("image", 1), ("media", 1)]),
        ("provider-anthropic-bedrock-invoke", "1.2.16", "1.2.17", "0.77.0", &[]),
        ("provider-anthropic", "1.4.16", "1.4.17", "0.77.0", &[]),
        ("provider-bedrock-converse-bearer", "1.2.16", "1.2.17", "0.77.0", &[]),
        ("provider-bedrock-converse", "1.2.16", "1.2.17", "0.77.0", &[]),
        ("provider-gemini", "1.8.2", "1.8.3", "0.77.0", &[]),
        ("provider-kiro", "1.3.15", "1.3.16", "0.77.0", &[]),
        ("provider-openai-compatible", "2.14.7", "2.14.8", "0.83.0", &[]),
        ("provider-openai-responses", "1.7.5", "1.7.6", "0.77.0", &[]),
        ("provider-vertex", "1.5.2", "1.5.3", "0.77.0", &[]),
        ("speech-azure", "1.1.9", "1.1.10", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-elevenlabs", "1.1.9", "1.1.10", "0.81.0", &[("media", 3), ("speech", 1)]),
        ("speech-groq", "1.1.9", "1.1.10", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-mimo", "1.1.9", "1.1.10", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-minimax", "1.2.6", "1.2.7", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-openai-compatible", "1.3.9", "1.3.10", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-qwen", "1.4.4", "1.4.5", "0.87.0", &[("media", 1), ("speech", 1)]),
        ("speech-vertex", "1.3.4", "1.3.5", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("speech-xai", "1.2.9", "1.2.10", "0.81.0", &[("media", 1), ("speech", 1)]),
        ("task-bailian-v2", "0.33.9", "0.33.10", "0.81.0", &[("task", 7)]),
        ("task-byteplus-v2", "0.37.9", "0.37.10", "0.81.0", &[("task", 7)]),
        ("task-gemini-omni-v2", "0.3.9", "0.3.10", "0.81.0", &[("media", 1), ("task", 8)]),
        ("task-gmi-image-v2", "0.37.9", "0.37.10", "0.81.0", &[("task", 7)]),
        ("task-kling-v2", "0.33.9", "0.33.10", "0.81.0", &[("task", 7)]),
        ("task-kling", "1.1.9", "1.1.10", "0.81.0", &[("task", 7)]),
        ("task-minimax-v2", "0.34.9", "0.34.10", "0.81.0", &[("task", 7)]),
        ("task-veo-v2", "0.39.9", "0.39.10", "0.81.0", &[("task", 9)]),
        ("task-wan-image-v2", "0.36.9", "0.36.10", "0.81.0", &[("task", 7)]),
        ("task-xai-v2", "0.36.9", "0.36.10", "0.81.0", &[("task", 7)]),
    ];
    let shipped: BTreeSet<&str> = rows.iter().map(|row| row.0).collect();
    assert_eq!(
        shipped,
        BTreeSet::from(OFFICIAL_COMPONENTS),
        "every official package takes the round"
    );
    for (name, published, now, runtime, contracts) in rows {
        let manifest: ComponentManifestV1 = serde_json::from_str(
            &std::fs::read_to_string(
                repo_root().join("components").join(name).join("manifest.json"),
            )
            .unwrap(),
        )
        .unwrap();
        assert_ne!(manifest.version, published, "{name} reused its identity published with 0.92.0");
        assert_eq!(manifest.version, now, "{name}");
        assert_eq!(
            manifest.compatibility.south_runtime, runtime,
            "{name}: the round moves no runtime"
        );
        let contracts: std::collections::BTreeMap<String, u32> =
            contracts.iter().map(|(world, version)| ((*world).to_owned(), *version)).collect();
        assert_eq!(manifest.compatibility.contracts, contracts, "{name}");
        assert_eq!(
            manifest.compatibility.ir_schema_id, "token-station-protocol@0.7.0/v0.6.0",
            "{name}"
        );
        assert_eq!(manifest.compatibility.kernel_version, "0.6.0", "{name}");
        assert_eq!(
            manifest.compatibility.kernel_revision, "a04925518b95c6557374252db7fbe7f026688bde",
            "{name}: the upstream kernel-v0.7.0 commit the mirror records"
        );
        assert_eq!(
            manifest.compatibility.kernel_contracts.get("canonical_ir"),
            Some(&5),
            "{name}: built against protocol 0.7.0"
        );
        assert_eq!(manifest.compatibility.kernel_contracts.get("stream"), Some(&3), "{name}");
    }
}
