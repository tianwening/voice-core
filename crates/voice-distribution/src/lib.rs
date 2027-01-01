//! Shared, read-only contracts for voice runtime and model distributions.
//!
//! This crate owns manifest shapes and deterministic checks that consumers need
//! before they download or execute an artifact. It does not perform network
//! access, signature verification, installation, deletion, or UI work. Those
//! responsibilities remain in each consumer's runtime manager.

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs::File;
use std::io::Read;
use std::path::{Component, Path, PathBuf};

pub const RUNTIME_API_VERSION: u32 = 1;
pub const MODEL_MANIFEST_SCHEMA: u32 = 2;
pub const INSTALLED_MARKER: &str = "installed.json";
pub const X_ASR_MODEL_ID: &str = "localx";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModelDescriptor {
    pub id: &'static str,
    pub title: &'static str,
    pub language: &'static str,
    pub streaming: bool,
    pub offline_refine: bool,
    pub recommended: bool,
}

const MODELS: &[ModelDescriptor] = &[ModelDescriptor {
    id: X_ASR_MODEL_ID,
    title: "X-ASR",
    language: "中英双语",
    streaming: true,
    offline_refine: true,
    recommended: true,
}];

pub fn models() -> &'static [ModelDescriptor] {
    MODELS
}

pub fn model(id: &str) -> Option<&'static ModelDescriptor> {
    MODELS.iter().find(|item| item.id == id)
}

/// Files that must exist and be non-empty after a model pack is unpacked.
pub fn required_model_files(id: &str) -> Option<&'static [&'static str]> {
    match id {
        X_ASR_MODEL_ID => Some(&[
            "encoder.int8.onnx",
            "decoder.onnx",
            "joiner.int8.onnx",
            "encoder-epoch-99-avg-1.int8.onnx",
            "decoder-epoch-99-avg-1.onnx",
            "joiner-epoch-99-avg-1.int8.onnx",
            "tokens.txt",
            "bpe.model",
        ]),
        _ => None,
    }
}

pub fn platform_key() -> &'static str {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("macos", "aarch64") => "darwin-arm64",
        ("macos", "x86_64") => "darwin-x64",
        ("windows", "x86_64") => "windows-x64",
        ("android", "aarch64") => "android-arm64",
        ("android", "arm") => "android-armv7",
        ("android", "x86_64") => "android-x64",
        _ => "unsupported",
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct InstalledMarker {
    pub version: u32,
    pub sha256: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_id: Option<String>,
}

