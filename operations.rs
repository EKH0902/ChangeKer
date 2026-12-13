use anyhow::{anyhow, Context, Result};
use chrono::{DateTime, Local};
use flate2::{read::GzDecoder, write::GzEncoder, Compression};
use std::{
    fs::{self, File},
    io::{self, Read, Write},
    path::{Component, Path, PathBuf},
};
use tar::Builder as TarBuilder;
use walkdir::{DirEntry, WalkDir};
use zip::{write::SimpleFileOptions, ZipArchive, ZipWriter};

const MAX_EXTRACTED_BYTES: u64 = 2 * 1024 * 1024 * 1024;
const MAX_ARCHIVE_ENTRIES: usize = 10_000;

#[derive(Clone, Copy, Debug)]
pub enum TimestampField {
    Creation,
    Modified,
    Accessed,
}

impl TimestampField {
    pub fn label(self) -> &'static str {
        match self {
            Self::Creation => "creation time",
            Self::Modified => "last-write time",
            Self::Accessed => "last-access time",
        }
    }
}

pub fn rename_file(path: &Path, new_name: &str) -> Result<PathBuf> {
    if new_name.trim().is_empty()
        || new_name.contains(['\\', '/', ':', '*', '?', '"', '<', '>', '|'])
        || new_name == "."
        || new_name == ".."
    {
        return Err(anyhow!("Enter a valid file name without a path"));
    }
    let parent = path
        .parent()
        .context("Selected path has no parent directory")?;
    let destination = parent.join(new_name);
    if destination.exists() {
        return Err(anyhow!("A file or folder already exists with that name"));
    }
    fs::rename(path, &destination).with_context(|| {
        format!(
            "Cannot rename {} to {}",
            path.display(),
            destination.display()
        )
    })?;
    Ok(destination)
}

pub fn set_readonly(path: &Path, readonly: bool) -> Result<()> {
    let mut permissions = fs::metadata(path)?.permissions();
    permissions.set_readonly(readonly);
    fs::set_permissions(path, permissions)
        .with_context(|| format!("Cannot change read-only attribute for {}", path.display()))
}

pub fn set_timestamp(path: &Path, field: TimestampField, value: DateTime<Local>) -> Result<()> {
    #[cfg(windows)]
    {
        use std::{os::windows::ffi::OsStrExt, ptr};
        use windows_sys::Win32::{
            Foundation::{CloseHandle, FILETIME, INVALID_HANDLE_VALUE},
            Security::SECURITY_ATTRIBUTES,
            Storage::FileSystem::{
                CreateFileW, SetFileTime, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_DELETE,
                FILE_SHARE_READ, FILE_SHARE_WRITE, FILE_WRITE_ATTRIBUTES, OPEN_EXISTING,
            },
        };

        let wide_path: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
        let handle = unsafe {
            CreateFileW(
                wide_path.as_ptr(),
                FILE_WRITE_ATTRIBUTES,
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                ptr::null::<SECURITY_ATTRIBUTES>(),
                OPEN_EXISTING,
                FILE_ATTRIBUTE_NORMAL,
                ptr::null_mut(),
            )
        };
        if handle == INVALID_HANDLE_VALUE {
            return Err(std::io::Error::last_os_error())
                .with_context(|| format!("Cannot open {} for timestamp editing", path.display()));
        }

        let ticks = (value.timestamp() + 11_644_473_600)
            .saturating_mul(10_000_000)
            .saturating_add((value.timestamp_subsec_nanos() / 100) as i64)
            .max(0) as u64;
        let filetime = FILETIME {
            dwLowDateTime: ticks as u32,
            dwHighDateTime: (ticks >> 32) as u32,
        };
        let null = ptr::null::<FILETIME>();
        let timestamp = &filetime as *const FILETIME;
        let (creation, access, modified) = match field {
            TimestampField::Creation => (timestamp, null, null),
            TimestampField::Accessed => (null, timestamp, null),
            TimestampField::Modified => (null, null, timestamp),
        };
        let result = unsafe { SetFileTime(handle, creation, access, modified) };
        unsafe { CloseHandle(handle) };
        if result == 0 {
            return Err(std::io::Error::last_os_error())
                .with_context(|| format!("Cannot set {} on {}", field.label(), path.display()));
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = (path, field, value);
        Err(anyhow!("Timestamp editing is only supported on Windows"))
    }
}

pub fn create_zip(source: &Path, destination: &Path) -> Result<u64> {
    if destination.exists() {
        return Err(anyhow!("Archive already exists: {}", destination.display()));
    }
    let destination_file = File::create(destination)?;
    let mut writer = ZipWriter::new(destination_file);
    let options = SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated)
        .unix_permissions(0o644);
    let base = if source.is_dir() {
        source
    } else {
        source.parent().context("Source has no parent directory")?
    };
    let mut files_added = 0u64;
    for entry in WalkDir::new(source).follow_links(false) {
        let entry = entry?;
        if entry.file_type().is_symlink() || entry.path() == destination {
            continue;
        }
        let relative = entry
            .path()
            .strip_prefix(base)
            .context("Cannot create relative archive path")?;
        let name = relative.to_string_lossy().replace('\\', "/");
        if entry.file_type().is_dir() {
            let directory_name = if name.is_empty() {
                String::new()
            } else {
                format!("{name}/")
            };
            if !directory_name.is_empty() {
                writer.add_directory(directory_name, options)?;
            }
        } else if entry.file_type().is_file() {
            writer.start_file(name, options)?;
            let mut input = File::open(entry.path())?;
            files_added += io::copy(&mut input, &mut writer)?;
        }
    }
    writer.finish()?;
    Ok(files_added)
}

