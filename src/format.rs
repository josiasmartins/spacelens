//! Text formatting (sizes, numbers, dates) and file categories.

use std::time::SystemTime;

/// `1536` → `"1.50 KB"`.
pub fn human(bytes: u64) -> String {
    const UNITS: [&str; 6] = ["B", "KB", "MB", "GB", "TB", "PB"];
    let mut v = bytes as f64;
    let mut i = 0;
    while v >= 1024.0 && i < UNITS.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    match i {
        0 => format!("{bytes} B"),
        _ if v >= 100.0 => format!("{v:.0} {}", UNITS[i]),
        _ if v >= 10.0 => format!("{v:.1} {}", UNITS[i]),
        _ => format!("{v:.2} {}", UNITS[i]),
    }
}

/// `1234567` → `"1.234.567"` (Brazilian thousands separator).
pub fn num(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push('.');
        }
        out.push(c);
    }
    out
}

/// `dd/mm/yyyy` (UTC) or `"—"` when unknown.
pub fn date(t: Option<SystemTime>) -> String {
    let Some(d) = t.and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok()) else {
        return "—".into();
    };
    // days since 1970-01-01 → civil date (Howard Hinnant's algorithm)
    let z = (d.as_secs() / 86400) as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + (month <= 2) as i64;
    format!("{day:02}/{month:02}/{year}")
}

/// Names of the file categories, indexed by [`category`].
pub const CATEGORY_NAMES: [&str; 8] =
    ["Vídeos", "Imagens", "Áudio", "Documentos", "Compactados", "Programas", "Código", "Outros"];

/// Category index of a lower-case extension (0 videos … 7 other).
pub fn category(ext: &str) -> usize {
    match ext {
        "mp4" | "mkv" | "avi" | "mov" | "wmv" | "flv" | "webm" | "m4v" | "mpg" | "mpeg" | "ts" | "vob" => 0,
        "jpg" | "jpeg" | "png" | "gif" | "bmp" | "webp" | "tif" | "tiff" | "heic" | "raw" | "cr2" | "nef"
        | "psd" | "svg" | "ico" => 1,
        "mp3" | "wav" | "flac" | "aac" | "ogg" | "m4a" | "wma" | "opus" => 2,
        "pdf" | "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" | "txt" | "odt" | "ods" | "rtf" | "csv"
        | "epub" | "md" => 3,
        "zip" | "rar" | "7z" | "tar" | "gz" | "bz2" | "xz" | "iso" | "img" | "cab" | "vhd" | "vhdx" | "vmdk" => 4,
        "exe" | "dll" | "msi" | "sys" | "bin" | "dat" | "pak" | "lib" | "pdb" | "obj" | "rlib" | "so" => 5,
        "rs" | "py" | "js" | "jsx" | "tsx" | "html" | "css" | "json" | "c" | "cpp" | "h" | "java" | "cs" | "go"
        | "toml" | "yml" | "yaml" | "xml" | "php" | "kt" | "swift" | "dart" | "o" | "class" | "map" => 6,
        _ => 7,
    }
}
