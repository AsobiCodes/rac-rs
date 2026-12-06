//! PSS stream audio: SShd/SSbd headers and stateful PS2 ADPCM decode (decomp/notes/cutscenes.md).
//! First packet of a track: `SShd`, size 0x18, codec 0x10, rate, channels, interleave, 8x FF; then
//! `SSbd`, data size; then ADPCM. Data is channel-interleaved in `interleave` byte chunks (L, R, L, ...).

use super::pss::{Packet, PssDemuxer};
use crate::sound::FILTERS;
use std::io::Read;

#[derive(Debug, Clone, Copy)]
pub struct AudioHeader {
	pub codec: u32,
	pub rate: u32,
	pub channels: u32,
	pub interleave: usize,
	pub data_size: u32,
}

/// Parse the SShd/SSbd headers at the start of a track's first packet; returns the header and
/// the number of header bytes.
pub fn parse_header(d: &[u8]) -> Option<(AudioHeader, usize)> {
	let u = |o: usize| u32::from_le_bytes([d[o], d[o + 1], d[o + 2], d[o + 3]]);
	if d.len() < 40 || &d[0..4] != b"SShd" || &d[32..36] != b"SSbd" {
		return None;
	}
	let h = AudioHeader { codec: u(8), rate: u(12), channels: u(16), interleave: u(20) as usize, data_size: u(36) };
	Some((h, 40))
}

/// Output stream rate when a movie's track header gives none (or a nonsense one): the PS2 SPU2 rate.
pub const DEFAULT_RATE: u32 = 48000;
/// Bytes from the start of a movie the start-up probe reads for the track header: every track's SShd packet of both R&C1 discs is
/// within the first 20 KB (the logo movies' at 4 KB), so 256 KB is ample and still a few sectors' read.
pub const PROBE_BYTES: u64 = 256 << 10;

/// [PC] The rate the output stream must run at for a track whose SShd header says `header_rate` (GitHub #7). The movies are not all
/// 48 kHz: on both R&C1 discs the boot logo movies and the 51.2 s story movie (PAL TOC slot 57, USA slot 45) are 44.1 kHz. Played at
/// 48 kHz, that audio ran 8.8 % fast against its own pictures (speech ahead of the lips, 0.88 s per 10 s) and ran out 4.1 s before the
/// movie's end (the rest silent: no speech, no music). A rate outside 8..96 kHz is not believed.
pub fn stream_rate(header_rate: Option<u32>) -> u32 {
	header_rate.filter(|r| (8000..=96000).contains(r)).unwrap_or(DEFAULT_RATE)
}

/// [PC] The SShd rate of `track`, read from the front of the stream (`PROBE_BYTES`) before the output stream is opened; None when the
/// track's header is not there.
pub fn probe_rate<R: Read>(dm: &mut PssDemuxer<R>, track: u8) -> Option<u32> {
	while let Ok(Some(p)) = dm.next_packet() {
		if let Packet::Audio { track: t, data, .. } = p {
			if t == track {
				if let Some((h, _)) = parse_header(&data) {
					return Some(h.rate);
				}
			}
		}
	}
	None
}

/// Decode one 16 byte frame (28 samples) with filter history `h`.
fn decode_frame(f: &[u8], h: &mut (i32, i32), out: &mut Vec<i16>) {
	let (shift, filter) = ((f[0] & 15) as u32, ((f[0] >> 4) as usize).min(4));
	let (c1, c2) = FILTERS[filter];
	let shift = if shift > 12 { 9 } else { shift };
	for i in 0..28 {
		let b = f[2 + i / 2];
		let nib = if i & 1 == 0 { b & 15 } else { b >> 4 } as i32;
		let mut s = (((nib << 12) as i16) as i32) >> shift;
		s += (h.0 * c1 + h.1 * c2 + 32) >> 6;
		let s = s.clamp(-32768, 32767);
		h.1 = h.0;
		h.0 = s;
		out.push(s as i16);
	}
}

/// Stateful decoder: feed track bytes (header stripped) in any split, get interleaved i16.
pub struct AdpcmDecoder {
	pub channels: usize,
	pub interleave: usize,
	hist: Vec<(i32, i32)>,
	pending: Vec<u8>,
	/// Per channel: an END-flagged frame (bit 0) has been decoded; the rest of that channel is silence.
	ended: Vec<bool>,
}

impl AdpcmDecoder {
	pub fn new(channels: usize, interleave: usize) -> Self {
		AdpcmDecoder { channels, interleave, hist: vec![(0, 0); channels], pending: Vec::new(), ended: vec![false; channels] }
	}

	/// Every channel has decoded its END-flagged frame: the track is over (what follows is silence).
	pub fn all_ended(&self) -> bool {
		!self.ended.is_empty() && self.ended.iter().all(|&e| e)
	}

	pub fn push(&mut self, data: &[u8], out: &mut Vec<i16>) {
		self.pending.extend_from_slice(data);
		let block = self.channels * self.interleave;
		let mut pos = 0;
		let mut per: Vec<Vec<i16>> = vec![Vec::new(); self.channels];
		while self.pending.len() - pos >= block {
			for c in 0..self.channels {
				per[c].clear();
				let chunk = &self.pending[pos + c * self.interleave..pos + (c + 1) * self.interleave];
				for f in chunk.chunks_exact(16) {
					// [PC] The SPU stops a voice after the block flagged END (bit 0). The PSS audio tracks end with such a block, then a 00 07 77 77.. terminator
					// frame: decoded as data that is a constant 0x7000 (+0.875 full scale) for 28 samples, then silence, a loud click at every movie end.
					if self.ended[c] {
						per[c].extend(std::iter::repeat(0i16).take(28));
						continue;
					}
					decode_frame(f, &mut self.hist[c], &mut per[c]);
					if f[1] & 1 != 0 {
						self.ended[c] = true;
					}
				}
			}
			for i in 0..per[0].len() {
				for c in 0..self.channels {
					out.push(per[c][i]);
				}
			}
			pos += block;
		}
		self.pending.drain(..pos);
	}
}

