use std::path::{Path, PathBuf};

use super::*;

/// A meeting folder with a published transcript, unique per test: the notes
/// claim is per id, and tests in one process run in parallel.
fn meeting(name: &str) -> PathBuf {
    let id = format!("1790000000000-{}", 5_000 + unique());
    let directory = std::env::temp_dir()
        .join(format!(
            "hex-meeting-compress-{name}-{}",
            std::process::id()
        ))
        .join(&id);
    let _ = fs::remove_dir_all(&directory);
    fs::create_dir_all(&directory).unwrap();
    let fixture =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/meetings/1790000000000-1001");
    for file in ["manifest.json", "transcript.ndjson", "transcript.md"] {
        fs::copy(fixture.join(file), directory.join(file)).unwrap();
    }
    let mut manifest = read_manifest(&directory).unwrap();
    manifest.id = id;
    write_manifest(&directory, &manifest).unwrap();
    directory
}

fn unique() -> u32 {
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// Speech-like audio: a few tones under a slow envelope.
fn signal(frames: usize, peak: f32) -> Vec<f32> {
    (0..frames)
        .map(|index| {
            let t = index as f32 / RATE as f32;
            let envelope = (t * 3.0).sin().abs();
            let tone = (t * 220.0 * std::f32::consts::TAU).sin() * 0.6
                + (t * 1_330.0 * std::f32::consts::TAU).sin() * 0.3;
            peak * envelope * tone / 0.9
        })
        .collect()
}

fn write_wav(path: &Path, samples: &[f32], rate: u32) {
    let spec = WavSpec {
        channels: 1,
        sample_rate: rate,
        bits_per_sample: 32,
        sample_format: SampleFormat::Float,
    };
    let mut writer = WavWriter::create(path, spec).unwrap();
    for sample in samples {
        writer.write_sample(*sample).unwrap();
    }
    writer.finalize().unwrap();
}

fn read_wav(path: &Path) -> Vec<f32> {
    WavReader::open(path)
        .unwrap()
        .into_samples::<f32>()
        .map(Result::unwrap)
        .collect()
}

/// Gives the meeting's `track` these samples and names them in its manifest.
fn record(directory: &Path, source: Track, samples: &[f32]) {
    let mut manifest = read_manifest(directory).unwrap();
    let track = source.of(&mut manifest);
    write_wav(&directory.join(&track.file), samples, RATE);
    track.samples = samples.len() as u64;
    write_manifest(directory, &manifest).unwrap();
}

fn decoded(path: &Path) -> Vec<f32> {
    let codec = Codec::of(path.to_str().unwrap()).unwrap();
    let mut samples = Vec::new();
    let frames = decode(path, codec, |block| {
        samples.extend_from_slice(block);
        Ok(())
    })
    .unwrap();
    assert_eq!(frames, samples.len() as u64);
    samples
}

/// An odd length, so the last FLAC block and the last Opus frame are short.
const FRAMES: usize = RATE as usize * 3 + 1_234;

#[test]
fn flac_keeps_every_sample_to_sixteen_bits() {
    let directory = meeting("flac-round-trip");
    let wav = directory.join("system.wav");
    let samples = signal(FRAMES, 0.8);
    write_wav(&wav, &samples, RATE);
    let flac = directory.join("system.flac");
    encode(&wav, &flac, MeetingAudioFormat::Flac).unwrap();

    // Symphonia refuses flacenc's own block sizes for a short last block;
    // this decodes through it.
    let back = decoded(&flac);
    assert_eq!(back.len(), FRAMES);
    for (original, copy) in samples.iter().zip(&back) {
        assert!(
            (original - copy).abs() <= 1.0 / 32_767.0,
            "{original} vs {copy}"
        );
    }
    assert!(fs::metadata(&flac).unwrap().len() < fs::metadata(&wav).unwrap().len() / 2);
}

#[test]
fn flac_scales_a_track_that_peaks_past_full_scale_instead_of_clipping() {
    let directory = meeting("flac-peaks");
    let wav = directory.join("system.wav");
    let samples = signal(FRAMES, 2.0);
    write_wav(&wav, &samples, RATE);
    let flac = directory.join("system.flac");
    encode(&wav, &flac, MeetingAudioFormat::Flac).unwrap();

    let back = decoded(&flac);
    let peak = back
        .iter()
        .fold(0_f32, |peak, sample| peak.max(sample.abs()));
    assert!(peak > 0.99 && peak <= 1.0, "peak {peak}");
    // Halved, not flattened: the loudest sample's neighbours keep their shape.
    let loudest = samples
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.abs().total_cmp(&b.1.abs()))
        .unwrap()
        .0;
    let ratio = back[loudest - 3] / samples[loudest - 3];
    assert!((ratio - back[loudest] / samples[loudest]).abs() < 1e-3);
}

