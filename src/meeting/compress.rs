//! Labs › Compress meeting audio (#2886): a finished meeting's WAV tracks
//! re-encoded in the background as 16-bit FLAC or Ogg Opus, and the WAVs
//! removed once each copy decodes back to exactly as many samples.
//!
//! Only a Complete meeting with its final transcript published, its audio
//! not expired, and idle in every process is converted, and only while no
//! meeting records. The notes claim is held for the whole meeting, so
//! Transcribe again, transcript edits, Delete, and both expiries wait for it.
//!
//! Each track is written to `<stem>.<ext>.partial`, synced, decoded back
//! and checked, renamed into place, and only then named in the manifest; the
//! WAV goes last. A crash at any point leaves the manifest naming a file
//! that exists: a leftover `.partial` is written over on the next pass, and
//! a WAV beside the compressed track the manifest names is removed.
//!
//! Audio expiry and Delete follow the manifest's file names. Transcribe
//! again, whose final pass and speaker naming read WAVs (speaker naming reads
//! spans of `system.wav` by name), first decodes compressed tracks back to
//! WAVs at their recorded names with [`Restored`], and removes them when the
//! run ends. Reading compressed audio never depends on the lab being on.

use std::fs::{self, File, OpenOptions};
use std::io::{BufReader, BufWriter, Write as _};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use color_eyre::eyre::{Result, WrapErr, eyre};
use hound::{SampleFormat, WavReader, WavSpec, WavWriter};

use super::notes::InProgress;
use super::{
    FINAL_PENDING_FILE, MeetingManifest, MeetingStatus, TrackManifest, final_transcript_exists,
    list_all, meeting_is_active, read_manifest, root, write_manifest,
};
use crate::app_settings::MeetingAudioFormat;

/// Hex records every meeting track as 16 kHz mono float; a WAV in any other
/// shape stays as it is.
const RATE: u32 = 16_000;
/// 20 ms Opus packets.
const OPUS_FRAME: usize = RATE as usize / 50;
const PARTIAL: &str = "partial";
/// How often the watcher looks for meetings to convert; a meeting that just
/// finished waits at most this long.
const INTERVAL: Duration = Duration::from_secs(10 * 60);

/// Whether a pass is running, so the watcher never starts a second one.
static RUNNING: AtomicBool = AtomicBool::new(false);

/// What a track file is, from its extension.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Codec {
    Wav,
    Flac,
    Opus,
}

impl Codec {
    fn of(file: &str) -> Option<Self> {
        match Path::new(file).extension()?.to_str()? {
            "wav" => Some(Self::Wav),
            "flac" => Some(Self::Flac),
            "opus" => Some(Self::Opus),
            _ => None,
        }
    }

    const fn extension(self) -> &'static str {
        match self {
            Self::Wav => "wav",
            Self::Flac => "flac",
            Self::Opus => "opus",
        }
    }
}

impl From<MeetingAudioFormat> for Codec {
    fn from(format: MeetingAudioFormat) -> Self {
        match format {
            MeetingAudioFormat::Flac => Self::Flac,
            MeetingAudioFormat::Opus32 | MeetingAudioFormat::Opus24 => Self::Opus,
        }
    }
}

const fn opus_bitrate(format: MeetingAudioFormat) -> i32 {
    match format {
        MeetingAudioFormat::Opus24 => 24_000,
        MeetingAudioFormat::Flac | MeetingAudioFormat::Opus32 => 32_000,
    }
}

/// When the meetings watcher next starts a pass: every [`INTERVAL`], and at
/// once when the lab is turned on or its format changes.
#[derive(Default)]
pub(crate) struct Schedule {
    last: Option<(Instant, Option<MeetingAudioFormat>)>,
}

impl Schedule {
    /// Starts a pass when one is due and no meeting records.
    pub(crate) fn poll(&mut self, recording: bool) {
        let format = crate::labs::compress_meeting_audio();
        if recording
            || self
                .last
                .is_some_and(|(at, last)| last == format && at.elapsed() < INTERVAL)
        {
            return;
        }
        self.last = Some((Instant::now(), format));
        kick();
    }