/// Decode a whole track (e.g. `track_for_language(0)`) of a movie; returns (header, interleaved pcm).
#[cfg(any(test, feature = "test-api"))]
pub fn decode_track<R: Read>(dm: &mut PssDemuxer<R>, track: u8) -> std::io::Result<Option<(AudioHeader, Vec<i16>)>> {
	let mut dec: Option<(AudioHeader, AdpcmDecoder)> = None;
	let mut pcm = Vec::new();
	while let Some(p) = dm.next_packet()? {
		if let Packet::Audio { track: t, data, .. } = p {
			if t != track {
				continue;
			}
			let mut body = &data[..];
			if dec.is_none() {
				let Some((h, n)) = parse_header(body) else { continue };
				body = &body[n..];
				dec = Some((h, AdpcmDecoder::new(h.channels as usize, h.interleave)));
			}
			dec.as_mut().unwrap().1.push(body, &mut pcm);
		}
	}
	Ok(dec.map(|(h, _)| (h, pcm)))
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::fmv::feed::heard_ticks;

	/// One private-stream-1 PES packet of `track` whose payload starts with an SShd / SSbd header at `rate`.
	fn audio_pes(track: u8, rate: u32) -> Vec<u8> {
		let mut h = Vec::new();
		h.extend_from_slice(b"SShd");
		for v in [0x18u32, 0x10, rate, 2, 32] {
			h.extend_from_slice(&v.to_le_bytes());
		}
		h.extend_from_slice(&[0xff; 8]);
		h.extend_from_slice(b"SSbd");
		h.extend_from_slice(&64u32.to_le_bytes());
		h.extend_from_slice(&[0u8; 64]);
		let mut body = vec![0x80, 0x00, 0x00, 0xff, 0xa1, 0x00, track];
		body.extend_from_slice(&h);
		let mut p = vec![0, 0, 1, 0xbd];
		p.extend_from_slice(&(body.len() as u16).to_be_bytes());
		p.extend_from_slice(&body);
		p
	}

	/// The stream runs at the header's rate; a missing or nonsense header falls back to 48 kHz.
	#[test]
	fn the_stream_rate_is_the_headers() {
		assert_eq!(stream_rate(Some(44100)), 44100);
		assert_eq!(stream_rate(Some(48000)), 48000);
		assert_eq!(stream_rate(None), DEFAULT_RATE);
		assert_eq!(stream_rate(Some(0)), DEFAULT_RATE);
		assert_eq!(stream_rate(Some(1_000_000)), DEFAULT_RATE);
	}

	/// The probe finds the chosen track's header among the other tracks' packets, and None when the track is not there.
	#[test]
	fn the_probe_reads_the_chosen_tracks_rate() {
		let mut s = vec![0, 0, 1, 0xe0, 0, 3, 0x80, 0, 0];
		s.extend(audio_pes(2, 48000));
		s.extend(audio_pes(0, 44100));
		s.extend(audio_pes(5, 32000));
		assert_eq!(probe_rate(&mut PssDemuxer::new(&s[..]), 0), Some(44100));
		assert_eq!(probe_rate(&mut PssDemuxer::new(&s[..]), 2), Some(48000));
		assert_eq!(probe_rate(&mut PssDemuxer::new(&s[..]), 5), Some(32000));
		assert_eq!(probe_rate(&mut PssDemuxer::new(&s[..]), 3), None);
	}

	/// The clock arithmetic at both frame rates and both audio rates: the audio of k video frames (1470 / 1764 / 1600 / 1920 samples
	/// each) is exactly k frame periods of 90 kHz ticks (3000 at 30 fps, 3600 at 25 fps), with no rounding that grows over 5 minutes.
	/// With the track's own rate the picture never drifts from the sound; the old fixed 48 kHz stream ran a 44.1 kHz track's audio
	/// 8.8 % ahead of its pictures and out of audio 4.1 s before the end of the 51.2 s movie (GitHub #7).
	#[test]
	fn the_audio_clock_matches_the_pictures_at_both_rates() {
		for (rate, fps, ticks) in [(44100u64, 30u64, 3000u64), (44100, 25, 3600), (48000, 30, 3000), (48000, 25, 3600)] {
			let spf = rate / fps;
			assert_eq!(spf * fps, rate, "whole samples per frame");
			for k in [1u64, 2, 7, 1000, 300 * fps] {
				assert_eq!(heard_ticks(11043, k * spf, rate as u32, 0.0), 11043 + k * ticks, "{rate} Hz, {fps} fps, frame {k}");
			}
		}
		// Played at 48 kHz, a 44.1 kHz track's sample s is heard when the clock says s / 48000 s: at the picture of 10 s the speech is
		// at 10.884 s, and the last of the movie's 2 260 963 samples (51.269 s of audio) is heard at 47.10 s of its pictures.
		let (track, audio_s) = (44100.0f64, 2_260_963.0f64);
		let at_10 = 10.0 * 48000.0 / track;
		assert!((at_10 - 10.0 - 0.884).abs() < 0.001, "{at_10}");
		assert!((audio_s / 48000.0 - 47.10).abs() < 0.01 && (audio_s / track - 51.269).abs() < 0.001);
	}
}

