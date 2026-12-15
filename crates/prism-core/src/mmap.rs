use crate::PrismError;
use memmap2::{Mmap, MmapOptions};
use std::{fs::File, path::Path};

pub(crate) fn validate_page_size(size: usize) -> Result<usize, PrismError> {
    if size >= 64 && size.is_power_of_two() {
        Ok(size)
    } else {
        Err(PrismError::InvalidPageSize)
    }
}

/// Native virtual page size used for the chunk geometry. Unknown OS families
/// cannot supply a verified alignment contract and return Unsupported.
pub fn detect_page_size() -> Result<usize, PrismError> {
    #[cfg(unix)]
    {
        // SAFETY: _SC_PAGESIZE is a valid sysconf key; this call takes no pointers.
        let raw = unsafe { libc::sysconf(libc::_SC_PAGESIZE) };
        validate_page_size(usize::try_from(raw).map_err(|_| PrismError::InvalidPageSize)?)
    }
    #[cfg(windows)]
    {
        use std::mem::MaybeUninit;
        use windows_sys::Win32::System::SystemInformation::{GetSystemInfo, SYSTEM_INFO};
        let mut info = MaybeUninit::<SYSTEM_INFO>::uninit();
        // SAFETY: GetSystemInfo unconditionally fills a caller-owned SYSTEM_INFO.
        // The pointer is aligned, writable, and valid until the call returns.
        let size = unsafe {
            GetSystemInfo(info.as_mut_ptr());
            info.assume_init().dwPageSize
        };
        validate_page_size(size as usize)
    }
    #[cfg(not(any(unix, windows)))]
    {
        Err(std::io::Error::new(
            std::io::ErrorKind::Unsupported,
            "virtual page size detection requires Unix or Windows",
        )
        .into())
    }
}

/// A read-only, offset-zero mapping of a stable input file.
pub struct MmapFile {
    mapping: Option<Mmap>,
    page_size: usize,
}

impl MmapFile {
    /// Open a finalized file. The caller must ensure its backing object is never
    /// modified or truncated (including by other processes) until the mapping
    /// is dropped. Producers can publish replacements by renaming a new file.
    pub fn open(path: impl AsRef<Path>) -> Result<Self, PrismError> {
        Self::from_file(&File::open(path)?)
    }

    /// Map the whole file from offset zero, regardless of its current read position.
    /// The backing file must remain stable for the same lifetime as in [Self::open].
    pub fn from_file(file: &File) -> Result<Self, PrismError> {
        Self::map_read_only(file, false)
    }

    /// Like [Self::from_file], but share the read-only file pages with the OS.
    /// On macOS this lets Metal pin the input without charging a private copy
    /// of each page. The same stable-file requirement as [Self::open] applies.
    pub fn from_file_shared(file: &File) -> Result<Self, PrismError> {
        Self::map_read_only(file, true)
    }

    fn map_read_only(file: &File, shared: bool) -> Result<Self, PrismError> {
        let len = file.metadata()?.len();
        let page_size = detect_page_size()?;
        let mapping = if len == 0 {
            None
        } else {
            let len = usize::try_from(len)
                .map_err(|_| PrismError::Invariant("file length exceeds address space"))?;
            let mut options = MmapOptions::new();
            options.len(len);
            // SAFETY: Both constructors require stable backing bytes and length
            // for the full mapping lifetime. Both map exactly the nonempty file
            // at offset zero, read-only, with no writable alias. Sharing changes
            // page ownership only. The Metal kernel also reads through const.
            let map = unsafe {
                if shared {
                    options.map(file)?
                } else {
                    options.map_copy_read_only(file)?
                }
            };
            assert_eq!(map.as_ptr() as usize % page_size, 0);
            Some(map)
        };
        Ok(Self { mapping, page_size })
    }

    pub fn as_slice(&self) -> &[u8] {
        self.mapping.as_deref().unwrap_or_default()
    }

    pub fn page_size(&self) -> usize {
        self.page_size
    }

    pub fn advise_sequential(&self) {
        #[cfg(unix)]
        if let Some(map) = &self.mapping {
            // SAFETY: map owns this live, nonempty page-aligned interval at
            // offset zero. POSIX_MADV_SEQUENTIAL is advisory and does not write
            // through the address despite the C signature accepting *mut void.
            unsafe {
                libc::posix_madvise(
                    map.as_ptr() as *mut libc::c_void,
                    map.len(),
                    libc::POSIX_MADV_SEQUENTIAL,
                );
            }
        }
    }
}