    pub(crate) fn next_due(&self) -> Duration {
        self.last.map_or(Duration::ZERO, |(at, _)| {
            INTERVAL.saturating_sub(at.elapsed())
        })
    }
}

/// Starts a background pass over every finished meeting when the lab is
/// on, no meeting records, and no pass is running. Never blocks the caller.
fn kick() {
    let Some(format) = crate::labs::compress_meeting_audio() else {
        return;
    };
    if super::recording() || RUNNING.swap(true, Ordering::AcqRel) {
        return;
    }
    let spawned = std::thread::Builder::new()
        .name("meeting-audio-compress".into())
        .spawn(move || {
            crate::transcription::background_priority::deprioritize_background_thread();
            match compress_all(format) {
                Ok(0) => {}
                Ok(count) => tracing::info!(count, "compressed meeting audio"),
                Err(error) => tracing::warn!(%error, "could not compress meeting audio"),
            }
            RUNNING.store(false, Ordering::Release);
        });
    if let Err(error) = spawned {
        RUNNING.store(false, Ordering::Release);
        tracing::warn!(%error, "could not start compressing meeting audio");
    }
}

/// Converts every eligible meeting's WAV tracks, oldest first, and returns
/// how many meetings changed. Stops early when a meeting starts recording or
/// Hex quits.
fn compress_all(format: MeetingAudioFormat) -> Result<usize> {
    let root = root()?;
    let mut meetings = list_all()?;
    meetings.reverse();
    let mut changed = 0;
    for meeting in &meetings {
        if super::recording() || crate::desktop::process_exit::quitting() {
            break;
        }
        if !eligible(meeting) {
            continue;
        }
        match compress_meeting(&root.join(&meeting.id), format) {
            Ok(true) => changed += 1,
            Ok(false) => {}
            Err(error) => {
                tracing::info!(%error, meeting = meeting.id, "kept a meeting's audio as it was");
            }
        }
    }
    Ok(changed)
}

/// A quick check from a listed manifest; [`compress_meeting`] checks again
/// under the claim.
fn eligible(manifest: &MeetingManifest) -> bool {
    manifest.status == MeetingStatus::Complete
        && manifest.audio_removed_at_ms.is_none()
        && [&manifest.system, &manifest.microphone]
            .iter()
            .any(|track| track.samples > 0)
}

/// Converts one meeting's WAV tracks and removes stray WAVs beside tracks
/// already converted. Returns whether a track changed.
fn compress_meeting(directory: &Path, format: MeetingAudioFormat) -> Result<bool> {
    let manifest = read_manifest(directory)?;
    let _claim = InProgress::claim(&manifest.id).ok_or_else(|| eyre!("the meeting is busy"))?;
    if meeting_is_active(directory) != Some(false) {
        return Err(eyre!("the meeting is recording"));
    }
    if directory.join(FINAL_PENDING_FILE).exists() || !final_transcript_exists(directory) {
        return Err(eyre!("its final transcript is not published"));
    }
    let manifest = read_manifest(directory)?;
    if !eligible(&manifest) {
        return Ok(false);
    }
    let mut changed = false;
    for source in [Track::System, Track::Microphone] {
        if crate::desktop::process_exit::quitting() {
            break;
        }
        changed |= compress_track(directory, source, format)?;
    }
    Ok(changed)
}

#[derive(Clone, Copy, Debug)]
enum Track {
    System,
    Microphone,
}

impl Track {
    fn of(self, manifest: &mut MeetingManifest) -> &mut TrackManifest {
        match self {
            Self::System => &mut manifest.system,
            Self::Microphone => &mut manifest.microphone,
        }
    }
}