#[test]
fn opus_decodes_to_exactly_the_recorded_frames_at_either_bitrate() {
    let directory = meeting("opus-round-trip");
    let wav = directory.join("system.wav");
    let samples = signal(FRAMES, 0.8);
    write_wav(&wav, &samples, RATE);
    let mut sizes = Vec::new();
    for format in [MeetingAudioFormat::Opus32, MeetingAudioFormat::Opus24] {
        let opus = directory.join(format!("{format:?}.opus"));
        encode(&wav, &opus, format).unwrap();
        let back = decoded(&opus);
        assert_eq!(back.len(), FRAMES, "{format:?}");
        // Lossy, but the same audio: well correlated with the original.
        let dot: f32 = samples.iter().zip(&back).map(|(a, b)| a * b).sum();
        let energy: f32 = samples.iter().map(|a| a * a).sum();
        assert!(
            dot / energy > 0.8,
            "{format:?} correlation {}",
            dot / energy
        );
        sizes.push(fs::metadata(&opus).unwrap().len());
    }
    assert!(sizes[1] < sizes[0], "24 kb/s should be smaller: {sizes:?}");
    assert!(sizes[0] < fs::metadata(&wav).unwrap().len() / 10);
}

#[test]
fn a_finished_meeting_s_tracks_become_the_chosen_format_and_the_wavs_go() {
    let directory = meeting("convert");
    let system = signal(FRAMES, 0.5);
    let microphone = signal(RATE as usize, 0.3);
    record(&directory, Track::System, &system);
    record(&directory, Track::Microphone, &microphone);

    assert!(compress_meeting(&directory, MeetingAudioFormat::Flac).unwrap());

    let manifest = read_manifest(&directory).unwrap();
    assert_eq!(manifest.system.file, "system.flac");
    assert_eq!(manifest.microphone.file, "microphone.flac");
    assert_eq!(manifest.system.samples, FRAMES as u64);
    for name in ["system.wav", "microphone.wav", "system.flac.partial"] {
        assert!(!directory.join(name).exists(), "{name} is left");
    }
    assert_eq!(decoded(&directory.join("system.flac")).len(), FRAMES);
    assert_eq!(
        decoded(&directory.join("microphone.flac")).len(),
        microphone.len()
    );

    // A second pass finds nothing left to do.
    assert!(!compress_meeting(&directory, MeetingAudioFormat::Opus24).unwrap());
    assert_eq!(
        read_manifest(&directory).unwrap().system.file,
        "system.flac"
    );
}

#[test]
fn an_empty_track_and_a_wav_hex_did_not_record_stay_as_they_are() {
    let directory = meeting("skip");
    // The fixture's microphone recorded nothing.
    write_wav(&directory.join("microphone.wav"), &[], RATE);
    // 48 kHz is not what Hex records.
    let mut manifest = read_manifest(&directory).unwrap();
    write_wav(&directory.join("system.wav"), &signal(48_000, 0.5), 48_000);
    manifest.system.samples = 48_000;
    write_manifest(&directory, &manifest).unwrap();

    assert!(!compress_meeting(&directory, MeetingAudioFormat::Opus32).unwrap());
    let manifest = read_manifest(&directory).unwrap();
    assert_eq!(manifest.system.file, "system.wav");
    assert_eq!(manifest.microphone.file, "microphone.wav");
    assert!(directory.join("system.wav").is_file());
    assert!(directory.join("microphone.wav").is_file());
}

