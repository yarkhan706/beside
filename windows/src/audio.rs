//! Plays the phone's sound on the PC.

use crate::protocol::{read_packet, read_u32, Packet};
use anyhow::{bail, Context, Result};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{BufferSize, SampleRate, StreamConfig};
use std::collections::VecDeque;
use std::net::TcpStream;
use std::sync::{Arc, Mutex};

const SAMPLE_RATE: u32 = 48_000;
const CHANNELS: usize = 2;
const SAMPLES_PER_MILLI: usize = SAMPLE_RATE as usize / 1000 * CHANNELS;
const TARGET_BUFFER: usize = 80 * SAMPLES_PER_MILLI;
const MAX_BUFFER: usize = 250 * SAMPLES_PER_MILLI;
/// The server sends 0 or 1 instead of a codec when it cannot capture sound.
const LAST_ERROR_CODE: u32 = 1;

/// Sound waiting to be played. Holds back a little to ride out uneven Wi-Fi.
#[derive(Default)]
struct SoundBuffer {
    samples: VecDeque<f32>,
    playing: bool,
}

impl SoundBuffer {
    fn push(&mut self, pcm: &[u8]) {
        let samples = pcm.chunks_exact(2).map(|pair| i16::from_le_bytes([pair[0], pair[1]]) as f32 / 32768.0);
        self.samples.extend(samples);
        if self.samples.len() > MAX_BUFFER {
            self.samples.drain(..self.samples.len() - TARGET_BUFFER);
        }
        self.playing |= self.samples.len() >= TARGET_BUFFER;
    }

    fn fill(&mut self, output: &mut [f32]) {
        for sample in output {
            let next = if self.playing { self.samples.pop_front() } else { None };
            self.playing = next.is_some();
            *sample = next.unwrap_or(0.0);
        }
    }
}

/// Runs until the connection closes.
pub fn play(mut socket: TcpStream) -> Result<()> {
    if read_u32(&mut socket)? <= LAST_ERROR_CODE {
        bail!("The phone could not share its sound");
    }
    let buffer = Arc::new(Mutex::new(SoundBuffer::default()));
    let _stream = start_output(buffer.clone())?;
    loop {
        if let Packet::Media(pcm) = read_packet(&mut socket)? {
            buffer.lock().unwrap().push(&pcm);
        }
    }
}

fn start_output(buffer: Arc<Mutex<SoundBuffer>>) -> Result<cpal::Stream> {
    let device = cpal::default_host().default_output_device().context("No sound output on this PC")?;
    let config = StreamConfig {
        channels: CHANNELS as u16,
        sample_rate: SampleRate(SAMPLE_RATE),
        buffer_size: BufferSize::Default,
    };
    let stream = device.build_output_stream(
        &config,
        move |output: &mut [f32], _| buffer.lock().unwrap().fill(output),
        |error| eprintln!("sound: {error}"),
        None,
    )?;
    stream.play()?;
    Ok(stream)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stays_silent_until_enough_is_buffered() {
        let mut buffer = SoundBuffer::default();
        buffer.push(&[0xff, 0x3f]);
        let mut output = [1.0; 4];
        buffer.fill(&mut output);
        assert_eq!(output, [0.0; 4]);
    }

    #[test]
    fn a_backlog_is_cut_down_to_stay_in_time() {
        let mut buffer = SoundBuffer::default();
        buffer.push(&vec![0; (MAX_BUFFER + 2) * 2]);
        assert_eq!(buffer.samples.len(), TARGET_BUFFER);
        assert!(buffer.playing);
    }
}
