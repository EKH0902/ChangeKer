use crate::{database::Database, model::snapshot};
use anyhow::{anyhow, Context, Result};
use flate2::read::GzDecoder;
use md5::Md5;
use serde::Serialize;
use sha1::Sha1;
use sha2::{Digest, Sha256, Sha512};
use std::{fs::File, io::Read, path::Path};
use zip::ZipArchive;

const HASH_BUFFER_SIZE: usize = 1024 * 1024;
const MAX_GZIP_INSPECT_BYTES: u64 = 512 * 1024 * 1024;

#[derive(Clone, Debug)]
pub struct Inspection {
    pub path: String,
    pub size: u64,
    pub created: String,
    pub modified: String,
    pub accessed: String,
    pub attributes: String,
    pub format: String,
    pub mime: String,
    pub extension: String,
    pub extension_match: String,
    pub hashes: Vec<HashResult>,
    pub archive: Option<ArchiveInfo>,
}

#[derive(Clone, Debug)]
pub struct HashResult {
    pub algorithm: String,
    pub value: String,
    pub previous: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct ArchiveInfo {
    pub format: String,
    pub entries: Vec<ArchiveEntry>,
    pub total_entries: usize,
    pub uncompressed_bytes: u64,
    pub compressed_bytes: u64,
    pub ratio: Option<f64>,
    pub truncated: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct ArchiveEntry {
    pub name: String,
    pub compressed_bytes: Option<u64>,
    pub uncompressed_bytes: u64,
    pub is_directory: bool,
}

pub fn inspect(path: &Path, database: &Database) -> Result<Inspection> {
    let before =
        std::fs::metadata(path).with_context(|| format!("Cannot inspect {}", path.display()))?;
    let snapshot_before = snapshot(path)?;
    let (format, mime, extension_match) = detect_format(path)?;
    let mut hashes = hash_all(path)?;
    let after = std::fs::metadata(path)?;
    let snapshot_after = snapshot(path)?;
    if before.len() != after.len() || snapshot_before.modified_ms != snapshot_after.modified_ms {
        return Err(anyhow!(
            "File changed while it was being analyzed; retry the inspection"
        ));
    }

    let archive = inspect_archive(path, &format)?;
    database.observe(path, "first_seen", "inspector")?;
    for hash in &mut hashes {
        let previous = database.save_hash(path, &hash.algorithm, &hash.value)?;
        if let Some(previous) = previous.as_deref() {
            database.log_hash_comparison(path, &hash.algorithm, previous, &hash.value)?;
        }
        hash.previous = previous;
    }
    let modified = snapshot_after
        .modified_ms
        .map(format_timestamp)
        .unwrap_or_else(|| "Unavailable".to_string());

    Ok(Inspection {
        path: path.to_string_lossy().into_owned(),
        size: after.len(),
        created: snapshot_after
            .created_ms
            .map(format_timestamp)
            .unwrap_or_else(|| "Unavailable".to_string()),
        modified,
        accessed: snapshot_after
            .accessed_ms
            .map(format_timestamp)
            .unwrap_or_else(|| "Unavailable".to_string()),
        attributes: snapshot_after.attributes,
        format,
        mime,
        extension: path
            .extension()
            .map(|value| value.to_string_lossy().to_string())
            .unwrap_or_default(),
        extension_match,
        hashes,
        archive,
    })
}

pub fn detect_format(path: &Path) -> Result<(String, String, String)> {
    let mut file = File::open(path)?;
    let mut signature = [0u8; 512];
    let count = file.read(&mut signature)?;
    let extension = path
        .extension()
        .map(|value| value.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();

    let inferred = infer::get(&signature[..count]);
    let mut format = inferred
        .map(|kind| kind.mime_type().to_string())
        .unwrap_or_else(|| "Unknown / unrecognized".to_string());
    let mut mime = inferred
        .map(|kind| kind.mime_type().to_string())
        .unwrap_or_else(|| "application/octet-stream".to_string());

    if count >= 262 && &signature[257..262] == b"ustar" {
        format = "TAR archive".to_string();
        mime = "application/x-tar".to_string();
    } else if extension == "tar" || extension == "tgz" {
        if extension == "tgz" {
            format = "GZIP-compressed TAR archive".to_string();
        } else if format == "Unknown / unrecognized" {
            format = "TAR archive (extension-based; signature not confirmed)".to_string();
            mime = "application/x-tar".to_string();
        }
    } else if extension == "gz" && mime == "application/gzip" {
        format = "GZIP archive".to_string();
    }

    let matches = extension_matches(&format, &extension);
    Ok((format, mime, matches))
}

fn extension_matches(format: &str, extension: &str) -> String {
    if format == "Unknown / unrecognized" {
        return "Unknown".to_string();
    }
    let known: Vec<&str> = if format.contains("PNG") || format == "image/png" {
        vec!["png"]
    } else if format.contains("JPEG") || format == "image/jpeg" {
        vec!["jpg", "jpeg"]
    } else if format.contains("PDF") || format == "application/pdf" {
        vec!["pdf"]
    } else if format.contains("zip") || format == "application/zip" {
        vec!["zip", "docx", "xlsx", "pptx", "jar", "apk", "odt", "ods"]
    } else if format.contains("gzip") || format.contains("GZIP") || format == "application/gzip" {
        vec!["gz", "tgz"]
    } else if format.contains("TAR") || format == "application/x-tar" {
        vec!["tar", "tgz"]
    } else if format.contains("x-msdownload") || format.contains("Windows") {
        vec!["exe", "dll", "sys"]
    } else if format.contains("elf") {
        vec!["elf", ""]
    } else if format.contains("riff") || format.contains("RIFF") {
        vec!["wav", "avi", "webp"]
    } else if let Some(inferred) = format.strip_prefix("application/") {
        vec![inferred]
    } else if let Some(inferred) = format.strip_prefix("image/") {
        vec![inferred]
    } else {
        return "Unknown".to_string();
    };
    if known.contains(&extension) {
        "Yes".to_string()
    } else {
        "No".to_string()
    }
}

fn hash_all(path: &Path) -> Result<Vec<HashResult>> {
    let mut file = File::open(path)?;
    let mut md5 = Md5::new();
    let mut sha1 = Sha1::new();
    let mut sha256 = Sha256::new();
    let mut sha512 = Sha512::new();
    let mut buffer = vec![0u8; HASH_BUFFER_SIZE];
    loop {
        let count = file.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        let chunk = &buffer[..count];
        md5.update(chunk);
        sha1.update(chunk);
        sha256.update(chunk);
        sha512.update(chunk);
    }
    let values = [
        ("MD5", hex::encode(md5.finalize())),
        ("SHA-1", hex::encode(sha1.finalize())),
        ("SHA-256", hex::encode(sha256.finalize())),
        ("SHA-512", hex::encode(sha512.finalize())),
    ];
    Ok(values
        .into_iter()
        .map(|(algorithm, value)| HashResult {
            algorithm: algorithm.to_string(),
            value,
            previous: None,
        })
        .collect())
}

pub fn hash_sha256(path: &Path) -> Result<String> {
    let mut file = File::open(path)?;
    let mut digest = Sha256::new();
    let mut buffer = vec![0u8; HASH_BUFFER_SIZE];
    loop {
        let count = file.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        digest.update(&buffer[..count]);
    }
    Ok(hex::encode(digest.finalize()))
}

pub fn is_archive(_path: &Path, format: &str) -> bool {
    let format = format.to_ascii_lowercase();
    format.contains("zip") || format.contains("gzip") || format == "tar archive"
}

fn inspect_archive(path: &Path, format: &str) -> Result<Option<ArchiveInfo>> {
    if format.contains("zip") || format == "application/zip" {
        let mut archive = ZipArchive::new(File::open(path)?)?;
        let total_entries = archive.len();
        let mut entries = Vec::with_capacity(total_entries.min(250));
        let mut compressed_bytes = 0u64;
        let mut uncompressed_bytes = 0u64;
        for index in 0..total_entries {
            let entry = archive.by_index(index)?;
            compressed_bytes = compressed_bytes.saturating_add(entry.compressed_size());
            uncompressed_bytes = uncompressed_bytes.saturating_add(entry.size());
            if entries.len() < 250 {
                entries.push(ArchiveEntry {
                    name: entry.name().to_string(),
                    compressed_bytes: Some(entry.compressed_size()),
                    uncompressed_bytes: entry.size(),
                    is_directory: entry.is_dir(),
                });
            }
        }
        return Ok(Some(ArchiveInfo {
            format: "ZIP".to_string(),
            entries,
            total_entries,
            uncompressed_bytes,
            compressed_bytes,
            ratio: (uncompressed_bytes > 0)
                .then(|| 100.0 - (compressed_bytes as f64 / uncompressed_bytes as f64 * 100.0)),
            truncated: total_entries > 250,
        }));
    }

    let extension = path
        .extension()
        .map(|value| value.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    if extension == "tar"
        || extension == "tgz"
        || (extension == "gz" && path.to_string_lossy().ends_with(".tar.gz"))
    {
        let reader: Box<dyn Read> =
            if extension == "tgz" || path.to_string_lossy().ends_with(".tar.gz") {
                Box::new(GzDecoder::new(File::open(path)?))
            } else {
                Box::new(File::open(path)?)
            };
        let mut archive = tar::Archive::new(reader);
        let mut entries = Vec::new();
        let mut total_entries = 0usize;
        let mut uncompressed_bytes = 0u64;
        for entry in archive.entries()? {
            let entry = entry?;
            total_entries += 1;
            let size = entry.size();
            uncompressed_bytes = uncompressed_bytes.saturating_add(size);
            if entries.len() < 250 {
                entries.push(ArchiveEntry {
                    name: entry.path()?.to_string_lossy().into_owned(),
                    compressed_bytes: None,
                    uncompressed_bytes: size,
                    is_directory: entry.header().entry_type().is_dir(),
                });
            }
        }
        return Ok(Some(ArchiveInfo {
            format: if extension == "tgz" || path.to_string_lossy().ends_with(".tar.gz") {
                "TAR.GZ"
            } else {
                "TAR"
            }
            .to_string(),
            entries,
            total_entries,
            uncompressed_bytes,
            compressed_bytes: std::fs::metadata(path)?.len(),
            ratio: None,
            truncated: total_entries > 250,
        }));
    }

    if format.contains("gzip") || format.contains("GZIP") {
        let decoder = GzDecoder::new(File::open(path)?);
        let mut limited = decoder.take(MAX_GZIP_INSPECT_BYTES + 1);
        let mut uncompressed_bytes = 0u64;
        let mut buffer = [0u8; HASH_BUFFER_SIZE];
        loop {
            let count = limited.read(&mut buffer)?;
            if count == 0 {
                break;
            }
            uncompressed_bytes += count as u64;
        }
        let truncated = uncompressed_bytes > MAX_GZIP_INSPECT_BYTES;
        if truncated {
            uncompressed_bytes = MAX_GZIP_INSPECT_BYTES;
        }
        let compressed_bytes = std::fs::metadata(path)?.len();
        return Ok(Some(ArchiveInfo {
            format: "GZIP stream".to_string(),
            entries: vec![ArchiveEntry {
                name: path
                    .file_stem()
                    .map(|value| value.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                compressed_bytes: Some(compressed_bytes),
                uncompressed_bytes,
                is_directory: false,
            }],
            total_entries: 1,
            uncompressed_bytes,
            compressed_bytes,
            ratio: (uncompressed_bytes > 0)
                .then(|| 100.0 - (compressed_bytes as f64 / uncompressed_bytes as f64 * 100.0)),
            truncated,
        }));
    }
    Ok(None)
}

fn format_timestamp(millis: i64) -> String {
    chrono::DateTime::<chrono::Utc>::from_timestamp_millis(millis)
        .map(|value| {
            value
                .with_timezone(&chrono::Local)
                .format("%Y-%m-%d %H:%M:%S %:z")
                .to_string()
        })
        .unwrap_or_else(|| "Unavailable".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_png_and_extension_mismatch() {
        let root = std::env::temp_dir().join(format!(
            "changeker-format-{}-{}",
            std::process::id(),
            uuid_for_test()
        ));
        std::fs::write(&root, b"\x89PNG\r\n\x1a\n").unwrap();
        let result = detect_format(&root).unwrap();
        assert_eq!(result.0, "image/png");
        assert_eq!(result.2, "No");
        std::fs::remove_file(root).unwrap();
    }

    #[test]
    fn archive_search_does_not_trust_a_misleading_extension() {
        let path = Path::new("renamed.zip");
        assert!(!is_archive(path, "Unknown / unrecognized"));
        assert!(is_archive(path, "application/zip"));
        assert!(is_archive(Path::new("backup.tar"), "TAR archive"));
        assert!(!is_archive(
            Path::new("backup.tar"),
            "TAR archive (extension-based; signature not confirmed)"
        ));
    }

    fn uuid_for_test() -> String {
        format!(
            "{:x}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        )
    }
}
