//! Text formatting and file categories.
use spacelens::format::*;
use std::time::{Duration, SystemTime};

fn at(secs: u64) -> Option<SystemTime> {
    Some(SystemTime::UNIX_EPOCH + Duration::from_secs(secs))
}

#[test]
fn sizes_are_human_readable() {
    assert_eq!(human(0), "0 B");
    assert_eq!(human(1023), "1023 B");
    assert_eq!(human(1024), "1.00 KB");
    assert_eq!(human(1536), "1.50 KB");
    assert_eq!(human(10 * 1024), "10.0 KB");
    assert_eq!(human(100 * 1024), "100 KB");
    assert_eq!(human(1 << 20), "1.00 MB");
    assert_eq!(human(5 << 30), "5.00 GB");
    assert_eq!(human(3 << 40), "3.00 TB");
    assert_eq!(human(u64::MAX), "16384 PB");
}

#[test]
fn numbers_use_dots_as_thousands_separator() {
    assert_eq!(num(0), "0");
    assert_eq!(num(999), "999");
    assert_eq!(num(1_000), "1.000");
    assert_eq!(num(12_345), "12.345");
    assert_eq!(num(1_234_567), "1.234.567");
}

#[test]
fn dates_are_day_month_year() {
    assert_eq!(date(at(0)), "01/01/1970");
    assert_eq!(date(at(951_782_400)), "29/02/2000", "leap day");
    assert_eq!(date(at(1_766_188_800)), "20/12/2025");
    assert_eq!(date(at(1_735_689_599)), "31/12/2024", "last second of the year");
    assert_eq!(date(None), "—");
    assert_eq!(date(Some(SystemTime::UNIX_EPOCH - Duration::from_secs(1))), "—", "before 1970 is unknown");
}

#[test]
fn extensions_map_to_categories() {
    for (ext, cat) in [
        ("mp4", 0), ("mkv", 0), ("png", 1), ("jpg", 1), ("mp3", 2), ("flac", 2), ("pdf", 3), ("docx", 3),
        ("zip", 4), ("iso", 4), ("exe", 5), ("dll", 5), ("rs", 6), ("json", 6), ("", 7), ("xyz", 7),
    ] {
        assert_eq!(category(ext), cat, ".{ext}");
        assert!(cat < CATEGORY_NAMES.len());
    }
}

#[test]
fn category_names_are_in_portuguese() {
    assert_eq!(CATEGORY_NAMES, ["Vídeos", "Imagens", "Áudio", "Documentos", "Compactados", "Programas", "Código", "Outros"]);
}
