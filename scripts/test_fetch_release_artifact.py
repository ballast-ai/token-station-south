"""Tests for selecting and staging the tagged commit's CI artifact."""

import hashlib
import io
import os
import tempfile
import unittest
import zipfile
from pathlib import Path
from unittest.mock import patch

import fetch_release_artifact as release
from release_index import INDEX_FILE, ReleaseIndexError, render
from test_release_index import TAG, Workspace, provider_manifest

REPO = "ballast-ai/token-station-south"
SHA = "a" * 40
DIGEST = "sha256:" + "b" * 64


class CandidateTest(unittest.TestCase):
    def setUp(self):
        self.run = {
            "id": 15,
            "run_attempt": 2,
            "path": ".github/workflows/ci.yml",
            "repository": {"full_name": REPO},
            "head_repository": {"full_name": REPO},
            "head_branch": "main",
            "head_sha": SHA,
            "event": "push",
            "status": "completed",
            "conclusion": "success",
        }
        self.artifact = {
            "id": 30,
            "name": f"south-release-{SHA}-2",
            "expired": False,
            "digest": DIGEST,
        }

    def find(self, runs, artifacts):
        with patch.object(release, "api_pages", side_effect=[[{"workflow_runs": runs}], [{"artifacts": artifacts}]]):
            return release.find_candidate(REPO, SHA)

    def test_uses_most_recent_successful_run_and_its_exact_attempt(self):
        other = self.run | {"id": 14}
        stale = self.artifact | {"id": 29, "name": f"south-release-{SHA}-1"}
        with patch.object(release, "api_pages", side_effect=[
            [{"workflow_runs": [other]}, {"workflow_runs": [self.run]}],
            [{"artifacts": [stale]}, {"artifacts": [self.artifact]}],
        ]) as api:
            self.assertEqual(release.find_candidate(REPO, SHA), (15, 2, 30, DIGEST))
            self.assertIn("/runs/15/artifacts", api.call_args.args[0])

    def test_refuses_runs_outside_the_exact_successful_main_push(self):
        for change in (
            {"event": "pull_request"}, {"event": "schedule"}, {"head_branch": "release/0.43.0"},
            {"head_sha": "c" * 40}, {"path": ".github/workflows/release.yml"},
            {"repository": {"full_name": "fork/south"}}, {"head_repository": {"full_name": "fork/south"}},
            {"status": "in_progress", "conclusion": None}, {"conclusion": "failure"},
        ):
            with self.subTest(change=change), self.assertRaisesRegex(ReleaseIndexError, "successful main CI"):
                self.find([self.run | change], [self.artifact])

    def test_refuses_missing_expired_ambiguous_or_unverifiable_artifacts(self):
        for artifacts in (
            [],
            [self.artifact | {"name": f"south-release-{SHA}-1"}],
            [self.artifact | {"expired": True}],
            [self.artifact, self.artifact | {"id": 31}],
            [self.artifact | {"digest": None}],
        ):
            with self.subTest(artifacts=artifacts), self.assertRaisesRegex(ReleaseIndexError, "artifact"):
                self.find([self.run], artifacts)


class StageTest(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.ws = Workspace(Path(temporary.name))
        self.destination = self.ws.root / "release"
        manifest = provider_manifest()
        wasm = b"\0asm-tested"
        self.ws.add_report(manifest, self.ws.add(manifest, wasm), wasm)
        self.ws.add_catalog()
        index = self.ws.generate(require_gate2_reports=True)
        (self.ws.dist / INDEX_FILE).write_text(render(index), encoding="utf-8")
        self.files = {file.name: file.read_bytes() for file in self.ws.dist.iterdir()}
        cwd = Path.cwd()
        os.chdir(self.ws.root)
        self.addCleanup(os.chdir, cwd)

    def stage(self, files, digest=None):
        payload = io.BytesIO()
        with zipfile.ZipFile(payload, "w") as archive:
            for name, data in files.items():
                archive.writestr(name, data)
        data = payload.getvalue()
        release.verify_and_stage(data, digest or "sha256:" + hashlib.sha256(data).hexdigest(), self.destination, TAG)

    def test_preserves_every_asset_byte(self):
        self.stage(self.files)
        self.assertEqual({file.name: file.read_bytes() for file in self.destination.iterdir()}, self.files)

    def test_refuses_zip_digest_mismatch_before_creating_dist(self):
        with self.assertRaisesRegex(ReleaseIndexError, "ZIP digest"):
            self.stage(self.files, DIGEST)
        self.assertFalse(self.destination.exists())

    def test_refuses_missing_reports_even_with_a_valid_zip_digest(self):
        files = {name: data for name, data in self.files.items() if not name.endswith(".gate2.json")}
        with self.assertRaisesRegex(ReleaseIndexError, r"\.gate2\.json is missing"):
            self.stage(files)
        self.assertFalse(self.destination.exists())

    def test_refuses_an_index_that_disagrees_with_the_tag_tree(self):
        with self.assertRaisesRegex(ReleaseIndexError, "release index"):
            self.stage(self.files | {INDEX_FILE: b"{}\n"})
        self.assertFalse(self.destination.exists())

    def test_refuses_paths_and_assets_outside_the_release_layout(self):
        for name in ("../extra", "extra"):
            with self.subTest(name=name), self.assertRaisesRegex(ReleaseIndexError, "asset"):
                self.stage(self.files | {name: b"unexpected"})
            self.assertFalse(self.destination.exists())
