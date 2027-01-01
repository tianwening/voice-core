//! Shared offline speech inference core.
//!
//! This crate owns model loading, in-process caches, streaming/offline ASR,
//! punctuation, speaker embeddings, speaker diarization, and optional Chinese
//! ITN. It deliberately has no IPC, process lifecycle, download, signature,
//! settings, UI, or consumer data-directory logic: those belong to consumers.

use anyhow::{anyhow, Result};
use sherpa_onnx::{
    OfflinePunctuation, OfflinePunctuationConfig, OfflinePunctuationModelConfig,
    OfflineQwen3ASRModelConfig, OfflineRecognizer, OfflineRecognizerConfig,
    OfflineSpeakerDiarization, OfflineSpeakerDiarizationConfig, OfflineTransducerModelConfig,
    OnlineRecognizer, OnlineRecognizerConfig, OnlineStream, SpeakerEmbeddingExtractor,
    SpeakerEmbeddingExtractorConfig,
};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;

#[cfg(feature = "itn")]
mod itn;

const OFFLINE_JOINER_FP32: &str = "joiner-epoch-99-avg-1.onnx";
const OFFLINE_JOINER_INT8: &str = "joiner-epoch-99-avg-1.int8.onnx";

/// A diarized turn in seconds, matching the model's output time base.
#[derive(Debug, Clone, PartialEq)]
pub struct SpeakerSegment {
    pub speaker: i32,
    pub start: f32,
    pub end: f32,
}

/// Development-time location of bundled ITN FST assets.
///
/// Installed runtimes should pass the extracted `wetext/` directory explicitly.
pub fn bundled_itn_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/wetext")
}

/// Check whether a directory contains the Chinese ITN FST files.
pub fn itn_available_at(dir: &Path) -> bool {
    #[cfg(feature = "itn")]
    {
        itn::available(dir)
    }
    #[cfg(not(feature = "itn"))]
    {
        let _ = dir;
        false
    }
}

struct OnlineSession {
    recognizer: Arc<OnlineRecognizer>,
    stream: OnlineStream,
}

#[derive(Default)]
struct OfflineCacheState {
    models: HashMap<PathBuf, Arc<OfflineRecognizer>>,
    loading: HashSet<PathBuf>,
}

#[derive(Default)]
struct OfflineModelCache {
    state: Mutex<OfflineCacheState>,
    ready: Condvar,
}

impl OfflineModelCache {
    fn create_recognizer(dir: &Path) -> Result<Arc<OfflineRecognizer>> {
        let join = |name: &str| dir.join(name).to_string_lossy().into_owned();
        let mut config = OfflineRecognizerConfig::default();
        if dir.join("conv_frontend.onnx").is_file() {
            config.model_config.qwen3_asr = OfflineQwen3ASRModelConfig {
                conv_frontend: Some(join("conv_frontend.onnx")),
                encoder: Some(join("encoder.int8.onnx")),
                decoder: Some(join("decoder.int8.onnx")),
                tokenizer: Some(join("tokenizer")),
                ..Default::default()
            };
            config.model_config.tokens = Some(String::new());
            config.model_config.provider = Some("cpu".into());
            config.model_config.num_threads = 2;
            let recognizer = OfflineRecognizer::create(&config).ok_or_else(|| {
                anyhow!("failed to create Qwen3 recognizer for {}", dir.display())
            })?;
            return Ok(Arc::new(recognizer));
        }
        let joiner = if dir.join(OFFLINE_JOINER_FP32).is_file() {
            OFFLINE_JOINER_FP32
        } else {
            OFFLINE_JOINER_INT8
        };
        config.model_config.transducer = OfflineTransducerModelConfig {
            encoder: Some(join("encoder-epoch-99-avg-1.int8.onnx")),
            decoder: Some(join("decoder-epoch-99-avg-1.onnx")),
            joiner: Some(join(joiner)),
        };
        config.model_config.tokens = Some(join("tokens.txt"));
        config.model_config.num_threads = 2;
        config.decoding_method = Some("modified_beam_search".to_string());
        config.max_active_paths = 4;
        config.hotwords_score = 2.0;
        let recognizer = OfflineRecognizer::create(&config)
            .ok_or_else(|| anyhow!("failed to create offline recognizer for {}", dir.display()))?;
        Ok(Arc::new(recognizer))
    }

