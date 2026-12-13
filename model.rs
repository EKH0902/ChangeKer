use anyhow::{Context, Result};
use chrono::{DateTime, Local};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct FileEntry {
    pub path: PathBuf,
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
    pub modified: Option<DateTime<Local>>,
    pub attributes: String,
    pub extension: String,
}

impl FileEntry {
    pub fn from_path(path: PathBuf) -> Result<Self> {
        let metadata = std::fs::symlink_metadata(&path)
            .with_context(|| format!("Cannot read metadata for {}", path.display()))?;
        let is_dir = metadata.is_dir();
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.display().to_string());
        let modified = metadata.modified().ok().map(DateTime::<Local>::from);
        let extension = path
            .extension()
            .map(|ext| ext.to_string_lossy().to_lowercase())
            .unwrap_or_default();

        #[cfg(windows)]
        let attributes = {
            use std::os::windows::fs::MetadataExt;
            format!("0x{:08X}", metadata.file_attributes())
        };
        #[cfg(not(windows))]
        let attributes = format!("{:?}", metadata.permissions());

        Ok(Self {
            path,
            name,
            is_dir,
            size: metadata.len(),
            modified,
            attributes,
            extension,
        })
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Snapshot {
    pub size: u64,
    pub created_ms: Option<i64>,
    pub modified_ms: Option<i64>,
    pub accessed_ms: Option<i64>,
    pub attributes: String,
}

pub fn snapshot(path: &Path) -> Result<Snapshot> {
    let metadata =
        std::fs::metadata(path).with_context(|| format!("Cannot inspect {}", path.display()))?;
    let millis = |time: std::io::Result<std::time::SystemTime>| {
        time.ok()
            .map(DateTime::<chrono::Utc>::from)
            .map(|value| value.timestamp_millis())
    };

    #[cfg(windows)]
    let attributes = {
        use std::os::windows::fs::MetadataExt;
        format!("0x{:08X}", metadata.file_attributes())
    };
    #[cfg(not(windows))]
    let attributes = format!("{:?}", metadata.permissions());

    Ok(Snapshot {
        size: metadata.len(),
        created_ms: millis(metadata.created()),
        modified_ms: millis(metadata.modified()),
        accessed_ms: millis(metadata.accessed()),
        attributes,
    })
}

#[cfg(windows)]
pub fn file_identity(path: &Path, metadata: &std::fs::Metadata) -> String {
    use std::{os::windows::ffi::OsStrExt, ptr};
    use windows_sys::Win32::{
        Foundation::{CloseHandle, INVALID_HANDLE_VALUE},
        Security::SECURITY_ATTRIBUTES,
        Storage::FileSystem::{
            CreateFileW, GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION,
            FILE_FLAG_BACKUP_SEMANTICS, FILE_READ_ATTRIBUTES, FILE_SHARE_DELETE, FILE_SHARE_READ,
            FILE_SHARE_WRITE, OPEN_EXISTING,
        },
    };

    let wide_path: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    let handle = unsafe {
        CreateFileW(
            wide_path.as_ptr(),
            FILE_READ_ATTRIBUTES,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            ptr::null::<SECURITY_ATTRIBUTES>(),
            OPEN_EXISTING,
            if metadata.is_dir() {
                FILE_FLAG_BACKUP_SEMANTICS
            } else {
                0
            },
            ptr::null_mut(),
        )
    };
    if handle != INVALID_HANDLE_VALUE {
        let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
        let succeeded = unsafe { GetFileInformationByHandle(handle, &mut info) } != 0;
        unsafe { CloseHandle(handle) };
        if succeeded {
            let index = ((info.nFileIndexHigh as u64) << 32) | info.nFileIndexLow as u64;
            return format!("win:{:08x}:{index:016x}", info.dwVolumeSerialNumber);
        }
    }
    format!("path:{}", path.to_string_lossy().to_lowercase())
}

#[cfg(not(windows))]
pub fn file_identity(path: &Path, _metadata: &std::fs::Metadata) -> String {
    format!("path:{}", path.to_string_lossy().to_lowercase())
}

pub fn format_size(size: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];
    let mut value = size as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{size} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}
