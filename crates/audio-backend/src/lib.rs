//! Shared AUD playback backend for the cncviewer and cncdepview GUIs.
//!
//! In-process rodio playback is primary; when no output device is
//! available, playback falls back to a temp WAV played by an external
//! child process (`pw-play`/`paplay`/`ffplay`/`aplay`).

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

static SEQ: AtomicU64 = AtomicU64::new(0);

/// Playback backend for a track: in-process rodio first, temp-WAV child
/// player as fallback when no output device is available.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioBackend {
    Rodio,
    ChildPlayer,
    None,
}

/// Rodio wins when its device opened; the child player is the fallback.
pub fn select_backend(rodio_ok: bool, child_ok: bool) -> AudioBackend {
    if rodio_ok {
        AudioBackend::Rodio
    } else if child_ok {
        AudioBackend::ChildPlayer
    } else {
        AudioBackend::None
    }
}

/// Live rodio playback: sink must stay alive alongside the player.
pub struct RodioPlayer {
    // Kept alive for the player's lifetime; never read directly.
    #[allow(dead_code)]
    sink: rodio::MixerDeviceSink,
    player: rodio::Player,
}

impl RodioPlayer {
    /// Open the default output device and play `samples[start..]`
    /// in-process. `None` when rate/channels are invalid or device init
    /// fails; the caller then falls back to the temp-WAV child player.
    pub fn try_new(
        samples: &[i16],
        sample_rate: u32,
        channels: u8,
        start: usize,
    ) -> Option<RodioPlayer> {
        let rate = std::num::NonZero::new(sample_rate)?;
        let ch = std::num::NonZero::new(u16::from(channels))?;
        let mut sink = rodio::DeviceSinkBuilder::open_default_sink().ok()?;
        sink.log_on_drop(false);
        let player = rodio::Player::connect_new(sink.mixer());
        let data: Vec<f32> = samples[start.min(samples.len())..]
            .iter()
            .map(|s| f32::from(*s) / 32768.0)
            .collect();
        player.append(rodio::buffer::SamplesBuffer::new(ch, rate, data));
        Some(RodioPlayer { sink, player })
    }

    pub fn play(&self) {
        self.player.play();
    }

    pub fn pause(&self) {
        self.player.pause();
    }

    pub fn stop(&self) {
        self.player.stop();
    }

    /// Resume a still-loaded player in place at `offset`. Returns false
    /// when the queue is empty (caller should start a fresh player).
    pub fn resume_at(&self, offset: Duration) -> bool {
        if self.player.empty() {
            return false;
        }
        let _ = self.player.try_seek(offset);
        self.player.play();
        true
    }

    /// Seek to `offset`; false when the seek failed.
    pub fn seek(&self, offset: Duration) -> bool {
        self.player.try_seek(offset).is_ok()
    }

    pub fn is_empty(&self) -> bool {
        self.player.empty()
    }

    pub fn is_paused(&self) -> bool {
        self.player.is_paused()
    }

    /// Current playback position reported by rodio.
    pub fn position(&self) -> Duration {
        self.player.get_pos()
    }
}

/// Free-function form of [`RodioPlayer::try_new`], matching the call
/// shape both GUIs used before the backend was extracted.
pub fn try_rodio(
    samples: &[i16],
    sample_rate: u32,
    channels: u8,
    start: usize,
) -> Option<RodioPlayer> {
    RodioPlayer::try_new(samples, sample_rate, channels, start)
}

fn epoch_nanos_now() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0)
}

fn epoch_millis_now() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

/// A fresh, not-yet-created temp path with the given prefix/extension.
/// Used as a placeholder name before [`write_temp_wav_with_prefix`]
/// writes the real file.
pub fn temp_path(prefix: &str, ext: &str) -> PathBuf {
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    let suffix = epoch_nanos_now()
        ^ (n as u128).wrapping_mul(0x9e37_79b9_7f4a_7c15)
        ^ ((std::process::id() as u128) << 64);
    std::env::temp_dir().join(format!(
        "{prefix}-{}-{}-{n}-{suffix:x}.{ext}",
        std::process::id(),
        epoch_nanos_now()
    ))
}

/// Write `bytes` to a fresh temp WAV via `create_new` (O_EXCL), retrying
/// with a new unpredictable name on collision (including a symlink at the
/// candidate path, which `create_new` refuses). Never overwrites an
/// existing file. Returns the path written, or the last I/O error.
pub fn write_temp_wav(bytes: &[u8]) -> std::io::Result<PathBuf> {
    write_temp_wav_with_prefix("cnc-audio", bytes)
}

