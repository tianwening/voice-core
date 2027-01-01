use anyhow::{anyhow, bail, Context, Result};
use std::io::{self, BufReader, BufWriter};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use voice_offline::{bundled_itn_dir, itn_available_at, VoiceCore};
use voice_protocol::{
    le_bytes_to_f32s, read_frame, write_frame, FrameEnvelope, Request, Response, SpeakerSegment,
    API_VERSION,
};

/// 仅用于手工直接运行 helper 的兜底；主程序启动 helper 时传 0，使其在应用生命周期内常驻。
const DEFAULT_IDLE_TIMEOUT_SECS: u64 = 600;

fn resolve_itn_dir() -> Option<PathBuf> {
    let mut candidates = Vec::new();
    for key in ["VOICE_WETEXT_FST_DIR", "SAYMINT_WETEXT_FST_DIR"] {
        if let Some(raw) = std::env::var_os(key) {
            if !raw.is_empty() {
                candidates.push(PathBuf::from(raw));
                break;
            }
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            candidates.push(parent.join("wetext"));
        }
    }
    candidates.push(bundled_itn_dir());
    candidates.into_iter().find(|dir| itn_available_at(dir))
}

fn capabilities() -> Vec<String> {
    let mut capabilities = vec![
        "asr.online".to_string(),
        "asr.offline".to_string(),
        "asr.offline.qwen3".to_string(),
        "punct".to_string(),
        "punct.prewarm".to_string(),
        "voiceprint".to_string(),
        "voiceprint.prewarm".to_string(),
        "speaker.diarize".to_string(),
    ];
    if resolve_itn_dir().is_some() {
        capabilities.push("itn".to_string());
        capabilities.push("itn.prewarm".to_string());
    }
    capabilities
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

struct HelperState {
    core: VoiceCore,
    active_sessions: Arc<AtomicUsize>,
}

impl HelperState {
    fn new(active_sessions: Arc<AtomicUsize>) -> Self {
        Self {
            core: VoiceCore::with_itn_dir(resolve_itn_dir()),
            active_sessions,
        }
    }

    fn sync_sessions(&self) {
        self.active_sessions
            .store(self.core.online_session_count(), Ordering::Release);
    }

    fn handle(&mut self, request: Request, payload: &[u8]) -> (Response, bool) {
        match self.dispatch(request, payload) {
            Ok((response, should_exit)) => (response, should_exit),
            Err(err) => (
                Response::Error {
                    code: "runtime_error".to_string(),
                    message: format!("{err:#}"),
                },
                false,
            ),
        }
    }

    fn dispatch(&mut self, request: Request, payload: &[u8]) -> Result<(Response, bool)> {
        match request {
            Request::Handshake { api_version } => {
                if api_version != API_VERSION {
                    bail!("incompatible api_version: client={api_version}, helper={API_VERSION}");
                }
                Ok((
                    Response::Handshake {
                        api_version: API_VERSION,
                        version: env!("CARGO_PKG_VERSION").to_string(),
                        capabilities: capabilities(),
                    },
                    false,
                ))
            }
            Request::AsrPrewarm { model_dir } => {
                self.core.asr_prewarm(Path::new(&model_dir))?;
                Ok((Response::Ok, false))
            }
            Request::AsrOnlineOpen {
                model_dir,
                hotwords,
            } => {
                let session_id = self
                    .core
                    .asr_online_open(Path::new(&model_dir), &hotwords)?;
                self.sync_sessions();
                Ok((Response::Session { session_id }, false))
            }
            Request::AsrOnlineFeed {
                session_id,
                sample_rate,
                return_text,
            } => {
                let samples = le_bytes_to_f32s(payload)?;
                let text =
                    self.core
                        .asr_online_feed(session_id, sample_rate, &samples, return_text)?;
                if return_text {
                    Ok((
                        Response::Text {
                            text: text.unwrap_or_default(),
                        },
                        false,
                    ))
                } else {
                    Ok((Response::Ok, false))
                }
            }
            Request::AsrOnlineFinish {
                session_id,
                sample_rate,
                silence_samples,
            } => {
                let text = self
                    .core
                    .asr_online_finish(session_id, sample_rate, silence_samples)?;
                self.sync_sessions();
                Ok((Response::Text { text }, false))
            }
            Request::AsrOnlineClose { session_id } => {
                self.core.asr_online_close(session_id)?;
                self.sync_sessions();
                Ok((Response::Ok, false))
            }
            Request::AsrOfflineDecode {
                model_dir,
                hotwords,
                sample_rate,
            } => {
                let samples = le_bytes_to_f32s(payload)?;
                let text = self.core.asr_offline_decode(
                    Path::new(&model_dir),
                    &hotwords,
                    sample_rate,
                    &samples,
                )?;
                Ok((Response::Text { text }, false))
            }
            Request::PunctAdd { model_path, text } => {
                let text = self.core.punct_add(Path::new(&model_path), &text)?;
                Ok((Response::Text { text }, false))
            }
            Request::PunctPrewarm { model_path } => {
                self.core.punct_prewarm(Path::new(&model_path))?;
                Ok((Response::Ok, false))
            }
            Request::VoiceprintEmbed {
                model_path,
                sample_rate,
            } => {
                let samples = le_bytes_to_f32s(payload)?;
                let vector =
                    self.core
                        .voiceprint_embed(Path::new(&model_path), sample_rate, &samples)?;
                Ok((Response::Embedding { vector }, false))
            }
            Request::VoiceprintPrewarm { model_path } => {
                self.core.voiceprint_prewarm(Path::new(&model_path))?;
                Ok((Response::Ok, false))
            }
            Request::SpeakerDiarize {
                seg_model_path,
                embed_model_path,
                sample_rate,
                threshold,
            } => {
                let samples = le_bytes_to_f32s(payload)?;
                let segments = self
                    .core
                    .speaker_diarize(
                        Path::new(&seg_model_path),
                        Path::new(&embed_model_path),
                        sample_rate,
                        threshold,
                        &samples,
                    )?
                    .into_iter()
                    .map(|turn| SpeakerSegment {
                        speaker: turn.speaker,
                        start: turn.start,
                        end: turn.end,
                    })
                    .collect();
                Ok((Response::Diarization { segments }, false))
            }
            Request::ItnPrewarm => {
                self.core.itn_prewarm()?;
                Ok((Response::Ok, false))
            }
            Request::ItnNormalize { text } => {
                let text = self.core.itn_normalize(&text)?;
                Ok((Response::Text { text }, false))
            }
            Request::Shutdown => Ok((Response::Ok, true)),
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
struct CliOptions {
    self_check: bool,
    idle_timeout_secs: u64,
}

fn parse_args<I: IntoIterator<Item = String>>(args: I) -> Result<CliOptions> {
    let mut options = CliOptions {
        self_check: false,
        idle_timeout_secs: DEFAULT_IDLE_TIMEOUT_SECS,
    };
    let mut iter = args.into_iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--self-check" => options.self_check = true,
            "--idle-timeout-secs" => {
                let value = iter
                    .next()
                    .ok_or_else(|| anyhow!("missing value for --idle-timeout-secs"))?;
                options.idle_timeout_secs = value
                    .parse::<u64>()
                    .with_context(|| format!("invalid --idle-timeout-secs value: {value}"))?;
            }
            other => bail!("unknown argument: {other}"),
        }
    }
    Ok(options)
}

fn spawn_idle_watchdog(
    idle_timeout_secs: u64,
    last_activity: Arc<AtomicU64>,
    active_sessions: Arc<AtomicUsize>,
    in_flight: Arc<AtomicUsize>,
    stop_flag: Arc<AtomicBool>,
) {
    if idle_timeout_secs == 0 {
        return;
    }
    thread::spawn(move || {
        let check_interval = Duration::from_secs(idle_timeout_secs.clamp(1, 10));
        while !stop_flag.load(Ordering::Acquire) {
            thread::sleep(check_interval);
            if stop_flag.load(Ordering::Acquire) {
                break;
            }
            if active_sessions.load(Ordering::Acquire) > 0 || in_flight.load(Ordering::Acquire) > 0
            {
                last_activity.store(now_secs(), Ordering::Release);
                continue;
            }
            let elapsed = now_secs().saturating_sub(last_activity.load(Ordering::Acquire));
            if elapsed >= idle_timeout_secs {
                eprintln!("[voice-runtime] idle timeout reached, exiting");
                std::process::exit(0);
            }
        }
    });
}

pub fn run_cli() -> Result<()> {
    let options = parse_args(std::env::args().skip(1))?;
    if options.self_check {
        let info = serde_json::json!({
            "api_version": API_VERSION,
            "version": env!("CARGO_PKG_VERSION"),
            "capabilities": capabilities(),
        });
        println!("{}", serde_json::to_string(&info)?);
        return Ok(());
    }

    let last_activity = Arc::new(AtomicU64::new(now_secs()));
    let active_sessions = Arc::new(AtomicUsize::new(0));
    let in_flight = Arc::new(AtomicUsize::new(0));
    let stop_flag = Arc::new(AtomicBool::new(false));
    spawn_idle_watchdog(
        options.idle_timeout_secs,
        last_activity.clone(),
        active_sessions.clone(),
        in_flight.clone(),
        stop_flag.clone(),
    );

    let mut state = HelperState::new(active_sessions);
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut reader = BufReader::new(stdin.lock());
    let mut writer = BufWriter::new(stdout.lock());

    while let Some((envelope, payload)) = read_frame::<_, FrameEnvelope<Request>>(&mut reader)? {
        in_flight.fetch_add(1, Ordering::AcqRel);
        last_activity.store(now_secs(), Ordering::Release);
        let (response, should_exit) = state.handle(envelope.body, &payload);
        let reply = FrameEnvelope {
            id: envelope.id,
            body: response,
        };
        write_frame(&mut writer, &reply, &[])?;
        last_activity.store(now_secs(), Ordering::Release);
        in_flight.fetch_sub(1, Ordering::AcqRel);
        if should_exit {
            break;
        }
    }

    stop_flag.store(true, Ordering::Release);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_cli_flags() {
        let parsed = parse_args([
            "--self-check".to_string(),
            "--idle-timeout-secs".to_string(),
            "120".to_string(),
        ])
        .unwrap();
        assert_eq!(
            parsed,
            CliOptions {
                self_check: true,
                idle_timeout_secs: 120,
            }
        );
        let resident = parse_args(["--idle-timeout-secs".to_string(), "0".to_string()]).unwrap();
        assert_eq!(resident.idle_timeout_secs, 0);
    }

    #[test]
    fn handshake_checks_api_version() {
        let mut state = HelperState::new(Arc::new(AtomicUsize::new(0)));
        let (ok_response, exit) = state.handle(
            Request::Handshake {
                api_version: API_VERSION,
            },
            &[],
        );
        assert!(!exit);
        match ok_response {
            Response::Handshake { capabilities, .. } => {
                assert!(capabilities.iter().any(|item| item == "asr.offline.qwen3"));
                assert!(capabilities.iter().any(|item| item == "itn"));
                assert!(capabilities.iter().any(|item| item == "itn.prewarm"));
            }
            other => panic!("unexpected handshake response: {other:?}"),
        }

        let (err_response, exit_err) = state.handle(
            Request::Handshake {
                api_version: API_VERSION + 1,
            },
            &[],
        );
        assert!(!exit_err);
        assert!(matches!(err_response, Response::Error { .. }));
    }
}
