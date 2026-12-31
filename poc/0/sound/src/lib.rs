#![forbid(unsafe_code)]
#![doc = include_str!("../README.md")]

use kor::value;
use kor_data::Blob;
use std::io;

/// A mono 16-bit PCM recording with its original WAV bytes.
#[value]
pub struct Recording {
    /// Duration in whole microseconds, rounded down.
    pub duration_us: u64,
    pub bytes: Blob,
}

impl Recording {
    /// Accept a canonical WAV containing a PCM format chunk followed by data.
    pub fn from_wav(bytes: Vec<u8>) -> io::Result<Self> {
        let (duration_us, _) = pcm(&bytes)?;
        Ok(Self {
            duration_us,
            bytes: bytes.into(),
        })
    }

    /// Open the stored version, check its duration and decode the samples.
    pub async fn samples(&self) -> io::Result<Vec<i16>> {
        let bytes = self.bytes.open().await.map_err(io::Error::other)?;
        let (duration_us, frames) = pcm(&bytes)?;
        if self.duration_us != duration_us {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Recording duration disagrees with its WAV.",
            ));
        }
        Ok(frames.iter().copied().map(i16::from_le_bytes).collect())
    }
}

fn pcm(bytes: &[u8]) -> io::Result<(u64, &[[u8; 2]])> {
    let invalid = || {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "Expected a mono 16-bit PCM WAV.",
        )
    };
    let (header, data) = bytes.split_at_checked(44).ok_or_else(invalid)?;
    let (frames, remainder) = data.as_chunks::<2>();
    let word = |i| u16::from_le_bytes([header[i], header[i + 1]]);
    let dword = |i| u32::from_le_bytes([header[i], header[i + 1], header[i + 2], header[i + 3]]);
    let rate = dword(24);
    if &header[..4] != b"RIFF"
        || dword(4) as usize != bytes.len() - 8
        || &header[8..16] != b"WAVEfmt "
        || dword(16) != 16
        || word(20) != 1
        || word(22) != 1
        || rate == 0
        || rate.checked_mul(2) != Some(dword(28))
        || word(32) != 2
        || word(34) != 16
        || &header[36..40] != b"data"
        || dword(40) as usize != data.len()
        || !remainder.is_empty()
    {
        return Err(invalid());
    }
    Ok((frames.len() as u64 * 1_000_000 / u64::from(rate), frames))
}