/// [`write_temp_wav`] with a caller-specific file-name prefix.
pub fn write_temp_wav_with_prefix(prefix: &str, bytes: &[u8]) -> std::io::Result<PathBuf> {
    let dir = std::env::temp_dir();
    write_temp_wav_in(&dir, bytes, |n| {
        let suffix = epoch_nanos_now()
            ^ (n as u128).wrapping_mul(0x9e37_79b9_7f4a_7c15)
            ^ ((std::process::id() as u128) << 64);
        PathBuf::from(format!(
            "{prefix}-{}-{}-{n}-{suffix:x}.wav",
            std::process::id(),
            epoch_millis_now()
        ))
    })
}

/// Write `bytes` to a fresh file under `dir` via `create_new` (O_EXCL),
/// retrying with a new name from `make_name` on collision. `make_name`
/// returns a file name (joined onto `dir`); an absolute result replaces
/// `dir`, per [`Path::join`] semantics. Never overwrites an existing file.
pub fn write_temp_wav_in(
    dir: &Path,
    bytes: &[u8],
    mut make_name: impl FnMut(u64) -> PathBuf,
) -> std::io::Result<PathBuf> {
    let mut last_err: Option<std::io::Error> = None;
    for _ in 0..8 {
        let n = SEQ.fetch_add(1, Ordering::Relaxed);
        let path = dir.join(make_name(n));
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(mut file) => {
                if let Err(e) = file.write_all(bytes) {
                    let _ = std::fs::remove_file(&path);
                    return Err(e);
                }
                return Ok(path);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                last_err = Some(e);
            }
            Err(e) => return Err(e),
        }
    }
    Err(last_err.unwrap_or_else(|| {
        std::io::Error::new(std::io::ErrorKind::AlreadyExists, "temp wav name collision")
    }))
}

/// Spawn a WAV player: `pw-play`, then `paplay`, then `ffplay`, then
/// `aplay`. `None` when no player binary could be spawned.
pub fn spawn_wav(wav: &Path) -> Option<Child> {
    let arg = wav.to_string_lossy().to_string();
    let attempts: [(&str, Vec<String>); 4] = [
        ("pw-play", vec![arg.clone()]),
        ("paplay", vec![arg.clone()]),
        (
            "ffplay",
            vec![
                "-nodisp".into(),
                "-autoexit".into(),
                "-loglevel".into(),
                "quiet".into(),
                arg.clone(),
            ],
        ),
        ("aplay", vec![arg.clone()]),
    ];
    for (cmd, args) in attempts {
        let Ok(child) = Command::new(cmd)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        else {
            continue;
        };
        return Some(child);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backend_selection_prefers_rodio_then_child() {
        assert_eq!(select_backend(true, true), AudioBackend::Rodio);
        assert_eq!(select_backend(true, false), AudioBackend::Rodio);
        assert_eq!(select_backend(false, true), AudioBackend::ChildPlayer);
        assert_eq!(select_backend(false, false), AudioBackend::None);
    }

    #[test]
    fn temp_wav_write_retries_on_collision_without_overwriting() {
        let dir =
            std::env::temp_dir().join(format!("cnc-audio-backend-tempwav-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let victim = dir.join("victim.wav");
        std::fs::write(&victim, b"keep").unwrap();
        std::os::unix::fs::symlink(&victim, dir.join("link.wav")).unwrap();
        let mut attempt = 0u32;
        let dir2 = dir.clone();
        let path = write_temp_wav_in(&dir, b"RIFFdata", move |_n| {
            attempt += 1;
            match attempt {
                1 => dir2.join("link.wav"),
                2 => dir2.join("victim.wav"),
                _ => dir2.join("fresh.wav"),
            }
        })
        .unwrap();
        assert_eq!(path, dir.join("fresh.wav"));
        assert_eq!(std::fs::read(&victim).unwrap(), b"keep");
        assert_eq!(std::fs::read(&path).unwrap(), b"RIFFdata");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn try_new_rejects_zero_channels() {
        assert!(RodioPlayer::try_new(&[0i16; 4], 44100, 0, 0).is_none());
        assert!(try_rodio(&[0i16; 4], 44100, 0, 0).is_none());
    }

    #[test]
    fn temp_wav_in_honors_dir_for_relative_names() {
        let dir =
            std::env::temp_dir().join(format!("cnc-audio-backend-dir-{}-rel", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = write_temp_wav_in(&dir, b"RIFFrel", |_n| PathBuf::from("rel.wav")).unwrap();
        assert_eq!(path, dir.join("rel.wav"));
        assert_eq!(std::fs::read(&path).unwrap(), b"RIFFrel");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
