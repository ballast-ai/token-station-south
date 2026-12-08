#!/usr/bin/env python3
"""Stage the validated component artifact of the tagged commit's main CI run."""

from __future__ import annotations

import argparse
import json
import re
import subprocess
import sys
import tarfile
import tempfile
import zipfile
from io import BytesIO
from pathlib import Path

from release_index import INDEX_FILE, ReleaseIndexError, generate, render, sha256_hex


def api_pages(endpoint: str) -> list[dict]:
    return json.loads(subprocess.check_output(["gh", "api", "--paginate", "--slurp", endpoint], timeout=90))


def find_candidate(repository: str, sha: str) -> tuple[int, int, int, str]:
    workflow = "ci.yml"
    endpoint = f"repos/{repository}/actions/workflows/{workflow}/runs?branch=main&event=push&head_sha={sha}"
    matching = [
        run
        for page in api_pages(endpoint)
        for run in page["workflow_runs"]
        if run["path"] == f".github/workflows/{workflow}"
        and run["repository"]["full_name"] == repository
        and run["head_repository"]["full_name"] == repository
        and run["head_branch"] == "main"
        and run["head_sha"] == sha
        and run["event"] == "push"
        and run["status"] == "completed"
        and run["conclusion"] == "success"
    ]
    if not matching:
        raise ReleaseIndexError(f"no successful main CI for {sha}; wait for that commit's full CI, then retry Release")
    run = max(matching, key=lambda item: item["id"])
    run_id, attempt = run["id"], run["run_attempt"]
    name = f"south-release-{sha}-{attempt}"
    artifacts = [
        artifact
        for page in api_pages(f"repos/{repository}/actions/runs/{run_id}/artifacts")
        for artifact in page["artifacts"]
        if artifact["name"] == name
    ]
    if len(artifacts) != 1 or artifacts[0]["expired"] is not False:
        raise ReleaseIndexError(
            f"run {run_id} attempt {attempt} needs one unexpired artifact {name}; "
            "re-run all jobs if this commit supports artifact upload, or release a commit that does"
        )
    artifact = artifacts[0]
    digest = artifact.get("digest")
    if not isinstance(digest, str) or not re.fullmatch(r"sha256:[0-9a-f]{64}", digest):
        raise ReleaseIndexError(f"artifact {artifact['id']} has no valid SHA-256 digest")
    return run_id, attempt, artifact["id"], digest


def verify_and_stage(payload: bytes, digest: str, dist: Path, tag: str) -> None:
    if f"sha256:{sha256_hex(payload)}" != digest:
        raise ReleaseIndexError("CI artifact ZIP digest does not match GitHub Actions metadata")
    if dist.exists():
        raise ReleaseIndexError(f"release directory already exists: {dist}")
    with tempfile.TemporaryDirectory(prefix=f".{dist.name}-", dir=dist.parent) as temporary:
        staged = Path(temporary)
        names = set()
        with zipfile.ZipFile(BytesIO(payload)) as archive:
            for member in archive.infolist():
                name = member.filename
                if not name or name in {".", ".."} or "/" in name or "\\" in name or name in names:
                    raise ReleaseIndexError(f"invalid or duplicate CI artifact asset: {name!r}")
                names.add(name)
                (staged / name).write_bytes(archive.read(member))

        index = generate(
            staged, Path("components"), tag, Path("Cargo.toml"), Path("compatibility.json"),
            require_gate2_reports=True,
        )
        if INDEX_FILE not in names or (staged / INDEX_FILE).read_bytes() != render(index).encode("utf-8"):
            raise ReleaseIndexError("CI artifact release index differs from the index verified against the tag tree")
        expected = {INDEX_FILE}
        for package in index["packages"]:
            expected.update((package["archive"], package["gate2_report"]))
        expected.update(catalog["file"] for catalog in index["catalogs"])
        if names != expected:
            raise ReleaseIndexError(f"unknown CI artifact assets: {sorted(names - expected)}")
        staged.rename(dist)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--repository", required=True)
    parser.add_argument("--sha", required=True, help="the full commit SHA referenced by the release tag")
    parser.add_argument("--tag", required=True)
    parser.add_argument("--dist", type=Path, required=True)
    args = parser.parse_args()
    if not re.fullmatch(r"[0-9a-f]{40}", args.sha):
        parser.error("--sha must be a full Git commit SHA")
    try:
        run, attempt, artifact, digest = find_candidate(args.repository, args.sha)
        print(f"tag {args.tag} commit {args.sha}: CI run {run} attempt {attempt}, artifact {artifact}, {digest}", flush=True)
        payload = subprocess.check_output(
            ["gh", "api", f"repos/{args.repository}/actions/artifacts/{artifact}/zip"], timeout=90,
        )
        verify_and_stage(payload, digest, args.dist, args.tag)
    except (ReleaseIndexError, OSError, subprocess.SubprocessError, ValueError, zipfile.BadZipFile, tarfile.TarError) as error:
        print(f"error: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