pub fn create_gzip(source: &Path, destination: &Path) -> Result<u64> {
    if source.is_dir() {
        return Err(anyhow!("GZIP compression accepts one file, not a folder"));
    }
    if destination.exists() {
        return Err(anyhow!("Output already exists: {}", destination.display()));
    }
    let output = File::create(destination)?;
    let mut encoder = GzEncoder::new(output, Compression::default());
    let mut input = File::open(source)?;
    let input_bytes = io::copy(&mut input, &mut encoder)?;
    encoder.finish()?;
    Ok(input_bytes)
}

pub fn create_tar(source: &Path, destination: &Path, gzip: bool) -> Result<u64> {
    if destination.exists() {
        return Err(anyhow!("Output already exists: {}", destination.display()));
    }
    let parent = destination
        .parent()
        .filter(|value| !value.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent)?;
    let temporary = parent.join(format!(
        ".changeker-archive-{}-{}.tmp",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos()
    ));
    let result = (|| {
        let output = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)?;
        let bytes = if gzip {
            let encoder = GzEncoder::new(output, Compression::default());
            let mut builder = TarBuilder::new(encoder);
            let bytes = append_tar_source(&mut builder, source)?;
            let encoder = builder.into_inner()?;
            encoder.finish()?;
            bytes
        } else {
            let mut builder = TarBuilder::new(output);
            let bytes = append_tar_source(&mut builder, source)?;
            builder.finish()?;
            bytes
        };
        fs::rename(&temporary, destination)?;
        Ok::<u64, anyhow::Error>(bytes)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}

fn append_tar_source<W: Write>(builder: &mut TarBuilder<W>, source: &Path) -> Result<u64> {
    let base = source.parent().unwrap_or(source);
    let mut bytes = 0u64;
    for item in WalkDir::new(source).follow_links(false) {
        let item = item?;
        if item.file_type().is_symlink() {
            continue;
        }
        let relative = item
            .path()
            .strip_prefix(base)
            .context("Cannot create relative TAR path")?;
        if relative.as_os_str().is_empty() {
            continue;
        }
        append_tar_entry(builder, &item, relative)?;
        if item.file_type().is_file() {
            bytes = bytes.saturating_add(item.metadata()?.len());
        }
    }
    Ok(bytes)
}

fn append_tar_entry<W: Write>(
    builder: &mut TarBuilder<W>,
    item: &DirEntry,
    relative: &Path,
) -> Result<()> {
    if item.file_type().is_dir() {
        builder.append_dir(relative, item.path())?;
    } else if item.file_type().is_file() {
        builder.append_path_with_name(item.path(), relative)?;
    }
    Ok(())
}

pub fn extract_archive(archive_path: &Path, destination: &Path) -> Result<u64> {
    match fs::symlink_metadata(destination) {
        Ok(metadata) => {
            if metadata.file_type().is_symlink() || !metadata.is_dir() {
                return Err(anyhow!(
                    "Extraction destination must be a regular directory"
                ));
            }
            if fs::read_dir(destination)?.next().is_some() {
                return Err(anyhow!(
                    "Choose a new or empty extraction directory; existing contents are left untouched"
                ));
            }
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    let parent = destination
        .parent()
        .filter(|value| !value.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent)?;
    let stage = parent.join(format!(
        ".changeker-extract-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos()
    ));
    fs::create_dir(&stage)?;

    let extraction = (|| {
        let extension = archive_path
            .extension()
            .map(|value| value.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        if extension == "zip"
            || crate::analysis::detect_format(archive_path)?
                .0
                .contains("zip")
        {
            extract_zip(archive_path, &stage)
        } else if extension == "tar"
            || extension == "tgz"
            || archive_path.to_string_lossy().ends_with(".tar.gz")
        {
            extract_tar(archive_path, &stage)
        } else if extension == "gz" {
            extract_gzip(archive_path, &stage)
        } else {
            Err(anyhow!("Unsupported archive type"))
        }
    })();

    let extracted = match extraction {
        Ok(bytes) => bytes,
        Err(error) => {
            let _ = fs::remove_dir_all(&stage);
            return Err(error);
        }
    };

    let finalize = (|| {
        if destination.exists() {
            fs::remove_dir(destination)?;
        }
        fs::rename(&stage, destination)?;
        Ok::<(), anyhow::Error>(())
    })();
    if let Err(error) = finalize {
        let _ = fs::remove_dir_all(&stage);
        return Err(error);
    }
    Ok(extracted)
}

fn extract_zip(path: &Path, destination: &Path) -> Result<u64> {
    let mut archive = ZipArchive::new(File::open(path)?)?;
    if archive.len() > MAX_ARCHIVE_ENTRIES {
        return Err(anyhow!(
            "Archive has too many entries (maximum {MAX_ARCHIVE_ENTRIES})"
        ));
    }
    let mut declared_total = 0u64;
    for index in 0..archive.len() {
        let entry = archive.by_index(index)?;
        if entry.enclosed_name().is_none() {
            return Err(anyhow!("Unsafe ZIP entry path: {}", entry.name()));
        }
        if entry
            .unix_mode()
            .map(|mode| (mode & 0o170000) == 0o120000)
            .unwrap_or(false)
        {
            return Err(anyhow!("ZIP contains a symbolic link; extraction stopped"));
        }
        declared_total = declared_total.saturating_add(entry.size());
        if declared_total > MAX_EXTRACTED_BYTES {
            return Err(anyhow!(
                "Archive expands beyond the {} byte safety limit",
                MAX_EXTRACTED_BYTES
            ));
        }
    }
    let mut extracted_bytes = 0u64;
    for index in 0..archive.len() {
        let entry = archive.by_index(index)?;
        let relative = entry
            .enclosed_name()
            .ok_or_else(|| anyhow!("Unsafe ZIP entry path: {}", entry.name()))?
            .to_path_buf();
        if entry
            .unix_mode()
            .map(|mode| (mode & 0o170000) == 0o120000)
            .unwrap_or(false)
        {
            return Err(anyhow!("ZIP contains a symbolic link; extraction stopped"));
        }
        let output = destination.join(relative);
        if entry.is_dir() {
            fs::create_dir_all(&output)?;
            continue;
        }
        ensure_no_symlink_parents(destination, &output)?;
        if output.exists() {
            return Err(anyhow!("Refusing to overwrite {}", output.display()));
        }
        if let Some(parent) = output.parent() {
            fs::create_dir_all(parent)?;
        }
        let expected = entry.size();
        let entry_name = entry.name().to_owned();
        let mut file = File::create(&output)?;
        let copied = io::copy(&mut entry.take(expected.saturating_add(1)), &mut file)?;
        if copied != expected {
            let _ = fs::remove_file(&output);
            return Err(anyhow!(
                "ZIP entry size did not match its directory: {}",
                entry_name
            ));
        }
        extracted_bytes += copied;
    }
    Ok(extracted_bytes)
}

fn extract_tar(path: &Path, destination: &Path) -> Result<u64> {
    let reader: Box<dyn Read> = if path
        .extension()
        .map(|value| value == "tgz")
        .unwrap_or(false)
        || path.to_string_lossy().ends_with(".tar.gz")
    {
        Box::new(GzDecoder::new(File::open(path)?))
    } else {
        Box::new(File::open(path)?)
    };
    let mut archive = tar::Archive::new(reader);
    let mut extracted_bytes = 0u64;
    let mut entries = 0usize;
    for entry in archive.entries()? {
        let entry = entry?;
        entries += 1;
        if entries > MAX_ARCHIVE_ENTRIES {
            return Err(anyhow!(
                "Archive has too many entries (maximum {MAX_ARCHIVE_ENTRIES})"
            ));
        }
        let kind = entry.header().entry_type();
        if !kind.is_file() && !kind.is_dir() {
            continue;
        }
        let relative = entry.path()?.into_owned();
        let expected = entry.size();
        if extracted_bytes.saturating_add(expected) > MAX_EXTRACTED_BYTES {
            return Err(anyhow!(
                "Archive expands beyond the {} byte safety limit",
                MAX_EXTRACTED_BYTES
            ));
        }
        if !is_safe_relative(&relative) {
            return Err(anyhow!("Unsafe TAR entry path: {}", relative.display()));
        }
        let output = destination.join(relative);
        if kind.is_dir() {
            fs::create_dir_all(&output)?;
            continue;
        }
        ensure_no_symlink_parents(destination, &output)?;
        if output.exists() {
            return Err(anyhow!("Refusing to overwrite {}", output.display()));
        }
        if let Some(parent) = output.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut file = File::create(&output)?;
        let copied = io::copy(&mut entry.take(expected.saturating_add(1)), &mut file)?;
        if copied != expected {
            let _ = fs::remove_file(&output);
            return Err(anyhow!(
                "TAR entry size did not match its header: {}",
                output.display()
            ));
        }
        extracted_bytes += copied;
    }
    Ok(extracted_bytes)
}

fn extract_gzip(path: &Path, destination: &Path) -> Result<u64> {
    let name = path
        .file_stem()
        .ok_or_else(|| anyhow!("Cannot determine GZIP output file name"))?;
    let output = destination.join(name);
    if output.exists() {
        return Err(anyhow!("Refusing to overwrite {}", output.display()));
    }
    let mut decoder = GzDecoder::new(File::open(path)?).take(MAX_EXTRACTED_BYTES + 1);
    let mut file = File::create(&output)?;
    let copied = io::copy(&mut decoder, &mut file)?;
    if copied > MAX_EXTRACTED_BYTES {
        let _ = fs::remove_file(&output);
        return Err(anyhow!(
            "GZIP stream expands beyond the {} byte safety limit",
            MAX_EXTRACTED_BYTES
        ));
    }
    Ok(copied)
}

fn is_safe_relative(path: &Path) -> bool {
    !path.as_os_str().is_empty()
        && path
            .components()
            .all(|component| matches!(component, Component::Normal(_) | Component::CurDir))
}

fn ensure_no_symlink_parents(root: &Path, target: &Path) -> Result<()> {
    let relative = target
        .strip_prefix(root)
        .map_err(|_| anyhow!("Archive entry escapes the extraction directory"))?;
    let mut current = root.to_path_buf();
    for component in relative
        .components()
        .take(relative.components().count().saturating_sub(1))
    {
        current.push(component);
        if let Ok(metadata) = fs::symlink_metadata(&current) {
            if metadata.file_type().is_symlink() {
                return Err(anyhow!(
                    "Refusing to extract through symbolic link {}",
                    current.display()
                ));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn zip_round_trip_preserves_contents_and_refuses_overwrite() {
        let root = std::env::temp_dir().join(format!(
            "changeker-zip-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let source = root.join("source");
        let extracted = root.join("out");
        let archive = root.join("sample.zip");
        std::fs::create_dir_all(source.join("nested")).unwrap();
        std::fs::write(source.join("nested").join("file.txt"), b"sample payload").unwrap();

        create_zip(&source, &archive).unwrap();
        let copied = extract_archive(&archive, &extracted).unwrap();
        assert_eq!(copied, 14);
        assert_eq!(
            std::fs::read(extracted.join("nested/file.txt")).unwrap(),
            b"sample payload"
        );
        assert!(extract_archive(&archive, &extracted).is_err());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn zip_extraction_rejects_parent_traversal() {
        let root = std::env::temp_dir().join(format!(
            "changeker-zip-slip-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let archive_path = root.join("unsafe.zip");
        let file = File::create(&archive_path).unwrap();
        let mut archive = ZipWriter::new(file);
        archive
            .start_file("../escape.txt", SimpleFileOptions::default())
            .unwrap();
        archive.write_all(b"should not escape").unwrap();
        archive.finish().unwrap();

        assert!(extract_archive(&archive_path, &root.join("out")).is_err());
        assert!(!root.parent().unwrap().join("escape.txt").exists());
        assert!(!root.join("out").exists());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn tar_gzip_round_trip_uses_staged_output() {
        let root = std::env::temp_dir().join(format!(
            "changeker-tar-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let source = root.join("source");
        let archive = root.join("sample.tar.gz");
        let output = root.join("out");
        std::fs::create_dir_all(source.join("folder")).unwrap();
        std::fs::write(source.join("folder").join("file.txt"), b"tar payload").unwrap();

        assert_eq!(create_tar(&source, &archive, true).unwrap(), 11);
        assert_eq!(extract_archive(&archive, &output).unwrap(), 11);
        assert_eq!(
            std::fs::read(output.join("source/folder/file.txt")).unwrap(),
            b"tar payload"
        );
        std::fs::remove_dir_all(root).unwrap();
    }
}