fn compress_track(directory: &Path, source: Track, format: MeetingAudioFormat) -> Result<bool> {
    let mut manifest = read_manifest(directory)?;
    let track = source.of(&mut manifest).clone();
    let Some(codec) = Codec::of(&track.file) else {
        return Ok(false);
    };
    let wav = directory
        .join(&track.file)
        .with_extension(Codec::Wav.extension());
    if codec != Codec::Wav {
        remove_stray_wav(directory, &wav)?;
        return Ok(false);
    }
    if track.samples == 0 || !wav.is_file() {
        return Ok(false);
    }
    let Some(samples) = recorded_samples(&wav)? else {
        return Ok(false);
    };
    let target = Codec::from(format);
    let compressed = wav.with_extension(target.extension());
    let partial = compressed.with_extension(format!("{}.{PARTIAL}", target.extension()));
    let _ = fs::remove_file(&partial);
    let written = encode(&wav, &partial, format).and_then(|()| {
        crate::durable::sync_file(&partial)?;
        let decoded = decode(&partial, target, |_| Ok(()))?;
        if decoded != samples {
            return Err(eyre!(
                "the {} copy decodes to {decoded} samples, not {samples}",
                target.extension()
            ));
        }
        Ok(())
    });
    if let Err(error) = written {
        let _ = fs::remove_file(&partial);
        return Err(error);
    }
    crate::durable::rename_atomic(&partial, &compressed)?;
    crate::durable::sync_directory(directory)?;
    // Re-read so concurrent manifest updates are not lost.
    let mut manifest = read_manifest(directory)?;
    source.of(&mut manifest).file = file_name(&compressed)?;
    write_manifest(directory, &manifest)?;
    fs::remove_file(&wav)?;
    crate::durable::sync_directory(directory)?;
    tracing::info!(
        meeting = manifest.id,
        track = ?source,
        format = target.extension(),
        "compressed a meeting track"
    );
    Ok(true)
}

/// A WAV beside a converted track is a copy: left by a crash between the
/// manifest naming the compressed file and the WAV's removal, or by a
/// Transcribe again run that ended without cleaning up.
fn remove_stray_wav(directory: &Path, wav: &Path) -> Result<()> {
    match fs::remove_file(wav) {
        Ok(()) => {
            tracing::info!(path = %wav.display(), "removed a WAV copy of a compressed track");
            crate::durable::sync_directory(directory)?;
            Ok(())
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error.into()),
    }
}

fn file_name(path: &Path) -> Result<String> {
    path.file_name()
        .and_then(|name| name.to_str())
        .map(str::to_owned)
        .ok_or_else(|| eyre!("{} has no file name", path.display()))
}

/// The frames of a WAV Hex recorded (16 kHz mono float), or None for a WAV
/// in any other shape, which stays as it is.
fn recorded_samples(path: &Path) -> Result<Option<u64>> {
    let reader =
        WavReader::open(path).wrap_err_with(|| format!("could not read {}", path.display()))?;
    let spec = reader.spec();
    let recorded = spec.channels == 1
        && spec.sample_rate == RATE
        && spec.sample_format == SampleFormat::Float
        && spec.bits_per_sample == 32;
    Ok(recorded.then(|| u64::from(reader.duration())))
}

fn open_wav(path: &Path) -> Result<WavReader<BufReader<File>>> {
    WavReader::open(path).wrap_err_with(|| format!("could not read {}", path.display()))
}