    fn get_or_load(&self, dir: &Path) -> Result<Arc<OfflineRecognizer>> {
        let mut state = self.state.lock().unwrap_or_else(|err| err.into_inner());
        loop {
            if let Some(existing) = state.models.get(dir) {
                return Ok(existing.clone());
            }
            if state.loading.contains(dir) {
                state = self
                    .ready
                    .wait(state)
                    .unwrap_or_else(|err| err.into_inner());
                continue;
            }
            state.loading.insert(dir.to_path_buf());
            drop(state);
            let created = Self::create_recognizer(dir);
            let mut state = self.state.lock().unwrap_or_else(|err| err.into_inner());
            state.loading.remove(dir);
            match created {
                Ok(recognizer) => {
                    state.models.insert(dir.to_path_buf(), recognizer.clone());
                    self.ready.notify_all();
                    return Ok(recognizer);
                }
                Err(err) => {
                    self.ready.notify_all();
                    return Err(err);
                }
            }
        }
    }

    fn prewarm_in_background(self: &Arc<Self>, dir: &Path) {
        let mut state = self.state.lock().unwrap_or_else(|err| err.into_inner());
        if state.models.contains_key(dir) || state.loading.contains(dir) {
            return;
        }
        state.loading.insert(dir.to_path_buf());
        drop(state);
        let cache = Arc::clone(self);
        let dir = dir.to_path_buf();
        thread::spawn(move || {
            let created = Self::create_recognizer(&dir);
            let mut state = cache.state.lock().unwrap_or_else(|err| err.into_inner());
            state.loading.remove(&dir);
            match created {
                Ok(recognizer) => {
                    state.models.insert(dir, recognizer);
                }
                Err(err) => eprintln!("[voice-offline] offline prewarm failed: {err:#}"),
            }
            cache.ready.notify_all();
        });
    }
}

/// Reusable in-process voice inference engine.
///
/// All model locations are explicit. Adapters own filesystem layout, model
/// installation, process lifetime, and transport serialization.
pub struct VoiceCore {
    online_models: HashMap<PathBuf, Arc<OnlineRecognizer>>,
    offline_models: Arc<OfflineModelCache>,
    punct_models: HashMap<PathBuf, OfflinePunctuation>,
    embedding_models: HashMap<PathBuf, SpeakerEmbeddingExtractor>,
    diarizer_models: HashMap<(PathBuf, PathBuf, u32), OfflineSpeakerDiarization>,
    sessions: HashMap<u64, OnlineSession>,
    next_session_id: u64,
    #[cfg(feature = "itn")]
    itn: itn::ItnEngine,
}

impl Default for VoiceCore {
    fn default() -> Self {
        Self::new()
    }
}

impl VoiceCore {
    pub fn new() -> Self {
        Self::with_itn_dir(None)
    }

    pub fn with_itn_dir(itn_dir: Option<PathBuf>) -> Self {
        #[cfg(not(feature = "itn"))]
        let _ = itn_dir;
        Self {
            online_models: HashMap::new(),
            offline_models: Arc::new(OfflineModelCache::default()),
            punct_models: HashMap::new(),
            embedding_models: HashMap::new(),
            diarizer_models: HashMap::new(),
            sessions: HashMap::new(),
            next_session_id: 1,
            #[cfg(feature = "itn")]
            itn: itn::ItnEngine::new(itn_dir),
        }
    }

    pub fn itn_available(&self) -> bool {
        #[cfg(feature = "itn")]
        {
            self.itn.available()
        }
        #[cfg(not(feature = "itn"))]
        {
            false
        }
    }

    pub fn online_session_count(&self) -> usize {
        self.sessions.len()
    }

    fn online_recognizer(&mut self, dir: &Path) -> Result<Arc<OnlineRecognizer>> {
        if let Some(existing) = self.online_models.get(dir) {
            return Ok(existing.clone());
        }
        let join = |name: &str| dir.join(name).to_string_lossy().into_owned();
        let mut config = OnlineRecognizerConfig::default();
        config.model_config.tokens = Some(join("tokens.txt"));
        config.decoding_method = Some("modified_beam_search".to_string());
        config.max_active_paths = 4;
        config.enable_endpoint = false;
        config.hotwords_score = 2.0;
        config.model_config.num_threads = 2;
        config.model_config.transducer.encoder = Some(join("encoder.int8.onnx"));
        config.model_config.transducer.decoder = Some(join("decoder.onnx"));
        config.model_config.transducer.joiner = Some(join("joiner.int8.onnx"));
        let recognizer = OnlineRecognizer::create(&config)
            .ok_or_else(|| anyhow!("failed to create online recognizer for {}", dir.display()))?;
        let shared = Arc::new(recognizer);
        self.online_models.insert(dir.to_path_buf(), shared.clone());
        Ok(shared)
    }

    fn offline_recognizer(&self, dir: &Path) -> Result<Arc<OfflineRecognizer>> {
        self.offline_models.get_or_load(dir)
    }