#[test]
fn a_meeting_that_is_busy_or_unfinished_keeps_its_wavs() {
    let directory = meeting("busy");
    record(&directory, Track::System, &signal(RATE as usize, 0.5));
    let id = read_manifest(&directory).unwrap().id;

    let claim = InProgress::claim(&id).unwrap();
    assert!(compress_meeting(&directory, MeetingAudioFormat::Flac).is_err());
    drop(claim);

    fs::write(directory.join(FINAL_PENDING_FILE), b"").unwrap();
    assert!(compress_meeting(&directory, MeetingAudioFormat::Flac).is_err());
    fs::remove_file(directory.join(FINAL_PENDING_FILE)).unwrap();

    let mut manifest = read_manifest(&directory).unwrap();
    manifest.audio_removed_at_ms = Some(1);
    write_manifest(&directory, &manifest).unwrap();
    assert!(!compress_meeting(&directory, MeetingAudioFormat::Flac).unwrap());

    assert_eq!(read_manifest(&directory).unwrap().system.file, "system.wav");
    assert!(directory.join("system.wav").is_file());
}

#[test]
fn a_wav_left_beside_a_compressed_track_is_removed() {
    let directory = meeting("stray");
    record(&directory, Track::System, &signal(RATE as usize, 0.5));
    assert!(compress_meeting(&directory, MeetingAudioFormat::Opus32).unwrap());
    assert_eq!(
        read_manifest(&directory).unwrap().system.file,
        "system.opus"
    );

    // As a crash after the manifest named the copy, before the WAV went.
    write_wav(
        &directory.join("system.wav"),
        &signal(RATE as usize, 0.5),
        RATE,
    );
    assert!(!compress_meeting(&directory, MeetingAudioFormat::Opus32).unwrap());
    assert!(!directory.join("system.wav").exists());
    assert!(directory.join("system.opus").is_file());
}

#[test]
fn transcribing_again_reads_compressed_tracks_back_as_wavs_for_the_run_only() {
    let directory = meeting("restore");
    let system = signal(FRAMES, 0.5);
    record(&directory, Track::System, &system);
    assert!(compress_meeting(&directory, MeetingAudioFormat::Flac).unwrap());
    let manifest = read_manifest(&directory).unwrap();

    let restored = Restored::new(&directory, &manifest).unwrap();
    assert_eq!(restored.manifest().system.file, "system.wav");
    // The microphone recorded nothing and was never converted.
    assert_eq!(restored.manifest().microphone.file, "microphone.wav");
    let back = read_wav(&directory.join("system.wav"));
    assert_eq!(back.len(), FRAMES);
    assert!((back[RATE as usize] - system[RATE as usize]).abs() <= 1.0 / 32_767.0);
    // What is saved still names the compressed copy.
    assert_eq!(
        read_manifest(&directory).unwrap().system.file,
        "system.flac"
    );
    drop(restored);

    assert!(!directory.join("system.wav").exists());
    assert!(!directory.join("system.wav.partial").exists());
    assert!(directory.join("system.flac").is_file());
}

#[test]
fn every_format_names_a_codec_its_files_are_read_as() {
    for format in MeetingAudioFormat::ALL {
        let codec = Codec::from(format);
        assert_eq!(
            Codec::of(&format!("system.{}", codec.extension())),
            Some(codec)
        );
    }
    assert_eq!(Codec::of("system.wav"), Some(Codec::Wav));
    assert_eq!(Codec::of("system.flac.partial"), None);
}
