//! The microphone, for one sentence: 16 kHz mono, as Whisper wants it, until
//! the speaker goes quiet, the key is pressed again or the time is up.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use windows::Win32::Media::Audio::{
    CALLBACK_NULL, HWAVEIN, WAVE_FORMAT_PCM, WAVE_MAPPER, WAVEFORMATEX, WAVEHDR, WHDR_DONE, waveInAddBuffer, waveInClose, waveInOpen,
    waveInPrepareHeader, waveInReset, waveInStart, waveInUnprepareHeader,
};
use windows::core::PSTR;

const RATE: u32 = 16_000;
/// Samples in a tenth of a second.
const PIECE: usize = RATE as usize / 10;

/// When listening ends, and what counts as speech.
#[derive(Clone, Copy)]
pub struct Limits {
    /// Louder than this is speech.
    pub loud: i32,
    /// Quiet for this many tenths of a second after speech ends it.
    pub quiet: usize,
    /// Never longer than this many tenths.
    pub most: usize,
}

impl Limits {
    /// From the settings: the microphone's sensitivity (1 to 100), the pause
    /// that ends a sentence and the longest one.
    pub fn new(sensitivity: u8, silence_ms: u32, seconds: u32) -> Limits {
        let loud = (101 - i32::from(sensitivity.clamp(1, 100))) * 14;
        Limits { loud, quiet: (silence_ms.clamp(500, 3000) / 100) as usize, most: (seconds.clamp(3, 60) * 10) as usize }
    }
}

fn loudness(piece: &[i16]) -> i32 {
    (piece.iter().map(|&s| i64::from(s).abs()).sum::<i64>() / piece.len().max(1) as i64) as i32
}

/// Whether to stop after these loudness readings.
fn done(levels: &[i32], l: Limits) -> bool {
    let spoke = levels.iter().rposition(|&v| v > l.loud);
    levels.len() >= l.most || spoke.is_some_and(|at| levels.len() - at > l.quiet)
}

/// Records until `stop` or silence; `None` when there is no microphone.
pub fn record(stop: &AtomicBool, limits: Limits) -> Option<Vec<i16>> {
    let format = WAVEFORMATEX { wFormatTag: WAVE_FORMAT_PCM as u16, nChannels: 1, nSamplesPerSec: RATE, nAvgBytesPerSec: RATE * 2, nBlockAlign: 2, wBitsPerSample: 16, cbSize: 0 };
    let size = size_of::<WAVEHDR>() as u32;
    unsafe {
        let mut device = HWAVEIN::default();
        if waveInOpen(Some(&mut device), WAVE_MAPPER, &format, None, None, CALLBACK_NULL) != 0 {
            return None;
        }
        let mut buffers = vec![vec![0i16; PIECE]; 4];
        let mut headers: Vec<WAVEHDR> = buffers
            .iter_mut()
            .map(|b| WAVEHDR { lpData: PSTR(b.as_mut_ptr().cast()), dwBufferLength: (PIECE * 2) as u32, ..Default::default() })
            .collect();
        for h in &mut headers {
            waveInPrepareHeader(device, h, size);
            waveInAddBuffer(device, h, size);
        }
        let (mut out, mut levels, mut next) = (Vec::new(), Vec::new(), 0);
        let mut waited = 0;
        if waveInStart(device) == 0 {
            while !stop.load(Ordering::Relaxed) && !done(&levels, limits) && waited < 200 {
                let flags = std::ptr::read_volatile(&raw const headers[next].dwFlags);
                if flags & WHDR_DONE == 0 {
                    std::thread::sleep(Duration::from_millis(10));
                    waited += 1;
                    continue;
                }
                waited = 0;
                let got = headers[next].dwBytesRecorded as usize / 2;
                let piece = std::slice::from_raw_parts(headers[next].lpData.0.cast::<i16>(), got);
                levels.push(loudness(piece));
                out.extend_from_slice(piece);
                headers[next].dwFlags &= !WHDR_DONE;
                waveInAddBuffer(device, &mut headers[next], size);
                next = (next + 1) % headers.len();
            }
        }
        waveInReset(device);
        for h in &mut headers {
            waveInUnprepareHeader(device, h, size);
        }
        waveInClose(device);
        (!out.is_empty()).then_some(out)
    }
}

/// As loud as it can be without clipping, for quiet microphones; noise alone
/// is not blown up more than eight times.
pub fn louder(samples: &mut [i16]) {
    let peak = samples.iter().map(|s| i32::from(s.unsigned_abs())).max().unwrap_or(0).max(1);
    let gain = (29_000.0 / peak as f32).clamp(1.0, 8.0);
    for s in samples {
        *s = (f32::from(*s) * gain) as i16;
    }
}

pub fn write_wav(file: &Path, samples: &[i16]) -> std::io::Result<()> {
    let data = (samples.len() * 2) as u32;
    let mut out = Vec::with_capacity(44 + data as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    for part in [&16u32.to_le_bytes()[..], &1u16.to_le_bytes(), &1u16.to_le_bytes(), &RATE.to_le_bytes(), &(RATE * 2).to_le_bytes(), &2u16.to_le_bytes(), &16u16.to_le_bytes()] {
        out.extend_from_slice(part);
    }
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data.to_le_bytes());
    out.extend(samples.iter().flat_map(|s| s.to_le_bytes()));
    std::fs::write(file, out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn silence_after_speech_ends_it_and_silence_before_does_not() {
        let l = Limits::new(50, 1500, 12);
        assert!(!done(&[0; 50], l));
        let mut levels = vec![0, 2000];
        levels.extend([0; 15]);
        assert!(done(&levels, l));
        assert!(done(&[0; 120], l));
    }
}
