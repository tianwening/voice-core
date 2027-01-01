import hashlib
import importlib.util
import io
import json
import tarfile
import tempfile
import unittest
from pathlib import Path

SCRIPT = Path(__file__).resolve().parent / "verify_voice_artifacts.py"
SPEC = importlib.util.spec_from_file_location("verify_voice_artifacts", SCRIPT)
MOD = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(MOD)


def write_runtime_archive(path: Path, platform: str) -> None:
    helper = "voice-helper.exe" if platform.startswith("windows-") else "voice-helper"
    members = {
        helper: b"helper",
        "wetext/zh/itn/tagger.fst": b"tagger",
        "wetext/zh/itn/verbalizer.fst": b"verbalizer",
    }
    with tarfile.open(path, mode="w:gz") as archive:
        for name, data in members.items():
            info = tarfile.TarInfo(name)
            info.size = len(data)
            archive.addfile(info, io.BytesIO(data))


class VerifyVoiceArtifactsTests(unittest.TestCase):
    def create_fixture(self, root: Path):
        platforms = {}
        for platform in ("darwin-arm64", "windows-x64"):
            archive = root / f"voice-helper-1.0.0-{platform}.tar.gz"
            write_runtime_archive(archive, platform)
            signature = f"signature-{platform}\n"
            Path(f"{archive}.sig").write_text(signature, encoding="utf-8")
            platforms[platform] = {
                "url": f"https://example.invalid/voice-helper-1.0.0-{platform}.tar.gz",
                "size": archive.stat().st_size,
                "sha256": MOD.sha256_file(archive),
                "sig": signature.strip(),
            }
        (root / "runtime-manifest.json").write_text(
            json.dumps({"version": "1.0.0", "api_version": 1, "platforms": platforms}),
            encoding="utf-8",
        )
        chunk_data = [b"abc", b"def", b"g"]
        chunks = []
        for index, data in enumerate(chunk_data):
            name = f"localx.chunk{index:03d}"
            (root / name).write_bytes(data)
            chunks.append(name)
        (root / "model-manifest.json").write_text(
            json.dumps(
                {
                    "schema": 2,
                    "models": {
                        "localx": {
                            "version": 1,
                            "size": 7,
                            "sha256": hashlib.sha256(b"abcdefg").hexdigest(),
                            "chunk_size": 3,
                            "chunks": chunks,
                        }
                    },
                }
            ),
            encoding="utf-8",
        )
        (root / "model-manifest.json.sig").write_text("signature\n", encoding="utf-8")

    def test_valid_flat_release_directory_passes(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            self.create_fixture(root)
            self.assertEqual(MOD.main([str(root)]), 0)

    def test_tampered_archive_and_missing_chunk_fail(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            self.create_fixture(root)
            archive = root / "voice-helper-1.0.0-darwin-arm64.tar.gz"
            archive.write_bytes(archive.read_bytes() + b"x")
            with self.assertRaises(ValueError):
                MOD.main([str(root)])
            self.create_fixture(root)
            (root / "localx.chunk001").unlink()
            with self.assertRaises(ValueError):
                MOD.main([str(root)])

    def test_unsafe_archive_member_fails(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            self.create_fixture(root)
            archive_path = root / "voice-helper-1.0.0-darwin-arm64.tar.gz"
            with tarfile.open(archive_path, mode="w:gz") as archive:
                info = tarfile.TarInfo("../escape")
                info.size = 1
                archive.addfile(info, io.BytesIO(b"x"))
            with self.assertRaises(ValueError):
                MOD.verify_runtime_archive(archive_path, "darwin-arm64")

    def test_missing_signature_and_chunk_size_mismatch_fail(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            self.create_fixture(root)
            (root / "model-manifest.json.sig").unlink()
            with self.assertRaises(ValueError):
                MOD.main([str(root)])
            self.create_fixture(root)
            (root / "localx.chunk000").write_bytes(b"ab")
            with self.assertRaises(ValueError):
                MOD.main([str(root)])


if __name__ == "__main__":
    unittest.main()