impl InstalledMarker {
    pub fn validate(&self) -> Result<()> {
        if self.version == 0 {
            bail!("installed marker version must be greater than zero");
        }
        validate_sha256(&self.sha256)?;
        if let Some(id) = &self.model_id {
            if model(id).is_none() {
                bail!("installed marker names an unsupported model: {id}");
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RuntimeManifest {
    pub version: String,
    pub api_version: u32,
    #[serde(default)]
    pub min_app_version: Option<String>,
    #[serde(default)]
    pub max_app_version: Option<String>,
    pub platforms: BTreeMap<String, RuntimeAsset>,
}

impl RuntimeManifest {
    pub fn parse(text: &str) -> Result<Self> {
        let manifest: Self =
            serde_json::from_str(text).context("voice runtime manifest is not valid JSON")?;
        manifest.validate()?;
        Ok(manifest)
    }

    pub fn validate(&self) -> Result<()> {
        if self.version.trim().is_empty() {
            bail!("runtime manifest version is empty");
        }
        if self.api_version != RUNTIME_API_VERSION {
            bail!(
                "runtime manifest api_version {} is not supported by consumer API {}",
                self.api_version,
                RUNTIME_API_VERSION
            );
        }
        if self.platforms.is_empty() {
            bail!("runtime manifest has no platform assets");
        }
        for (platform, asset) in &self.platforms {
            if platform.trim().is_empty() {
                bail!("runtime manifest contains an empty platform key");
            }
            asset
                .validate()
                .with_context(|| format!("invalid runtime asset for platform {platform}"))?;
        }
        Ok(())
    }

    pub fn asset_for(&self, platform: &str) -> Option<&RuntimeAsset> {
        self.platforms.get(platform)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RuntimeAsset {
    pub url: String,
    pub size: u64,
    pub sha256: String,
    pub sig: String,
}

impl RuntimeAsset {
    pub fn validate(&self) -> Result<()> {
        validate_https_url(&self.url)?;
        if self.size == 0 {
            bail!("runtime asset size must be greater than zero");
        }
        validate_sha256(&self.sha256)?;
        if self.sig.trim().is_empty() {
            bail!("runtime asset signature is empty");
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ModelManifest {
    pub schema: u32,
    pub models: BTreeMap<String, ModelRelease>,
}

impl ModelManifest {
    pub fn parse(text: &str) -> Result<Self> {
        let manifest: Self =
            serde_json::from_str(text).context("voice model manifest is not valid JSON")?;
        manifest.validate()?;
        Ok(manifest)
    }

    pub fn validate(&self) -> Result<()> {
        if self.schema != MODEL_MANIFEST_SCHEMA {
            bail!(
                "model manifest schema {} is not supported (expected {})",
                self.schema,
                MODEL_MANIFEST_SCHEMA
            );
        }
        if self.models.is_empty() {
            bail!("model manifest contains no model releases");
        }
        for (id, release) in &self.models {
            if model(id).is_none() {
                // Consumers ignore models they do not support so new models can
                // be published without forcing an application update.
                continue;
            }
            release
                .validate()
                .with_context(|| format!("invalid model release {id}"))?;
        }
        Ok(())
    }

    pub fn release(&self, id: &str) -> Option<&ModelRelease> {
        self.models.get(id)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ModelRelease {
    pub version: u32,
    pub size: u64,
    pub sha256: String,
    pub chunk_size: u64,
    pub chunks: Vec<String>,
    #[serde(default)]
    pub notes_zh: Option<String>,
    #[serde(default)]
    pub notes_en: Option<String>,
}

impl ModelRelease {
    pub fn validate(&self) -> Result<()> {
        if self.version == 0 {
            bail!("model release version must be greater than zero");
        }
        if self.size == 0 {
            bail!("model release size must be greater than zero");
        }
        if self.chunk_size == 0 {
            bail!("model chunk size must be greater than zero");
        }
        if self.chunks.is_empty() {
            bail!("model release has no chunks");
        }
        validate_sha256(&self.sha256)?;
        for name in &self.chunks {
            validate_asset_basename(name)?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelInspection {
    pub installed: bool,
    pub missing_files: Vec<String>,
}

pub fn inspect_model_dir(dir: &Path, id: &str) -> ModelInspection {
    let Some(required) = required_model_files(id) else {
        return ModelInspection {
            installed: false,
            missing_files: vec!["unsupported-model".to_string()],
        };
    };
    let mut missing_files = Vec::new();
    for relative in required {
        let path = dir.join(relative);
        let present = path
            .metadata()
            .map(|metadata| metadata.is_file() && metadata.len() > 0)
            .unwrap_or(false);
        if !present {
            missing_files.push((*relative).to_string());
        }
    }
    ModelInspection {
        installed: missing_files.is_empty(),
        missing_files,
    }
}

pub fn read_installed_marker(dir: &Path) -> Result<Option<InstalledMarker>> {
    let path = dir.join(INSTALLED_MARKER);
    if !path.is_file() {
        return Ok(None);
    }
    let bytes = std::fs::read(&path)
        .with_context(|| format!("failed to read installed marker at {}", path.display()))?;
    let marker: InstalledMarker = serde_json::from_slice(&bytes)
        .with_context(|| format!("invalid installed marker at {}", path.display()))?;
    marker.validate()?;
    Ok(Some(marker))
}

pub fn sha256_file(path: &Path) -> Result<String> {
    let mut file =
        File::open(path).with_context(|| format!("failed to open {}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 1 << 20];
    loop {
        let read = file
            .read(&mut buffer)
            .with_context(|| format!("failed to read {}", path.display()))?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

pub fn verify_artifact(path: &Path, expected_size: u64, expected_sha256: &str) -> Result<()> {
    validate_sha256(expected_sha256)?;
    let actual_size = path
        .metadata()
        .with_context(|| format!("failed to stat {}", path.display()))?
        .len();
    if actual_size != expected_size {
        bail!(
            "artifact size mismatch for {}: expected {}, got {}",
            path.display(),
            expected_size,
            actual_size
        );
    }
    let actual_sha256 = sha256_file(path)?;
    if !actual_sha256.eq_ignore_ascii_case(expected_sha256) {
        bail!(
            "artifact checksum mismatch for {}: expected {}, got {}",
            path.display(),
            expected_sha256,
            actual_sha256
        );
    }
    Ok(())
}

/// Validate one archive member before extracting it.
///
/// The returned path is relative to the destination and contains only normal
/// components. Absolute paths, parent traversal, prefixes, and empty names are
/// rejected.
pub fn normalize_archive_member(path: &Path) -> Result<PathBuf> {
    let mut normalized = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::Normal(part) => normalized.push(part),
            Component::ParentDir => {
                bail!("archive member escapes destination: {}", path.display())
            }
            Component::RootDir | Component::Prefix(_) => {
                bail!("archive member is absolute: {}", path.display())
            }
        }
    }
    if normalized.as_os_str().is_empty() {
        bail!("archive member path is empty");
    }
    Ok(normalized)
}

pub fn helper_filename_for(platform: &str) -> &'static str {
    if platform.starts_with("windows-") {
        "voice-helper.exe"
    } else {
        "voice-helper"
    }
}

fn validate_https_url(url: &str) -> Result<()> {
    if !url.starts_with("https://") {
        bail!("runtime asset URL must use https: {url}");
    }
    Ok(())
}

fn validate_sha256(value: &str) -> Result<()> {
    if value.len() != 64 || !value.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        bail!("sha256 must be a 64-character hexadecimal string");
    }
    Ok(())
}

fn validate_asset_basename(value: &str) -> Result<()> {
    if value.is_empty() || value == "." || value == ".." {
        bail!("asset filename is invalid: {value}");
    }
    if value.contains('/') || value.contains('\\') {
        bail!("asset filename must not contain path separators: {value}");
    }
    if !value
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
    {
        bail!("asset filename contains unsupported characters: {value}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn runtime_manifest_json() -> &'static str {
        r#"{
          "version": "2.0.4-3",
          "api_version": 1,
          "platforms": {
            "darwin-arm64": {
              "url": "https://example.invalid/voice-helper.tar.gz",
              "size": 10,
              "sha256": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
              "sig": "fixture"
            }
          }
        }"#
    }

    fn model_manifest_json() -> &'static str {
        r#"{
          "schema": 2,
          "models": {
            "localx": {
              "version": 1,
              "size": 12,
              "sha256": "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
              "chunk_size": 4,
              "chunks": ["localx.chunk000", "localx.chunk001", "localx.chunk002"]
            }
          }
        }"#
    }

    #[test]
    fn parses_supported_runtime_and_model_manifests() {
        let runtime = RuntimeManifest::parse(runtime_manifest_json()).unwrap();
        assert_eq!(runtime.api_version, RUNTIME_API_VERSION);
        assert!(runtime.asset_for("darwin-arm64").is_some());

        let models = ModelManifest::parse(model_manifest_json()).unwrap();
        let release = models.release(X_ASR_MODEL_ID).unwrap();
        assert_eq!(release.chunks.len(), 3);
        assert!(model(X_ASR_MODEL_ID).unwrap().recommended);
    }

    #[test]
    fn rejects_unsafe_manifest_urls_and_chunk_paths() {
        let insecure = runtime_manifest_json().replace("https://", "http://");
        assert!(RuntimeManifest::parse(&insecure).is_err());

        let traversal = model_manifest_json().replace("localx.chunk002", "../escape");
        assert!(ModelManifest::parse(&traversal).is_err());
    }

    #[test]
    fn ignores_unknown_future_models_but_validates_supported_models() {
        let value = model_manifest_json().replace(
            "\"localx\"",
            "\"future-model\": {\"version\": 0, \"size\": 0, \"sha256\": \"bad\", \
             \"chunk_size\": 0, \"chunks\": []}, \"localx\"",
        );
        let models = ModelManifest::parse(&value).unwrap();
        assert!(models.release(X_ASR_MODEL_ID).is_some());
    }

    #[test]
    fn model_inspection_reports_missing_or_empty_files() {
        let base =
            std::env::temp_dir().join(format!("voice-distribution-test-{}", std::process::id()));
        let dir = base.join("model");
        std::fs::create_dir_all(&dir).unwrap();
        for file in required_model_files(X_ASR_MODEL_ID).unwrap() {
            std::fs::write(dir.join(file), b"x").unwrap();
        }
        assert!(inspect_model_dir(&dir, X_ASR_MODEL_ID).installed);
        std::fs::write(dir.join("tokens.txt"), b"").unwrap();
        let inspection = inspect_model_dir(&dir, X_ASR_MODEL_ID);
        assert!(!inspection.installed);
        assert_eq!(inspection.missing_files, vec!["tokens.txt"]);

        std::fs::remove_file(dir.join("tokens.txt")).unwrap();
        for file in required_model_files(X_ASR_MODEL_ID).unwrap() {
            let found = dir.join(file);
            if found.exists() {
                std::fs::remove_file(found).unwrap();
            }
        }
        std::fs::remove_dir(&dir).unwrap();
        std::fs::remove_dir(&base).unwrap();
    }

    #[test]
    fn artifact_verification_checks_size_and_sha256() {
        let path = std::env::temp_dir().join(format!(
            "voice-distribution-artifact-{}.bin",
            std::process::id()
        ));
        std::fs::write(&path, b"abc").unwrap();
        let digest = sha256_file(&path).unwrap();
        assert_eq!(
            digest,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        verify_artifact(&path, 3, &digest).unwrap();
        assert!(verify_artifact(&path, 4, &digest).is_err());
        assert!(verify_artifact(&path, 3, &"0".repeat(64)).is_err());
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn archive_member_paths_reject_escape_attempts() {
        assert_eq!(
            normalize_archive_member(Path::new("./voice-helper")).unwrap(),
            PathBuf::from("voice-helper")
        );
        assert!(normalize_archive_member(Path::new("../escape")).is_err());
        assert!(normalize_archive_member(Path::new("/tmp/escape")).is_err());
    }
}