/// An owner-only file for writing, created or emptied.
fn create_private(path: &Path) -> Result<File> {
    let mut options = OpenOptions::new();
    options.create(true).truncate(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options
        .open(path)
        .wrap_err_with(|| format!("could not write {}", path.display()))
}

fn encode(wav: &Path, output: &Path, format: MeetingAudioFormat) -> Result<()> {
    match format {
        MeetingAudioFormat::Flac => encode_flac(wav, output),
        MeetingAudioFormat::Opus32 | MeetingAudioFormat::Opus24 => {
            encode_opus(wav, output, opus_bitrate(format))
        }
    }
}

/// 16-bit FLAC. Float audio can peak past full scale, which 16 bits would
/// clip, so a track that does is scaled down to fit instead.
fn encode_flac(wav: &Path, output: &Path) -> Result<()> {
    use flacenc::component::BitRepr as _;
    use flacenc::error::Verify as _;

    let mut peak = 0_f32;
    for sample in open_wav(wav)?.into_samples::<f32>() {
        peak = peak.max(sample?.abs());
    }
    let scale = if peak > 1.0 { 1.0 / peak } else { 1.0 };
    let reader = open_wav(wav)?;
    let source = FlacSource {
        len: reader.duration() as usize,
        samples: reader.into_samples(),
        scale,
        block: Vec::new(),
    };
    let config = flacenc::config::Encoder::default()
        .into_verified()
        .map_err(|(_, error)| eyre!("invalid FLAC settings: {error:?}"))?;
    let block_size = config.block_size;
    let mut stream = flacenc::encode_with_fixed_block_size(&config, source, block_size)
        .map_err(|error| eyre!("could not encode FLAC: {error:?}"))?;
    // flacenc records the short last block as the minimum block size, which
    // the format exempts the last block from; Symphonia then refuses the
    // file. The reference encoder writes the fixed size for both.
    stream
        .stream_info_mut()
        .set_block_sizes(block_size, block_size)
        .map_err(|error| eyre!("could not encode FLAC: {error:?}"))?;
    let mut sink = flacenc::bitsink::ByteSink::new();
    stream
        .write(&mut sink)
        .map_err(|error| eyre!("could not encode FLAC: {error:?}"))?;
    let mut file = create_private(output)?;
    file.write_all(sink.as_slice())?;
    Ok(())
}

/// A WAV's float samples as 16-bit integers, a block at a time, so a long
/// track never loads whole.
struct FlacSource {
    samples: hound::WavIntoSamples<BufReader<File>, f32>,
    len: usize,
    scale: f32,
    block: Vec<i32>,
}

impl flacenc::source::Source for FlacSource {
    fn channels(&self) -> usize {
        1
    }

    fn bits_per_sample(&self) -> usize {
        16
    }

    fn sample_rate(&self) -> usize {
        RATE as usize
    }

    fn read_samples<F: flacenc::source::Fill>(
        &mut self,
        block_size: usize,
        dest: &mut F,
    ) -> Result<usize, flacenc::error::SourceError> {
        self.block.clear();
        for sample in self.samples.by_ref().take(block_size) {
            let sample = sample.map_err(flacenc::error::SourceError::from_io_error)?;
            self.block.push(to_i16(sample, self.scale));
        }
        dest.fill_interleaved(&self.block)?;
        Ok(self.block.len())
    }

    fn len_hint(&self) -> Option<usize> {
        Some(self.len)
    }
}

/// A float sample in 16 bits, scaled by 32 768 as decoders divide by it, so
/// decoding is the exact inverse to half a step; full scale clamps.
fn to_i16(sample: f32, scale: f32) -> i32 {
    (sample * scale * 32_768.0)
        .round()
        .clamp(-32_768.0, 32_767.0) as i32
}

/// Ogg Opus at `bitrate`, gapless: silence past the end flushes the
/// encoder's delay, and the last granule says where the audio stops, so it
/// decodes to exactly the WAV's frames (RFC 7845 §4.4).
fn encode_opus(wav: &Path, output: &Path, bitrate: i32) -> Result<()> {
    use opus_pure::{
        Application, MAX_PACKET_BYTES, OggOpusWriter, OpusEncoder, OpusHead, RateControl,
    };

    let opus = |error: opus_pure::Error| eyre!("could not encode Opus: {error}");
    let reader = open_wav(wav)?;
    let total = reader.duration() as usize;
    let mut samples = reader.into_samples::<f32>();
    let mut encoder = OpusEncoder::new(RATE as i32, 1, Application::Voip).map_err(opus)?;
    encoder.bitrate_bps = bitrate;
    encoder.rate_control = RateControl::Vbr;
    let head = OpusHead::for_encoder(&encoder, RATE);
    let ticks = 48_000 / RATE as usize;
    let frames = (total + usize::from(head.pre_skip).div_ceil(ticks)).div_ceil(OPUS_FRAME);
    let final_granule = u64::from(head.pre_skip) + (total * ticks) as u64;
    let file = BufWriter::new(create_private(output)?);
    let mut writer = OggOpusWriter::new(file, head).map_err(opus)?;
    let mut packet = vec![0_u8; MAX_PACKET_BYTES];
    let mut block = [0_f32; OPUS_FRAME];
    for index in 0..frames {
        for slot in &mut block {
            *slot = samples.next().transpose()?.unwrap_or(0.0);
        }
        let length = encoder
            .encode(&block, OPUS_FRAME, &mut packet)
            .map_err(opus)?;
        if index + 1 == frames {
            let duration = final_granule.saturating_sub(writer.granule() as u64);
            writer
                .write_packet_with_duration(&packet[..length], duration as u32)
                .map_err(opus)?;
        } else {
            writer.write_packet(&packet[..length]).map_err(opus)?;
        }
    }
    writer.finish().map_err(opus)?;
    Ok(())
}

/// Decodes a compressed track to 16 kHz mono float, handing `sink` a block
/// at a time, and returns how many frames it held.
fn decode(path: &Path, codec: Codec, sink: impl FnMut(&[f32]) -> Result<()>) -> Result<u64> {
    match codec {
        Codec::Flac => decode_flac(path, sink),
        Codec::Opus => decode_opus(path, sink),
        Codec::Wav => Err(eyre!("{} is not compressed", path.display())),
    }
}

fn decode_flac(path: &Path, mut sink: impl FnMut(&[f32]) -> Result<()>) -> Result<u64> {
    use symphonia::core::audio::SampleBuffer;
    use symphonia::core::codecs::DecoderOptions;
    use symphonia::core::errors::Error;
    use symphonia::core::formats::FormatOptions;
    use symphonia::core::io::MediaSourceStream;
    use symphonia::core::meta::MetadataOptions;
    use symphonia::core::probe::Hint;

    let file = File::open(path).wrap_err_with(|| format!("could not read {}", path.display()))?;
    let stream = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    hint.with_extension("flac");
    let mut format = symphonia::default::get_probe()
        .format(
            &hint,
            stream,
            &FormatOptions::default(),
            &MetadataOptions::default(),
        )
        .map_err(|error| eyre!("could not read {}: {error}", path.display()))?
        .format;
    let track = format
        .default_track()
        .ok_or_else(|| eyre!("{} has no audio", path.display()))?;
    let (id, params) = (track.id, track.codec_params.clone());
    if params.sample_rate != Some(RATE) || params.channels.map(|c| c.count()) != Some(1) {
        return Err(eyre!("{} is not 16 kHz mono", path.display()));
    }
    let mut decoder = symphonia::default::get_codecs()
        .make(&params, &DecoderOptions { verify: true })
        .map_err(|error| eyre!("could not decode {}: {error}", path.display()))?;
    let mut buffer: Option<SampleBuffer<f32>> = None;
    let mut frames = 0_u64;
    loop {
        let packet = match format.next_packet() {
            Ok(packet) => packet,
            Err(Error::IoError(error)) if error.kind() == std::io::ErrorKind::UnexpectedEof => {
                break;
            }
            Err(error) => return Err(eyre!("could not read {}: {error}", path.display())),
        };
        if packet.track_id() != id {
            continue;
        }
        let audio = decoder
            .decode(&packet)
            .map_err(|error| eyre!("could not decode {}: {error}", path.display()))?;
        let buffer =
            buffer.get_or_insert_with(|| SampleBuffer::new(audio.capacity() as u64, *audio.spec()));
        buffer.copy_interleaved_ref(audio);
        frames += buffer.samples().len() as u64;
        sink(buffer.samples())?;
    }
    if decoder.finalize().verify_ok == Some(false) {
        return Err(eyre!("{} fails its checksum", path.display()));
    }
    Ok(frames)
}

fn decode_opus(path: &Path, mut sink: impl FnMut(&[f32]) -> Result<()>) -> Result<u64> {
    use opus_pure::{MAX_PACKET_SAMPLES, OggOpusReader, Trim};

    let opus = |error: opus_pure::Error| eyre!("could not decode {}: {error}", path.display());
    let file = File::open(path).wrap_err_with(|| format!("could not read {}", path.display()))?;
    let mut reader = OggOpusReader::new(BufReader::new(file)).map_err(opus)?;
    if reader.head().channel_count != 1 {
        return Err(eyre!("{} is not mono", path.display()));
    }
    let mut decoder = reader.head().decoder(RATE as i32).map_err(opus)?;
    let mut trim = Trim::new(reader.head(), RATE as i32, 1).map_err(opus)?;
    let mut block = vec![0_f32; MAX_PACKET_SAMPLES];
    let mut frames = 0_u64;
    for packet in reader.packets() {
        let packet = packet.map_err(opus)?;
        let length = decoder
            .decode(&packet.data, MAX_PACKET_SAMPLES, &mut block)
            .map_err(opus)?;
        let kept = trim.keep(&packet, &block[..length]);
        frames += kept.len() as u64;
        sink(kept)?;
    }
    Ok(frames)
}

/// A meeting's compressed tracks decoded back to WAVs at their recorded
/// names for the length of a Transcribe again run, which reads WAVs, and
/// removed when this drops. Tracks still WAVs are used as they are.
pub(super) struct Restored {
    /// The manifest with every restored track named by its WAV, for the
    /// run's readers only; it is never written.
    manifest: MeetingManifest,
    created: Vec<PathBuf>,
}

impl Restored {
    /// Decodes `manifest`'s compressed tracks in `directory`. The caller
    /// holds the meeting's notes claim, so no pass converts or cleans up
    /// beside it.
    pub(super) fn new(directory: &Path, manifest: &MeetingManifest) -> Result<Self> {
        let mut restored = Self {
            manifest: manifest.clone(),
            created: Vec::new(),
        };
        for source in [Track::System, Track::Microphone] {
            let track = source.of(&mut restored.manifest);
            let Some(codec @ (Codec::Flac | Codec::Opus)) = Codec::of(&track.file) else {
                continue;
            };
            let compressed = directory.join(&track.file);
            let wav = compressed.with_extension(Codec::Wav.extension());
            track.file = file_name(&wav)?;
            if track.samples == 0 {
                continue;
            }
            restore(&compressed, codec, &wav)?;
            restored.created.push(wav);
        }
        Ok(restored)
    }

    pub(super) fn manifest(&self) -> &MeetingManifest {
        &self.manifest
    }
}

impl Drop for Restored {
    fn drop(&mut self) {
        for path in &self.created {
            if let Err(error) = fs::remove_file(path) {
                tracing::warn!(%error, path = %path.display(), "could not remove a restored WAV");
            }
        }
    }
}

/// Writes `compressed` as the 16 kHz mono float WAV Hex records, through a
/// `.partial` so a half-written WAV never sits at the track's name.
fn restore(compressed: &Path, codec: Codec, wav: &Path) -> Result<()> {
    let partial = wav.with_extension(format!("wav.{PARTIAL}"));
    let spec = WavSpec {
        channels: 1,
        sample_rate: RATE,
        bits_per_sample: 32,
        sample_format: SampleFormat::Float,
    };
    let written = (|| {
        let file = BufWriter::new(create_private(&partial)?);
        let mut writer = WavWriter::new(file, spec)?;
        decode(compressed, codec, |block| {
            for sample in block {
                writer.write_sample(*sample)?;
            }
            Ok(())
        })?;
        writer.finalize()?;
        crate::durable::rename_atomic(&partial, wav)?;
        Ok(())
    })();
    if written.is_err() {
        let _ = fs::remove_file(&partial);
    }
    written
}

#[cfg(test)]
#[path = "compress_tests.rs"]
mod tests;
