use crate::{
    f32s_to_le_bytes, read_frame, write_frame, FrameEnvelope, Request, Response, SpeakerSegment,
    API_VERSION,
};
use anyhow::{anyhow, bail, Context, Result};
use std::io::{BufReader, BufWriter};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

const HELPER_IDLE_TIMEOUT_SECS: u64 = 600;

pub struct HelperProcess {
    path: PathBuf,
    child: Child,
    stdin: BufWriter<ChildStdin>,
    stdout: BufReader<ChildStdout>,
    next_id: u64,
    active_sessions: usize,
    last_activity: Instant,
    capabilities: Vec<String>,
    #[cfg(target_os = "windows")]
    _job: Option<JobHandle>,
}

#[cfg(target_os = "windows")]
struct JobHandle(windows_sys::Win32::Foundation::HANDLE);

#[cfg(target_os = "windows")]
unsafe impl Send for JobHandle {}

#[cfg(target_os = "windows")]
impl Drop for JobHandle {
    fn drop(&mut self) {
        unsafe {
            let _ = windows_sys::Win32::Foundation::CloseHandle(self.0);
        }
    }
}

#[cfg(target_os = "windows")]
fn attach_to_job(child: &Child) -> Result<JobHandle> {
    use std::ffi::c_void;
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
        SetInformationJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    };
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_SET_QUOTA, PROCESS_TERMINATE,
    };

    unsafe {
        let job_raw = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        if job_raw.is_null() {
            bail!(
                "CreateJobObjectW failed: {}",
                std::io::Error::last_os_error()
            );
        }
        let job = JobHandle(job_raw);
        let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        if SetInformationJobObject(
            job.0,
            JobObjectExtendedLimitInformation,
            &info as *const _ as *const c_void,
            std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
        ) == 0
        {
            bail!(
                "SetInformationJobObject failed: {}",
                std::io::Error::last_os_error()
            );
        }
        let process_raw = OpenProcess(PROCESS_SET_QUOTA | PROCESS_TERMINATE, 0, child.id());
        if process_raw.is_null() {
            bail!("OpenProcess failed: {}", std::io::Error::last_os_error());
        }
        let process = JobHandle(process_raw);
        if AssignProcessToJobObject(job.0, process.0) == 0 {
            bail!(
                "AssignProcessToJobObject failed: {}",
                std::io::Error::last_os_error()
            );
        }
        Ok(job)
    }
}

impl HelperProcess {
    fn spawn(path: &Path) -> Result<Self> {
        let mut child = helper_command(path)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .with_context(|| format!("failed to spawn voice helper: {}", path.display()))?;
        #[cfg(target_os = "windows")]
        let job = match attach_to_job(&child) {
            Ok(job) => Some(job),
            Err(err) => {
                eprintln!(
                    "[voice-protocol] warning: failed to attach helper to Windows Job Object: {err:#}"
                );
                None
            }
        };
        let stdin = BufWriter::new(
            child
                .stdin
                .take()
                .ok_or_else(|| anyhow!("failed to open helper stdin"))?,
        );
        let stdout = BufReader::new(
            child
                .stdout
                .take()
                .ok_or_else(|| anyhow!("failed to open helper stdout"))?,
        );
        let mut process = Self {
            path: path.to_path_buf(),
            child,
            stdin,
            stdout,
            next_id: 1,
            active_sessions: 0,
            last_activity: Instant::now(),
            capabilities: Vec::new(),
            #[cfg(target_os = "windows")]
            _job: job,
        };
        match process.send(
            Request::Handshake {
                api_version: API_VERSION,
            },
            &[],
        )? {
            Response::Handshake {
                api_version,
                capabilities,
                ..
            } if api_version == API_VERSION => {
                process.capabilities = capabilities;
                Ok(process)
            }
            Response::Handshake { api_version, .. } => {
                bail!("helper api_version mismatch: client={API_VERSION}, helper={api_version}")
            }
            Response::Error { message, .. } => bail!("helper handshake failed: {message}"),
            other => bail!("unexpected helper handshake response: {other:?}"),
        }
    }

