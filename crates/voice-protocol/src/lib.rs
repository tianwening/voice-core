//! Framed IPC protocol and process client for shared voice runtimes.
//!
//! The wire format is deliberately transport-only: a JSON header plus an
//! optional binary payload, carried over helper stdin/stdout. Input-method
//! state and provider credentials never belong here.

use anyhow::{bail, Context, Result};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::io::{Read, Write};

pub mod client;

pub const API_VERSION: u32 = 1;
pub const MAX_HEADER_BYTES: usize = 1024 * 1024;
pub const MAX_PAYLOAD_BYTES: usize = 128 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SpeakerSegment {
    pub speaker: i32,
    pub start: f32,
    pub end: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct FrameEnvelope<T> {
    pub id: u64,
    pub body: T,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Request {
    Handshake {
        api_version: u32,
    },
    AsrPrewarm {
        model_dir: String,
    },
    AsrOnlineOpen {
        model_dir: String,
        #[serde(default)]
        hotwords: String,
    },
    AsrOnlineFeed {
        session_id: u64,
        sample_rate: i32,
        #[serde(default)]
        return_text: bool,
    },
    AsrOnlineFinish {
        session_id: u64,
        sample_rate: i32,
        silence_samples: usize,
    },
    AsrOnlineClose {
        session_id: u64,
    },
    AsrOfflineDecode {
        model_dir: String,
        #[serde(default)]
        hotwords: String,
        sample_rate: i32,
    },
    PunctAdd {
        model_path: String,
        text: String,
    },
    PunctPrewarm {
        model_path: String,
    },
    VoiceprintEmbed {
        model_path: String,
        sample_rate: i32,
    },
    VoiceprintPrewarm {
        model_path: String,
    },
    SpeakerDiarize {
        seg_model_path: String,
        embed_model_path: String,
        sample_rate: i32,
        threshold: f32,
    },
    ItnPrewarm,
    ItnNormalize {
        text: String,
    },
    Shutdown,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Response {
    Handshake {
        api_version: u32,
        version: String,
        capabilities: Vec<String>,
    },
    Ok,
    Session {
        session_id: u64,
    },
    Text {
        text: String,
    },
    Embedding {
        vector: Vec<f32>,
    },
    Diarization {
        segments: Vec<SpeakerSegment>,
    },
    Error {
        code: String,
        message: String,
    },
}

pub fn write_frame<W: Write, T: Serialize>(
    writer: &mut W,
    header: &T,
    payload: &[u8],
) -> Result<()> {
    let header_bytes = serde_json::to_vec(header).context("failed to serialize frame header")?;
    if header_bytes.len() > MAX_HEADER_BYTES {
        bail!("frame header exceeds limit: {} bytes", header_bytes.len());
    }
    if payload.len() > MAX_PAYLOAD_BYTES {
        bail!("frame payload exceeds limit: {} bytes", payload.len());
    }
    let header_len = u32::try_from(header_bytes.len()).context("header length overflow")?;
    let payload_len = u32::try_from(payload.len()).context("payload length overflow")?;
    writer.write_all(&header_len.to_le_bytes())?;
    writer.write_all(&payload_len.to_le_bytes())?;
    writer.write_all(&header_bytes)?;
    if !payload.is_empty() {
        writer.write_all(payload)?;
    }
    writer.flush()?;
    Ok(())
}

pub fn read_frame<R: Read, T: DeserializeOwned>(reader: &mut R) -> Result<Option<(T, Vec<u8>)>> {
    let mut prefix = [0u8; 8];
    match reader.read_exact(&mut prefix[..1]) {
        Ok(()) => {}
        Err(err) if err.kind() == std::io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(err) => return Err(err).context("failed to read frame prefix"),
    }
    reader
        .read_exact(&mut prefix[1..])
        .context("truncated frame prefix")?;
    let header_len = u32::from_le_bytes([prefix[0], prefix[1], prefix[2], prefix[3]]) as usize;
    let payload_len = u32::from_le_bytes([prefix[4], prefix[5], prefix[6], prefix[7]]) as usize;
    if header_len == 0 || header_len > MAX_HEADER_BYTES {
        bail!("invalid frame header length: {header_len}");
    }
    if payload_len > MAX_PAYLOAD_BYTES {
        bail!("invalid frame payload length: {payload_len}");
    }
    let mut header_bytes = vec![0u8; header_len];
    reader
        .read_exact(&mut header_bytes)
        .context("truncated frame header")?;
    let mut payload = vec![0u8; payload_len];
    if payload_len > 0 {
        reader
            .read_exact(&mut payload)
            .context("truncated frame payload")?;
    }
    let header: T = serde_json::from_slice(&header_bytes).context("invalid frame header json")?;
    Ok(Some((header, payload)))
}

pub fn f32s_to_le_bytes(samples: &[f32]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(samples.len() * 4);
    for sample in samples {
        bytes.extend_from_slice(&sample.to_le_bytes());
    }
    bytes
}

pub fn le_bytes_to_f32s(bytes: &[u8]) -> Result<Vec<f32>> {
    if !bytes.len().is_multiple_of(4) {
        bail!(
            "pcm f32 payload length is not divisible by 4: {}",
            bytes.len()
        );
    }
    let mut samples = Vec::with_capacity(bytes.len() / 4);
    for chunk in bytes.as_chunks::<4>().0 {
        samples.push(f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]));
    }
    Ok(samples)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn frame_roundtrip_with_binary_payload() {
        let request = FrameEnvelope {
            id: 7,
            body: Request::AsrOnlineFeed {
                session_id: 3,
                sample_rate: 16000,
                return_text: true,
            },
        };
        let pcm = [0.0f32, 0.25, -0.5, 1.0];
        let payload = f32s_to_le_bytes(&pcm);
        let mut buffer = Vec::new();
        write_frame(&mut buffer, &request, &payload).unwrap();

        let mut cursor = Cursor::new(buffer);
        let (decoded, decoded_payload): (FrameEnvelope<Request>, Vec<u8>) =
            read_frame(&mut cursor).unwrap().unwrap();
        assert_eq!(decoded, request);
        assert_eq!(le_bytes_to_f32s(&decoded_payload).unwrap(), pcm);
        assert!(read_frame::<_, FrameEnvelope<Request>>(&mut cursor)
            .unwrap()
            .is_none());
    }

    #[test]
    fn read_frame_rejects_truncated_prefix() {
        let mut cursor = Cursor::new(vec![1u8, 2, 3]);
        assert!(read_frame::<_, FrameEnvelope<Request>>(&mut cursor).is_err());
    }

    #[test]
    fn read_frame_rejects_oversized_header() {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&((MAX_HEADER_BYTES + 1) as u32).to_le_bytes());
        bytes.extend_from_slice(&0u32.to_le_bytes());
        let mut cursor = Cursor::new(bytes);
        assert!(read_frame::<_, FrameEnvelope<Request>>(&mut cursor).is_err());
    }

    #[test]
    fn le_bytes_to_f32s_rejects_unaligned_bytes() {
        assert!(le_bytes_to_f32s(&[0u8, 1, 2]).is_err());
    }
}
