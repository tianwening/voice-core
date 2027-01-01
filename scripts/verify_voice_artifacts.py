#!/usr/bin/env python3
"""Preflight verification for shared voice-artifacts assets."""
from __future__ import annotations

import argparse
import hashlib
import io
import json
import tarfile
from pathlib import Path

RUNTIME_API_VERSION = 1
MODEL_MANIFEST_SCHEMA = 2
DEFAULT_REQUIRED_MODELS = ("localx",)


def sha256_file(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for chunk in iter(lambda: handle.read(1 << 20), b""):
            digest.update(chunk)
    return digest.hexdigest()


def validate_sha256(value: str, label: str) -> None:
    if len(value) != 64 or any(character not in "0123456789abcdefABCDEF" for character in value):
        raise ValueError(f"{label} is not a valid SHA-256 digest")


def safe_member_name(name: str) -> str:
    normalized = name
    while normalized.startswith("./"):
        normalized = normalized[2:]
    parts = Path(normalized).parts
    if not normalized or normalized == "." or normalized.startswith("/") or ".." in parts:
        raise ValueError(f"unsafe archive member: {name}")
    return normalized


def verify_runtime_archive(path: Path, platform: str) -> None:
    helper_suffix = "sherpa-helper.exe" if platform.startswith("windows-") else "sherpa-helper"
    helper_alt = "voice-helper.exe" if platform.startswith("windows-") else "voice-helper"
    with tarfile.open(path, mode="r:gz") as archive:
        members = {
            safe_member_name(member.name)
            for member in archive.getmembers()
            if member.isfile()
        }
    has_helper = any(
        name == helper_alt or name.endswith(helper_suffix)
        for name in members
    )
    if not has_helper:
        raise ValueError(f"{path.name} is missing the helper binary for {platform}")
    for required in ("wetext/zh/itn/tagger.fst", "wetext/zh/itn/verbalizer.fst"):
        if required not in members:
            raise ValueError(f"{path.name} is missing {required}")


def verify_runtime_manifest(directory: Path) -> dict:
    manifest_path = directory / "runtime-manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    if not str(manifest.get("version", "")).strip():
        raise ValueError("runtime manifest version is empty")
    if manifest.get("api_version") != RUNTIME_API_VERSION:
        raise ValueError("runtime manifest api_version is not supported")
    platforms = manifest.get("platforms")
    if not isinstance(platforms, dict) or not platforms:
        raise ValueError("runtime manifest has no platform assets")
    for platform, asset in sorted(platforms.items()):
        url = asset.get("url", "")
        if not url.startswith("https://"):
            raise ValueError(f"{platform} runtime URL must use https")
        archive_name = url.rsplit("/", 1)[-1]
        archive_path = directory / archive_name
        if not archive_path.is_file():
            raise ValueError(f"missing runtime archive: {archive_name}")
        if archive_path.stat().st_size != asset.get("size"):
            raise ValueError(f"runtime archive size mismatch: {archive_name}")
        validate_sha256(str(asset.get("sha256", "")), f"{archive_name} sha256")
        if sha256_file(archive_path).lower() != asset["sha256"].lower():
            raise ValueError(f"runtime archive checksum mismatch: {archive_name}")
        signature_path = Path(f"{archive_path}.sig")
        if not signature_path.is_file() or not signature_path.read_text(encoding="utf-8").strip():
            raise ValueError(f"missing runtime archive signature: {signature_path.name}")
        if signature_path.read_text(encoding="utf-8").strip() != str(asset.get("sig", "")).strip():
            raise ValueError(f"runtime manifest signature mismatch: {platform}")
        verify_runtime_archive(archive_path, platform)
    return manifest


def verify_model_manifest(directory: Path, required_models: tuple[str, ...]) -> dict:
    manifest_path = directory / "model-manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    if manifest.get("schema") != MODEL_MANIFEST_SCHEMA:
        raise ValueError("model manifest schema is not supported")
    signature_path = Path(f"{manifest_path}.sig")
    if not signature_path.is_file() or not signature_path.read_text(encoding="utf-8").strip():
        raise ValueError("missing model manifest signature")
    models = manifest.get("models")
    if not isinstance(models, dict):
        raise ValueError("model manifest has no models object")
    for model_id in required_models:
        release = models.get(model_id)
        if not isinstance(release, dict):
            raise ValueError(f"model manifest is missing required model: {model_id}")
        if int(release.get("version", 0)) <= 0:
            raise ValueError(f"{model_id} version must be positive")
        total_size = int(release.get("size", 0))
        chunk_size = int(release.get("chunk_size", 0))
        chunks = release.get("chunks")
        if total_size <= 0 or chunk_size <= 0 or not isinstance(chunks, list) or not chunks:
            raise ValueError(f"{model_id} has invalid size or chunk metadata")
        validate_sha256(str(release.get("sha256", "")), f"{model_id} sha256")
        expected_chunks = (total_size + chunk_size - 1) // chunk_size
        if len(chunks) != expected_chunks:
            raise ValueError(f"{model_id} chunk count does not match size")
        combined: list[Path] = []
        chunk_total = 0
        for index, name in enumerate(chunks):
            if "/" in name or "\\" in name or name in ("", ".", ".."):
                raise ValueError(f"{model_id} has an unsafe chunk name: {name}")
            chunk_path = directory / name
            if not chunk_path.is_file():
                raise ValueError(f"missing model chunk: {name}")
            actual_size = chunk_path.stat().st_size
            expected_size = chunk_size if index < len(chunks) - 1 else total_size - chunk_size * index
            if actual_size != expected_size:
                raise ValueError(f"model chunk size mismatch: {name}")
            combined.append(chunk_path)
            chunk_total += actual_size
        if chunk_total != total_size:
            raise ValueError(f"{model_id} total chunk size mismatch")
        digest = hashlib.sha256()
        for chunk_path in combined:
            with chunk_path.open("rb") as handle:
                for block in iter(lambda: handle.read(1 << 20), b""):
                    digest.update(block)
        if digest.hexdigest().lower() != release["sha256"].lower():
            raise ValueError(f"{model_id} combined checksum mismatch")
    return manifest


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "directory",
        type=Path,
        help="flat release directory or staging directory with runtime/ and model/",
    )
    parser.add_argument(
        "--model",
        action="append",
        default=[],
        help="model id that must be complete (default: localx)",
    )
    args = parser.parse_args(argv)
    required_models = tuple(args.model) if args.model else DEFAULT_REQUIRED_MODELS
    runtime_dir = (
        args.directory
        if (args.directory / "runtime-manifest.json").is_file()
        else args.directory / "runtime"
    )
    model_dir = (
        args.directory
        if (args.directory / "model-manifest.json").is_file()
        else args.directory / "model"
    )
    runtime = verify_runtime_manifest(runtime_dir)
    model = verify_model_manifest(model_dir, required_models)
    print(
        json.dumps(
            {
                "runtime_version": runtime["version"],
                "platforms": sorted(runtime["platforms"].keys()),
                "models": list(required_models),
                "model_schema": model["schema"],
            },
            ensure_ascii=False,
            sort_keys=True,
        )
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
