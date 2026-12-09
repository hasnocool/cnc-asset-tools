//! Synthetic specs: a 4x4 one-frame FORM/WVQA video and a 4x4 WSA frame.

use cnc_vqa::{decode_vqa, decode_wsa, VqaError};

fn chunk(tag: &[u8; 4], payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(tag);
    out.extend_from_slice(&(payload.len() as u32).to_be_bytes());
    out.extend_from_slice(payload);
    if payload.len() % 2 == 1 {
        out.push(0);
    }
    out
}

fn vqhd(frames: u16, audio: bool) -> Vec<u8> {
    let mut h = vec![0u8; 42];
    h[0..2].copy_from_slice(&1u16.to_le_bytes()); // version 1
    h[4..6].copy_from_slice(&frames.to_le_bytes());
    h[6..8].copy_from_slice(&4u16.to_le_bytes()); // width
    h[8..10].copy_from_slice(&4u16.to_le_bytes()); // height
    h[10] = 4; // vector width
    h[11] = 4; // vector height
    h[12] = 10; // fps
    h[13] = 1; // partial count
    h[14..16].copy_from_slice(&256u16.to_be_bytes());
    if audio {
        h[24..26].copy_from_slice(&22050u16.to_le_bytes());
        h[26] = 1;
        h[27] = 8;
    }
    h
}

fn form(chunks: &[Vec<u8>]) -> Vec<u8> {
    let body_len: usize = 4 + chunks.iter().map(|c| c.len()).sum::<usize>();
    let mut out = Vec::new();
    out.extend_from_slice(b"FORM");
    out.extend_from_slice(&(body_len as u32).to_be_bytes());
    out.extend_from_slice(b"WVQA");
    for c in chunks {
        out.extend_from_slice(c);
    }
    out
}

#[test]
fn vqa_v1_decodes_frame_palette_and_fps() {
    let frame = chunk(b"VPTZ", &[0x82, 0x00, 0x00, 0x80]); // 2 raw bytes, EOF
    let pal = vec![0u8; 768];
    let bytes = form(&[
        chunk(b"VQHD", &vqhd(1, false)),
        chunk(b"PALT", &pal),
        frame,
    ]);
    let vqa = decode_vqa(&bytes).expect("valid v1 VQA");
    let anim = &vqa.animation;
    assert_eq!((anim.width, anim.height), (4, 4));
    assert_eq!(anim.frames.len(), 1);
    assert_eq!(anim.frames[0].len(), 16);
    assert!(anim.palette.is_some());
    assert!((anim.fps - 10.0).abs() < f64::EPSILON);
    assert!(vqa.audio.is_none());
}

#[test]
fn vqa_snd2_yields_audio_samples() {
    let frame = chunk(b"VPTZ", &[0x82, 0x00, 0x00, 0x80]);
    let snd2 = chunk(b"SND2", &[0x00, 0x11, 0x22, 0x33]);
    let bytes = form(&[
        chunk(b"VQHD", &vqhd(1, true)),
        frame,
        snd2,
    ]);
    let vqa = decode_vqa(&bytes).expect("valid VQA with audio");
    let audio = vqa.audio.expect("SND2 decoded");
    assert_eq!(audio.sample_rate, 22050);
    assert_eq!(audio.channels, 1);
    assert_eq!(audio.samples.len(), 8);
}

#[test]
fn wsa_frame_applies_xor_delta() {
    let frames = 1usize;
    let table_end = 14 + (frames + 2) * 4;
    // LCW-wrap a format-40 delta: set 16 bytes to value 5.
    let delta = [0x80u8, 0x10, 0xC0, 5, 0x80, 0x00, 0x00];
    let mut lcw = vec![0x87];
    lcw.extend_from_slice(&delta);
    lcw.push(0x80);
    let mut bytes = Vec::new();
    bytes.extend_from_slice(&(frames as u16).to_le_bytes());
    bytes.extend_from_slice(&[0u8; 4]); // x, y
    bytes.extend_from_slice(&4u16.to_le_bytes());
    bytes.extend_from_slice(&4u16.to_le_bytes());
    bytes.extend_from_slice(&16u16.to_le_bytes()); // delta buffer size
    bytes.extend_from_slice(&0u16.to_le_bytes()); // no palette
    let end = table_end + lcw.len();
    for off in [table_end, end, end] {
        bytes.extend_from_slice(&(off as u32).to_le_bytes());
    }
    bytes.extend_from_slice(&lcw);
    let anim = decode_wsa(&bytes).expect("valid WSA");
    assert_eq!((anim.width, anim.height), (4, 4));
    assert_eq!(anim.frames.len(), 1);
    assert!(anim.frames[0].iter().all(|&v| v == 5));
}

#[test]
fn short_inputs_are_errors_not_panics() {
    assert!(matches!(
        decode_vqa(b"XXXX"),
        Err(VqaError::Truncated) | Err(VqaError::BadMagic)
    ));
    assert!(matches!(decode_wsa(b"XXXX"), Err(VqaError::Truncated)));
}