    fn punct_model(&mut self, model_path: &Path) -> Result<&mut OfflinePunctuation> {
        if !self.punct_models.contains_key(model_path) {
            let config = OfflinePunctuationConfig {
                model: OfflinePunctuationModelConfig {
                    ct_transformer: Some(model_path.to_string_lossy().into_owned()),
                    num_threads: 2,
                    provider: Some("cpu".to_string()),
                    debug: false,
                },
            };
            let model = OfflinePunctuation::create(&config).ok_or_else(|| {
                anyhow!(
                    "failed to create punctuation model for {}",
                    model_path.display()
                )
            })?;
            self.punct_models.insert(model_path.to_path_buf(), model);
        }
        Ok(self
            .punct_models
            .get_mut(model_path)
            .expect("punct model cached"))
    }

    fn embedding_model(&mut self, model_path: &Path) -> Result<&SpeakerEmbeddingExtractor> {
        if !self.embedding_models.contains_key(model_path) {
            let config = SpeakerEmbeddingExtractorConfig {
                model: Some(model_path.to_string_lossy().into_owned()),
                num_threads: 2,
                ..Default::default()
            };
            let extractor = SpeakerEmbeddingExtractor::create(&config).ok_or_else(|| {
                anyhow!(
                    "failed to create speaker embedding model for {}",
                    model_path.display()
                )
            })?;
            self.embedding_models
                .insert(model_path.to_path_buf(), extractor);
        }
        Ok(self
            .embedding_models
            .get(model_path)
            .expect("embedding model cached"))
    }

    fn diarizer_model(
        &mut self,
        seg_model_path: &Path,
        embed_model_path: &Path,
        threshold: f32,
    ) -> Result<&OfflineSpeakerDiarization> {
        let key = (
            seg_model_path.to_path_buf(),
            embed_model_path.to_path_buf(),
            threshold.to_bits(),
        );
        if !self.diarizer_models.contains_key(&key) {
            let mut config = OfflineSpeakerDiarizationConfig::default();
            config.segmentation.pyannote.model =
                Some(seg_model_path.to_string_lossy().into_owned());
            config.segmentation.num_threads = 2;
            config.embedding = SpeakerEmbeddingExtractorConfig {
                model: Some(embed_model_path.to_string_lossy().into_owned()),
                num_threads: 2,
                ..Default::default()
            };
            config.clustering.threshold = threshold;
            let diarizer = OfflineSpeakerDiarization::create(&config).ok_or_else(|| {
                anyhow!(
                    "failed to create speaker diarizer for {}",
                    seg_model_path.display()
                )
            })?;
            self.diarizer_models.insert(key.clone(), diarizer);
        }
        Ok(self
            .diarizer_models
            .get(&key)
            .expect("diarizer model cached"))
    }

    pub fn asr_prewarm(&mut self, model_dir: &Path) -> Result<()> {
        if model_dir.join("conv_frontend.onnx").is_file() {
            self.offline_recognizer(model_dir)?;
            return Ok(());
        }
        self.online_recognizer(model_dir)?;
        self.offline_models.prewarm_in_background(model_dir);
        Ok(())
    }

    pub fn asr_online_open(&mut self, model_dir: &Path, hotwords: &str) -> Result<u64> {
        let recognizer = self.online_recognizer(model_dir)?;
        let stream = if hotwords.is_empty() {
            recognizer.create_stream()
        } else {
            recognizer.create_stream_with_hotwords(hotwords)
        };
        let session_id = self.next_session_id;
        self.next_session_id += 1;
        self.sessions
            .insert(session_id, OnlineSession { recognizer, stream });
        Ok(session_id)
    }

    pub fn asr_online_feed(
        &mut self,
        session_id: u64,
        sample_rate: i32,
        samples: &[f32],
        return_text: bool,
    ) -> Result<Option<String>> {
        let session = self
            .sessions
            .get_mut(&session_id)
            .ok_or_else(|| anyhow!("unknown session_id: {session_id}"))?;
        session.stream.accept_waveform(sample_rate, samples);
        while session.recognizer.is_ready(&session.stream) {
            session.recognizer.decode(&session.stream);
        }
        if !return_text {
            return Ok(None);
        }
        Ok(Some(
            session
                .recognizer
                .get_result(&session.stream)
                .map(|result| result.text)
                .unwrap_or_default(),
        ))
    }

    pub fn asr_online_finish(
        &mut self,
        session_id: u64,
        sample_rate: i32,
        silence_samples: usize,
    ) -> Result<String> {
        let session = self
            .sessions
            .remove(&session_id)
            .ok_or_else(|| anyhow!("unknown session_id: {session_id}"))?;
        if silence_samples > 0 {
            let padding = vec![0.0f32; silence_samples];
            session.stream.accept_waveform(sample_rate, &padding);
        }
        session.stream.input_finished();
        while session.recognizer.is_ready(&session.stream) {
            session.recognizer.decode(&session.stream);
        }
        Ok(session
            .recognizer
            .get_result(&session.stream)
            .map(|result| result.text)
            .unwrap_or_default())
    }