    pub fn is_alive(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    pub fn supports(&self, capability: &str) -> bool {
        self.capabilities.iter().any(|item| item == capability)
    }

    pub fn send(&mut self, request: Request, payload: &[u8]) -> Result<Response> {
        let session_delta = match &request {
            Request::AsrOnlineOpen { .. } => 1,
            Request::AsrOnlineFinish { .. } | Request::AsrOnlineClose { .. } => -1,
            _ => 0,
        };
        let request_id = self.next_id;
        self.next_id += 1;
        let envelope = FrameEnvelope {
            id: request_id,
            body: request,
        };
        write_frame(&mut self.stdin, &envelope, payload)?;
        let Some((reply, _)): Option<(FrameEnvelope<Response>, Vec<u8>)> =
            read_frame(&mut self.stdout)?
        else {
            bail!("voice helper exited unexpectedly");
        };
        if reply.id != request_id {
            bail!(
                "voice helper response id mismatch: expected={request_id}, got={}",
                reply.id
            );
        }
        self.last_activity = Instant::now();
        self.active_sessions = apply_session_delta(
            self.active_sessions,
            session_delta,
            !matches!(&reply.body, Response::Error { .. }),
        );
        Ok(reply.body)
    }
}

fn apply_session_delta(active: usize, delta: i8, success: bool) -> usize {
    if !success || delta == 0 {
        return active;
    }
    if delta > 0 {
        active.saturating_add(1)
    } else {
        active.saturating_sub(1)
    }
}

fn helper_command(path: &Path) -> Command {
    let mut command = Command::new(path);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
        .arg("--idle-timeout-secs")
        .arg(HELPER_IDLE_TIMEOUT_SECS.to_string());
    command
}

impl Drop for HelperProcess {
    fn drop(&mut self) {
        let _ = self.send(Request::Shutdown, &[]);
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

static HELPER: OnceLock<Mutex<Option<HelperProcess>>> = OnceLock::new();
static RESOLVER: OnceLock<fn() -> Option<PathBuf>> = OnceLock::new();

pub fn set_helper_resolver(resolver: fn() -> Option<PathBuf>) {
    let _ = RESOLVER.set(resolver);
}

pub fn resolve_helper_path() -> Option<PathBuf> {
    if let Some(path) = helper_path_from_env() {
        return Some(path);
    }
    RESOLVER.get().and_then(|resolver| resolver())
}

pub fn with_helper<T>(
    helper_path: &Path,
    action: impl FnOnce(&mut HelperProcess) -> Result<T>,
) -> Result<T> {
    let slot = HELPER.get_or_init(|| Mutex::new(None));
    let mut guard = slot.lock().unwrap_or_else(|err| err.into_inner());
    let needs_spawn = match guard.as_mut() {
        Some(proc_ref) => !(proc_ref.path == helper_path && proc_ref.is_alive()),
        None => true,
    };
    if needs_spawn {
        *guard = None;
        let spawned = HelperProcess::spawn(helper_path)?;
        *guard = Some(spawned);
    }
    let proc_ref = guard.as_mut().expect("helper process initialized");
    let result = action(proc_ref);
    if result.is_err() && !proc_ref.is_alive() {
        *guard = None;
    }
    result
}

/// 结束并丢弃当前常驻 helper 进程，下一次请求会用同一路径重新拉起。
/// 模型权重被替换后调用，避免旧进程继续用内存里缓存的旧模型。
pub fn reset_helper() {
    let slot = HELPER.get_or_init(|| Mutex::new(None));
    let mut guard = slot.lock().unwrap_or_else(|err| err.into_inner());
    *guard = None;
}

pub fn helper_last_activity() -> Option<Instant> {
    let slot = HELPER.get_or_init(|| Mutex::new(None));
    let mut guard = slot.lock().unwrap_or_else(|err| err.into_inner());
    guard
        .as_mut()
        .and_then(|helper| helper.is_alive().then_some(helper.last_activity))
}

pub fn reset_helper_if_idle_when(min_idle: Duration, should_reset: impl FnOnce() -> bool) -> bool {
    let slot = HELPER.get_or_init(|| Mutex::new(None));
    let mut guard = slot.lock().unwrap_or_else(|err| err.into_inner());
    if guard.as_mut().is_some_and(|helper| {
        helper.is_alive()
            && (helper.active_sessions > 0 || helper.last_activity.elapsed() < min_idle)
    }) {
        return false;
    }
    if !should_reset() {
        return false;
    }
    *guard = None;
    true
}

pub fn helper_path_from_env() -> Option<PathBuf> {
    for key in ["VOICE_HELPER_PATH", "SAYMINT_SHERPA_HELPER"] {
        let Some(raw) = std::env::var_os(key) else {
            continue;
        };
        if raw.is_empty() {
            continue;
        }
        let path = PathBuf::from(raw);
        if path.is_file() {
            return Some(path);
        }
    }
    None
}

pub fn punct_add(helper_path: &Path, model_path: &Path, text: &str) -> Result<String> {
    let model_str = model_path.to_string_lossy().into_owned();
    with_helper(helper_path, |helper| {
        match helper.send(
            Request::PunctAdd {
                model_path: model_str,
                text: text.to_string(),
            },
            &[],
        )? {
            Response::Text { text } => Ok(text),
            Response::Error { message, .. } => bail!("{message}"),
            other => bail!("unexpected punct response: {other:?}"),
        }
    })
}

pub fn punct_prewarm(helper_path: &Path, model_path: &Path) -> Result<bool> {
    let model_str = model_path.to_string_lossy().into_owned();
    with_helper(helper_path, |helper| {
        if !helper.supports("punct.prewarm") {
            return Ok(false);
        }
        match helper.send(
            Request::PunctPrewarm {
                model_path: model_str,
            },
            &[],
        )? {
            Response::Ok => Ok(true),
            Response::Error { message, .. } => bail!("{message}"),
            other => bail!("unexpected punct prewarm response: {other:?}"),
        }
    })
}

pub fn voiceprint_embed(
    helper_path: &Path,
    model_path: &Path,
    sample_rate: i32,
    pcm: &[f32],
) -> Result<Vec<f32>> {
    let model_str = model_path.to_string_lossy().into_owned();
    let payload = f32s_to_le_bytes(pcm);
    with_helper(helper_path, |helper| {
        match helper.send(
            Request::VoiceprintEmbed {
                model_path: model_str,
                sample_rate,
            },
            &payload,
        )? {
            Response::Embedding { vector } => Ok(vector),
            Response::Error { message, .. } => bail!("{message}"),
            other => bail!("unexpected voiceprint response: {other:?}"),
        }
    })
}

pub fn voiceprint_prewarm(helper_path: &Path, model_path: &Path) -> Result<bool> {
    let model_str = model_path.to_string_lossy().into_owned();
    with_helper(helper_path, |helper| {
        if !helper.supports("voiceprint.prewarm") {
            return Ok(false);
        }
        match helper.send(
            Request::VoiceprintPrewarm {
                model_path: model_str,
            },
            &[],
        )? {
            Response::Ok => Ok(true),
            Response::Error { message, .. } => bail!("{message}"),
            other => bail!("unexpected voiceprint prewarm response: {other:?}"),
        }
    })
}

pub fn speaker_diarize(
    helper_path: &Path,
    seg_model_path: &Path,
    embed_model_path: &Path,
    sample_rate: i32,
    threshold: f32,
    pcm: &[f32],
) -> Result<Vec<SpeakerSegment>> {
    let seg_str = seg_model_path.to_string_lossy().into_owned();
    let embed_str = embed_model_path.to_string_lossy().into_owned();
    let payload = f32s_to_le_bytes(pcm);
    with_helper(helper_path, |helper| {
        match helper.send(
            Request::SpeakerDiarize {
                seg_model_path: seg_str,
                embed_model_path: embed_str,
                sample_rate,
                threshold,
            },
            &payload,
        )? {
            Response::Diarization { segments } => Ok(segments),
            Response::Error { message, .. } => bail!("{message}"),
            other => bail!("unexpected speaker diarize response: {other:?}"),
        }
    })
}

pub fn itn_prewarm(helper_path: &Path) -> Result<bool> {
    with_helper(helper_path, |helper| {
        if !helper.supports("itn.prewarm") {
            return Ok(false);
        }
        match helper.send(Request::ItnPrewarm, &[])? {
            Response::Ok => Ok(true),
            Response::Error { message, .. } => bail!("{message}"),
            other => bail!("unexpected ITN prewarm response: {other:?}"),
        }
    })
}

pub fn itn_normalize(helper_path: &Path, text: &str) -> Result<Option<String>> {
    with_helper(helper_path, |helper| {
        if !helper.supports("itn") {
            return Ok(None);
        }
        match helper.send(
            Request::ItnNormalize {
                text: text.to_string(),
            },
            &[],
        )? {
            Response::Text { text } => Ok(Some(text)),
            Response::Error { message, .. } => bail!("{message}"),
            other => bail!("unexpected ITN response: {other:?}"),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn helper_uses_bounded_idle_timeout() {
        let command = helper_command(Path::new("voice-helper"));
        let args: Vec<_> = command
            .get_args()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        assert_eq!(args, ["--idle-timeout-secs", "600"]);
    }

    #[test]
    fn session_count_tracks_open_finish_close_and_errors() {
        assert_eq!(apply_session_delta(0, 1, true), 1);
        assert_eq!(apply_session_delta(1, 1, true), 2);
        assert_eq!(apply_session_delta(1, -1, true), 0);
        assert_eq!(apply_session_delta(0, -1, true), 0);
        assert_eq!(apply_session_delta(0, 1, false), 0);
        assert_eq!(apply_session_delta(1, -1, false), 1);
    }
}
