//! Labs › Compress meeting audio strings: the Labs card and its format
//! picker.
//!
//! Not yet reviewed by native speakers, like their neighbouring tables.

/// Columns: Polish, Chinese (Simplified), Japanese, German, Spanish, Ukrainian.
#[rustfmt::skip]
pub(super) const TRANSLATIONS: &[(&str, [&str; 6])] = &[
    ("Compress meeting audio", ["Kompresuj dźwięk spotkań", "压缩会议音频", "会議の音声を圧縮", "Meeting-Audio komprimieren", "Comprimir el audio de las reuniones", "Стискати аудіо зустрічей"]),
    ("Keep finished meetings' audio as FLAC or Opus instead of WAV, so it takes a fraction of the space", ["Przechowuj dźwięk zakończonych spotkań jako FLAC lub Opus zamiast WAV, aby zajmował ułamek miejsca", "将已结束会议的音频保存为 FLAC 或 Opus 而不是 WAV，只占用一小部分空间", "終了した会議の音声を WAV ではなく FLAC または Opus で保存し、使う容量を大幅に減らします", "Bewahre das Audio beendeter Meetings als FLAC oder Opus statt als WAV auf, sodass es nur einen Bruchteil des Platzes belegt", "Guarda el audio de las reuniones terminadas como FLAC u Opus en lugar de WAV, para que ocupe una fracción del espacio", "Зберігайте аудіо завершених зустрічей у FLAC або Opus замість WAV, щоб воно займало лише частку місця"]),
    ("Format", ["Format", "格式", "形式", "Format", "Formato", "Формат"]),
    ("FLAC", ["FLAC", "FLAC", "FLAC", "FLAC", "FLAC", "FLAC"]),
    ("Opus 32 kb/s", ["Opus 32 kb/s", "Opus 32 kb/s", "Opus 32 kb/s", "Opus 32 kbit/s", "Opus 32 kb/s", "Opus 32 кбіт/с"]),
    ("Opus 24 kb/s", ["Opus 24 kb/s", "Opus 24 kb/s", "Opus 24 kb/s", "Opus 24 kbit/s", "Opus 24 kb/s", "Opus 24 кбіт/с"]),
];

pub(super) const FRENCH: &[(&str, &str)] = &[
    ("Compress meeting audio", "Compresser l’audio des réunions"),
    (
        "Keep finished meetings' audio as FLAC or Opus instead of WAV, so it takes a fraction of the space",
        "Conservez l’audio des réunions terminées en FLAC ou Opus au lieu de WAV, pour qu’il n’occupe qu’une fraction de l’espace",
    ),
    ("Format", "Format"),
    ("FLAC", "FLAC"),
    ("Opus 32 kb/s", "Opus 32 kb/s"),
    ("Opus 24 kb/s", "Opus 24 kb/s"),
];

pub(super) const PORTUGUESE: &[(&str, &str)] = &[
    ("Compress meeting audio", "Comprimir o áudio das reuniões"),
    (
        "Keep finished meetings' audio as FLAC or Opus instead of WAV, so it takes a fraction of the space",
        "Guarde o áudio das reuniões terminadas como FLAC ou Opus em vez de WAV, para ocupar uma fração do espaço",
    ),
    ("Format", "Formato"),
    ("FLAC", "FLAC"),
    ("Opus 32 kb/s", "Opus 32 kb/s"),
    ("Opus 24 kb/s", "Opus 24 kb/s"),
];

pub(super) const RUSSIAN: &[(&str, &str)] = &[
    ("Compress meeting audio", "Сжимать аудио встреч"),
    (
        "Keep finished meetings' audio as FLAC or Opus instead of WAV, so it takes a fraction of the space",
        "Храните аудио завершённых встреч в FLAC или Opus вместо WAV, чтобы оно занимало лишь малую часть места",
    ),
    ("Format", "Формат"),
    ("FLAC", "FLAC"),
    ("Opus 32 kb/s", "Opus 32 кбит/с"),
    ("Opus 24 kb/s", "Opus 24 кбит/с"),
];

pub(super) const HUNGARIAN: &[(&str, &str)] = &[
    (
        "Compress meeting audio",
        "Megbeszélések hangjának tömörítése",
    ),
    (
        "Keep finished meetings' audio as FLAC or Opus instead of WAV, so it takes a fraction of the space",
        "A befejezett megbeszélések hangja WAV helyett FLAC vagy Opus formátumban marad meg, így a hely töredékét foglalja",
    ),
    ("Format", "Formátum"),
    ("FLAC", "FLAC"),
    ("Opus 32 kb/s", "Opus 32 kb/s"),
    ("Opus 24 kb/s", "Opus 24 kb/s"),
];

pub(super) const TURKISH: &[(&str, &str)] = &[
    ("Compress meeting audio", "Toplantı sesini sıkıştır"),
    (
        "Keep finished meetings' audio as FLAC or Opus instead of WAV, so it takes a fraction of the space",
        "Biten toplantıların sesini WAV yerine FLAC veya Opus olarak saklayın; böylece alanın küçük bir kısmını kaplar",
    ),
    ("Format", "Biçim"),
    ("FLAC", "FLAC"),
    ("Opus 32 kb/s", "Opus 32 kb/sn"),
    ("Opus 24 kb/s", "Opus 24 kb/sn"),
];
