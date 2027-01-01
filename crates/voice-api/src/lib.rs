//! Shared online speech provider contract.
//!
//! Providers own transport, authentication, encoding, and protocol framing.
//! Callers own capture, permissions, credentials, UI state, and text insertion.
//! `SessionGuard` filters events by session id and terminal state so late
//! results cannot overwrite a newer session or input target.

pub const PCM_SAMPLE_RATE_HZ: u32 = 16_000;
pub const PCM_CHANNELS: u8 = 1;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderCapabilities {
    pub streaming_partials: bool,
    pub punctuation: bool,
    pub languages: Vec<String>,
    pub max_utterance_ms: Option<u32>,
    pub auth_required: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SessionOptions {
    pub language: Option<String>,
    pub punctuation: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProviderErrorCode {
    Timeout,
    Network,
    Authentication,
    RateLimited,
    InvalidAudio,
    Protocol,
    Cancelled,
    Unavailable,
    Internal,
}

impl ProviderErrorCode {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Timeout => "timeout",
            Self::Network => "network",
            Self::Authentication => "authentication",
            Self::RateLimited => "rate_limited",
            Self::InvalidAudio => "invalid_audio",
            Self::Protocol => "protocol",
            Self::Cancelled => "cancelled",
            Self::Unavailable => "unavailable",
            Self::Internal => "internal",
        }
    }

    pub const fn retryable(self) -> bool {
        matches!(
            self,
            Self::Timeout | Self::Network | Self::RateLimited | Self::Unavailable
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderError {
    pub code: ProviderErrorCode,
    pub message: String,
}

impl ProviderError {
    pub fn new(code: ProviderErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }

    pub const fn retryable(&self) -> bool {
        self.code.retryable()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProviderEvent {
    Partial {
        session_id: u64,
        text: String,
    },
    Final {
        session_id: u64,
        text: String,
    },
    Error {
        session_id: u64,
        error: ProviderError,
    },
    Closed {
        session_id: u64,
    },
}

impl ProviderEvent {
    pub const fn session_id(&self) -> u64 {
        match self {
            Self::Partial { session_id, .. }
            | Self::Final { session_id, .. }
            | Self::Error { session_id, .. }
            | Self::Closed { session_id } => *session_id,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionEvent {
    Partial(String),
    Final(String),
    Error(ProviderError),
    Closed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GateRejection {
    StaleSession,
    InactiveSession,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SessionState {
    Active,
    Final,
    Cancelled,
    Closed,
}

pub struct SessionGuard {
    session_id: u64,
    state: SessionState,
}

impl SessionGuard {
    pub fn new(session_id: u64) -> Self {
        Self {
            session_id,
            state: SessionState::Active,
        }
    }

    pub fn session_id(&self) -> u64 {
        self.session_id
    }

    pub fn is_active(&self) -> bool {
        self.state == SessionState::Active
    }

    pub fn cancel(&mut self) {
        if self.state == SessionState::Active {
            self.state = SessionState::Cancelled;
        }
    }

    pub fn on_event(
        &mut self,
        event: ProviderEvent,
    ) -> Result<Option<SessionEvent>, GateRejection> {
        if event.session_id() != self.session_id {
            return Err(GateRejection::StaleSession);
        }
        match event {
            ProviderEvent::Partial { text, .. } => {
                if self.state != SessionState::Active {
                    return Err(GateRejection::InactiveSession);
                }
                Ok(Some(SessionEvent::Partial(text)))
            }
            ProviderEvent::Final { text, .. } => {
                if self.state != SessionState::Active {
                    return Err(GateRejection::InactiveSession);
                }
                self.state = SessionState::Final;
                Ok(Some(SessionEvent::Final(text)))
            }
            ProviderEvent::Error { error, .. } => {
                if !matches!(self.state, SessionState::Active | SessionState::Final) {
                    return Err(GateRejection::InactiveSession);
                }
                self.state = SessionState::Closed;
                Ok(Some(SessionEvent::Error(error)))
            }
            ProviderEvent::Closed { .. } => {
                if self.state == SessionState::Closed {
                    return Err(GateRejection::InactiveSession);
                }
                self.state = SessionState::Closed;
                Ok(Some(SessionEvent::Closed))
            }
        }
    }
}

pub type EventSink = Box<dyn FnMut(ProviderEvent) + Send + 'static>;

pub trait ProviderSession: Send {
    fn feed(&mut self, pcm: &[f32]) -> Result<(), ProviderError>;
    fn finish(&mut self) -> Result<(), ProviderError>;
    fn cancel(&mut self);
}

pub trait VoiceProvider: Send + Sync {
    fn capabilities(&self) -> ProviderCapabilities;
    fn start(
        &self,
        session_id: u64,
        options: SessionOptions,
        sink: EventSink,
    ) -> Result<Box<dyn ProviderSession>, ProviderError>;
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    struct MockSession {
        sink: EventSink,
    }

    impl ProviderSession for MockSession {
        fn feed(&mut self, pcm: &[f32]) -> Result<(), ProviderError> {
            if !pcm.is_empty() {
                (self.sink)(ProviderEvent::Partial {
                    session_id: 1,
                    text: "你好".to_string(),
                });
            }
            Ok(())
        }

        fn finish(&mut self) -> Result<(), ProviderError> {
            (self.sink)(ProviderEvent::Final {
                session_id: 1,
                text: "done".to_string(),
            });
            Ok(())
        }

        fn cancel(&mut self) {
            (self.sink)(ProviderEvent::Closed { session_id: 1 });
        }
    }

    struct MockProvider;

    impl VoiceProvider for MockProvider {
        fn capabilities(&self) -> ProviderCapabilities {
            ProviderCapabilities {
                streaming_partials: true,
                punctuation: true,
                languages: vec!["zh".to_string(), "en".to_string()],
                max_utterance_ms: Some(60_000),
                auth_required: false,
            }
        }

        fn start(
            &self,
            _session_id: u64,
            _options: SessionOptions,
            sink: EventSink,
        ) -> Result<Box<dyn ProviderSession>, ProviderError> {
            Ok(Box::new(MockSession { sink }))
        }
    }

    #[test]
    fn contract_delivers_partial_and_final_through_guard() {
        let events = Arc::new(Mutex::new(Vec::new()));
        let captured = Arc::clone(&events);
        let provider = MockProvider;
        assert!(provider.capabilities().streaming_partials);
        let mut session = provider
            .start(
                1,
                SessionOptions {
                    language: Some("zh".to_string()),
                    punctuation: true,
                },
                Box::new(move |event| captured.lock().unwrap().push(event)),
            )
            .unwrap();
        let mut guard = SessionGuard::new(1);
        session.feed(&[0.0; 320]).unwrap();
        session.finish().unwrap();
        let received = events.lock().unwrap().clone();
        assert_eq!(received.len(), 2);
        assert_eq!(
            guard.on_event(received[0].clone()).unwrap(),
            Some(SessionEvent::Partial("你好".to_string()))
        );
        assert_eq!(
            guard.on_event(received[1].clone()).unwrap(),
            Some(SessionEvent::Final("done".to_string()))
        );
        assert!(!guard.is_active());
    }

    #[test]
    fn stale_and_post_terminal_events_are_rejected() {
        let mut guard = SessionGuard::new(2);
        assert_eq!(
            guard.on_event(ProviderEvent::Partial {
                session_id: 1,
                text: "stale".to_string(),
            }),
            Err(GateRejection::StaleSession)
        );
        assert_eq!(
            guard.on_event(ProviderEvent::Final {
                session_id: 2,
                text: "final".to_string(),
            }),
            Ok(Some(SessionEvent::Final("final".to_string())))
        );
        assert_eq!(
            guard.on_event(ProviderEvent::Partial {
                session_id: 2,
                text: "late".to_string(),
            }),
            Err(GateRejection::InactiveSession)
        );
        assert_eq!(
            guard.on_event(ProviderEvent::Final {
                session_id: 2,
                text: "duplicate".to_string(),
            }),
            Err(GateRejection::InactiveSession)
        );
    }

    #[test]
    fn cancellation_drops_late_results() {
        let mut guard = SessionGuard::new(3);
        guard.cancel();
        assert!(!guard.is_active());
        assert_eq!(
            guard.on_event(ProviderEvent::Final {
                session_id: 3,
                text: "late".to_string(),
            }),
            Err(GateRejection::InactiveSession)
        );
        assert_eq!(
            guard.on_event(ProviderEvent::Closed { session_id: 3 }),
            Ok(Some(SessionEvent::Closed))
        );
    }

    #[test]
    fn error_codes_are_stable_and_classify_retryability() {
        assert_eq!(ProviderErrorCode::Timeout.as_str(), "timeout");
        assert_eq!(ProviderErrorCode::RateLimited.as_str(), "rate_limited");
        assert!(ProviderError::new(ProviderErrorCode::Network, "offline").retryable());
        assert!(!ProviderError::new(ProviderErrorCode::Authentication, "bad key").retryable());
    }
}