    pub fn asr_online_close(&mut self, session_id: u64) -> Result<()> {
        self.sessions.remove(&session_id);
        Ok(())
    }

    pub fn asr_offline_decode(
        &self,
        model_dir: &Path,
        hotwords: &str,
        sample_rate: i32,
        samples: &[f32],
    ) -> Result<String> {
        let recognizer = self.offline_recognizer(model_dir)?;
        // Qwen3-ASR 的热词接口尚不稳定，且该模型只走离线整句解码。
        let stream = if hotwords.is_empty() || model_dir.join("conv_frontend.onnx").is_file() {
            recognizer.create_stream()
        } else {
            recognizer.create_stream_with_hotwords(hotwords)
        };
        stream.accept_waveform(sample_rate, samples);
        recognizer.decode(&stream);
        Ok(stream
            .get_result()
            .map(|result| result.text)
            .unwrap_or_default())
    }

    pub fn punct_add(&mut self, model_path: &Path, text: &str) -> Result<String> {
        let model = self.punct_model(model_path)?;
        Ok(model
            .add_punctuation(text)
            .unwrap_or_else(|| text.to_string()))
    }

    pub fn punct_prewarm(&mut self, model_path: &Path) -> Result<()> {
        self.punct_model(model_path)?;
        Ok(())
    }

    pub fn voiceprint_embed(
        &mut self,
        model_path: &Path,
        sample_rate: i32,
        samples: &[f32],
    ) -> Result<Vec<f32>> {
        let extractor = self.embedding_model(model_path)?;
        let stream = extractor
            .create_stream()
            .ok_or_else(|| anyhow!("failed to create voiceprint stream"))?;
        stream.accept_waveform(sample_rate, samples);
        stream.input_finished();
        if !extractor.is_ready(&stream) {
            anyhow::bail!("usable speech is too short");
        }
        let mut vector = extractor
            .compute(&stream)
            .ok_or_else(|| anyhow!("failed to compute voiceprint embedding"))?;
        let norm = vector.iter().map(|val| val * val).sum::<f32>().sqrt();
        if !norm.is_finite() || norm <= 0.0 {
            anyhow::bail!("invalid voiceprint norm");
        }
        for val in &mut vector {
            *val /= norm;
        }
        Ok(vector)
    }

    pub fn voiceprint_prewarm(&mut self, model_path: &Path) -> Result<()> {
        self.embedding_model(model_path)?;
        Ok(())
    }

    pub fn speaker_diarize(
        &mut self,
        seg_model_path: &Path,
        embed_model_path: &Path,
        sample_rate: i32,
        threshold: f32,
        samples: &[f32],
    ) -> Result<Vec<SpeakerSegment>> {
        let diarizer = self.diarizer_model(seg_model_path, embed_model_path, threshold)?;
        if diarizer.sample_rate() != sample_rate {
            anyhow::bail!(
                "diarizer sample rate mismatch: expected={}, got={}",
                diarizer.sample_rate(),
                sample_rate
            );
        }
        let result = diarizer
            .process(samples)
            .ok_or_else(|| anyhow!("no speech found to analyze"))?;
        Ok(result
            .sort_by_start_time()
            .into_iter()
            .map(|turn| SpeakerSegment {
                speaker: turn.speaker,
                start: turn.start,
                end: turn.end,
            })
            .collect())
    }

    pub fn itn_prewarm(&self) -> Result<()> {
        #[cfg(feature = "itn")]
        {
            self.itn.prewarm()
        }
        #[cfg(not(feature = "itn"))]
        {
            anyhow::bail!("ITN support is not compiled into this build")
        }
    }

    pub fn itn_normalize(&self, text: &str) -> Result<String> {
        #[cfg(feature = "itn")]
        {
            self.itn.normalize(text)
        }
        #[cfg(not(feature = "itn"))]
        {
            let _ = text;
            anyhow::bail!("ITN support is not compiled into this build")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn itn_capability_depends_on_explicit_or_bundled_resources() {
        #[cfg(feature = "itn")]
        {
            assert!(!VoiceCore::new().itn_available());
            assert!(VoiceCore::with_itn_dir(Some(bundled_itn_dir())).itn_available());
        }
        #[cfg(not(feature = "itn"))]
        {
            assert!(!VoiceCore::new().itn_available());
            assert!(!VoiceCore::with_itn_dir(Some(bundled_itn_dir())).itn_available());
        }
    }

    #[test]
    fn new_core_has_no_online_sessions() {
        assert_eq!(VoiceCore::new().online_session_count(), 0);
    }
}
