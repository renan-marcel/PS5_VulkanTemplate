// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 BlackBearReloaded
//! WAV files of sound effects.
use super::mixer::{Clip, SAMPLE_RATE};
use alloc::vec::Vec;

/// How the samples are stored.
struct Format {
    channels: usize,
    rate: u32,
    bits: u16,
}

fn half(bytes: &[u8]) -> u16 {
    u16::from_le_bytes([bytes[0], bytes[1]])
}

fn word(bytes: &[u8]) -> u32 {
    u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
}

/// One sample of two or three bytes, -1..1.
fn sample(bytes: &[u8]) -> f32 {
    match *bytes {
        [a, b] => f32::from(i16::from_le_bytes([a, b])) / 32_768.0,
        [a, b, c] => (i32::from_le_bytes([0, a, b, c]) >> 8) as f32 / 8_388_608.0,
        _ => 0.0,
    }
}

/// Reads 48 kHz PCM of 16 or 24 bits, mono (played on both sides) or stereo.
/// Anything else is refused with the reason.
pub fn decode_wav(file: &[u8]) -> Result<Clip, &'static str> {
    if file.len() < 12 || &file[..4] != b"RIFF" || &file[8..12] != b"WAVE" {
        return Err("not a RIFF/WAVE file");
    }
    let mut format = None;
    let mut data: &[u8] = &[];
    let mut rest = &file[12..];
    while rest.len() >= 8 {
        let (id, size) = (&rest[..4], word(&rest[4..]) as usize);
        rest = &rest[8..];
        let Some(body) = rest.get(..size) else {
            return Err("truncated chunk");
        };
        if id == b"fmt " && size >= 16 {
            // The extensible format keeps PCM's number elsewhere.
            if ![1, 0xfffe].contains(&half(body)) {
                return Err("not PCM");
            }
            format = Some(Format {
                channels: half(&body[2..]).into(),
                rate: word(&body[4..]),
                bits: half(&body[14..]),
            });
        } else if id == b"data" {
            data = body;
        }
        // Chunks start at even places.
        rest = rest.get(size + size % 2..).unwrap_or_default();
    }
    let Some(format) = format.filter(|_| !data.is_empty()) else {
        return Err("missing fmt or data chunk");
    };
    if format.rate != SAMPLE_RATE {
        return Err("sample rate must be 48000 Hz");
    }
    if ![1, 2].contains(&format.channels) {
        return Err("must be mono or stereo");
    }
    if ![16, 24].contains(&format.bits) {
        return Err("must be 16- or 24-bit");
    }
    let size = usize::from(format.bits / 8);
    let frames: Vec<_> = data
        .chunks_exact(size * format.channels)
        .map(|frame| [sample(&frame[..size]), sample(&frame[frame.len() - size..])])
        .collect();
    Ok(Clip { frames })
}
