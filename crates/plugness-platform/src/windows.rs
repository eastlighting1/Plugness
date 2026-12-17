use std::{
    ffi::c_void,
    fs::File,
    io::{self, Write},
    mem::size_of,
    os::windows::{
        ffi::{OsStrExt, OsStringExt},
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    path::{Path, PathBuf},
    ptr,
    sync::atomic::{AtomicU64, Ordering},
};
use windows_sys::Win32::Storage::FileSystem::{
    DELETE, FILE_DISPOSITION_INFO, FILE_RENAME_INFO, FileDispositionInfo, FileRenameInfoEx,
    SetFileInformationByHandle,
};
use windows_sys::Win32::{
    Foundation::{GENERIC_READ, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE, LocalFree},
    Globalization::{CSTR_EQUAL, CompareStringOrdinal},
    Security::Authorization::{
        ConvertSecurityDescriptorToStringSecurityDescriptorW, ConvertSidToStringSidW,
        ConvertStringSecurityDescriptorToSecurityDescriptorW, GetSecurityInfo, SDDL_REVISION_1,
        SE_FILE_OBJECT,
    },
    Security::{
        DACL_SECURITY_INFORMATION, GetTokenInformation, OWNER_SECURITY_INFORMATION,
        SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER, TokenUser,
    },
    Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, CREATE_NEW, CreateDirectoryW, CreateFileW,
        FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS,
        FILE_FLAG_OPEN_REPARSE_POINT, FILE_LIST_DIRECTORY, FILE_READ_ATTRIBUTES, FILE_SHARE_READ,
        FILE_SHARE_WRITE, FILE_TYPE_DISK, GetFileInformationByHandle, GetFileType, OPEN_EXISTING,
        READ_CONTROL,
    },
    System::Threading::{GetCurrentProcess, OpenProcessToken},
};

static NEXT_STAGE: AtomicU64 = AtomicU64::new(0);
struct Stage {
    file: File,
    committed: bool,
}
impl Drop for Stage {
    fn drop(&mut self) {
        if !self.committed {
            let disposition = FILE_DISPOSITION_INFO { DeleteFile: true };
            // SAFETY: stage owns the live DELETE-capable handle; the exact POD
            // layout remains alive during this call. Cleanup is best effort and
            // applies to this handle only, never a possibly replaced pathname.
            unsafe {
                SetFileInformationByHandle(
                    self.file.as_raw_handle(),
                    FileDispositionInfo,
                    (&disposition as *const FILE_DISPOSITION_INFO).cast(),
                    size_of::<FILE_DISPOSITION_INFO>() as u32,
                );
            }
        }
    }
}

pub(super) struct Allocation(pub(super) *mut c_void);
impl Drop for Allocation {
    fn drop(&mut self) {
        // SAFETY: only successful LocalAlloc-family API allocations enter this
        // owner; the pointer is freed once, after all derived borrows have ended.
        unsafe {
            LocalFree(self.0);
        }
    }
}
fn invalid() -> io::Error {
    io::Error::new(
        io::ErrorKind::PermissionDenied,
        "private file security verification failed",
    )
}
pub(super) fn path_within(candidate: &Path, root: &Path) -> io::Result<bool> {
    if !candidate.is_absolute()
        || !root.is_absolute()
        || candidate
            .components()
            .chain(root.components())
            .any(|part| matches!(part, std::path::Component::ParentDir))
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "canonical absolute paths required",
        ));
    }
    let mut candidate = candidate.components();
    for part in root.components() {
        let Some(next) = candidate.next() else {
            return Ok(false);
        };
        let a: Vec<u16> = next.as_os_str().encode_wide().collect();
        let b: Vec<u16> = part.as_os_str().encode_wide().collect();
        if a.contains(&0) || b.contains(&0) || a.len() > 32767 || b.len() > 32767 {
            return Err(invalid());
        }
        // SAFETY: owned slices contain the explicitly provided number of UTF-16
        // units and remain alive through this non-mutating synchronous call.
        let compared = unsafe {
            CompareStringOrdinal(a.as_ptr(), a.len() as i32, b.as_ptr(), b.len() as i32, 1)
        };
        if compared == 0 {
            return Err(io::Error::last_os_error());
        }
        if compared != CSTR_EQUAL {
            return Ok(false);
        }
    }
    Ok(true)
}
pub(super) fn compare_names_ordinal(a: &str, b: &str) -> io::Result<std::cmp::Ordering> {
    let a: Vec<u16> = a.encode_utf16().collect();
    let b: Vec<u16> = b.encode_utf16().collect();
    if a.contains(&0) || b.contains(&0) || a.len() > 32767 || b.len() > 32767 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid comparison name",
        ));
    }
    // SAFETY: both buffers remain live with explicit bounded UTF-16 lengths.
    let compared =
        unsafe { CompareStringOrdinal(a.as_ptr(), a.len() as i32, b.as_ptr(), b.len() as i32, 1) };
    match compared {
        1 => Ok(std::cmp::Ordering::Less),
        2 => Ok(std::cmp::Ordering::Equal),
        3 => Ok(std::cmp::Ordering::Greater),
        _ => Err(io::Error::last_os_error()),
    }
}
fn wide(path: &Path) -> io::Result<Vec<u16>> {
    let mut text: Vec<u16> = path.as_os_str().encode_wide().collect();
    let separator = |v: u16| v == 92 || v == 47;
    // Validate before Win32 normalization; this is not an ancestry check.
    let drive = text
        .first()
        .is_some_and(|c| (65..=90).contains(c) || (97..=122).contains(c));
    let prefix = drive && text.get(1) == Some(&58) && text.get(2).is_some_and(|v| separator(*v));
    let parts = prefix
        && text.len() > 3
        && text[3..].split(|v| separator(*v)).all(|part| {
            if part.is_empty()
                || part == [46]
                || part == [46, 46]
                || part.last().is_some_and(|v| *v == 46 || *v == 32)
                || part
                    .iter()
                    .any(|v| *v < 32 || [58, 34, 60, 62, 124, 63, 42].contains(v))
            {
                return false;
            }
            let stem = String::from_utf16_lossy(part.split(|v| *v == 46).next().unwrap())
                .to_ascii_uppercase();
            !matches!(
                stem.as_str(),
                "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
            ) && !(stem.len() == 4
                && (stem.starts_with("COM") || stem.starts_with("LPT"))
                && (b'1'..=b'9').contains(&stem.as_bytes()[3]))
        });
    if !parts || text.contains(&0) || text.len() > 32762 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid private file path",
        ));
    }
    // Only after ordinary path validation, select Win32 extended-length syntax.
    // This preserves validation while avoiding MAX_PATH truncation in deep roots.
    let mut extended = vec![92, 92, 63, 92];
    extended.extend(text.drain(..).map(|c| if c == 47 { 92 } else { c }));
    extended.push(0);
    Ok(extended)
}

pub(super) fn current_sid() -> io::Result<String> {
    let mut raw: HANDLE = ptr::null_mut();
    // SAFETY: pseudo process handle is valid; out pointer is initialized storage.
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut raw) } == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: success returned a unique owned token handle.
    let token = unsafe { OwnedHandle::from_raw_handle(raw) };
    let mut length = 0u32;
    // SAFETY: size query intentionally supplies null and zero; length is writable.
    unsafe {
        GetTokenInformation(
            token.as_raw_handle(),
            TokenUser,
            ptr::null_mut(),
            0,
            &mut length,
        );
    }
    if length < size_of::<TOKEN_USER>() as u32 || length > 1024 * 1024 {
        return Err(invalid());
    }
    let words = (length as usize).div_ceil(size_of::<usize>());
    // usize storage ensures TOKEN_USER's pointer alignment, unlike Vec<u8>.
    let mut buffer = vec![0usize; words];
    let capacity = length;
    // SAFETY: buffer is aligned, writable, and has at least capacity bytes.
    if unsafe {
        GetTokenInformation(
            token.as_raw_handle(),
            TokenUser,
            buffer.as_mut_ptr().cast(),
            capacity,
            &mut length,
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    if length < size_of::<TOKEN_USER>() as u32 || length > capacity {
        return Err(invalid());
    }
    // SAFETY: successful TokenUser initialized the aligned TOKEN_USER header;
    // the backing allocation remains live through SID conversion.
    let sid = unsafe { (*buffer.as_ptr().cast::<TOKEN_USER>()).User.Sid };
    let mut text = ptr::null_mut();
    // SAFETY: SID is furnished by the successful token query, not caller bytes.
    if unsafe { ConvertSidToStringSidW(sid, &mut text) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let _allocation = Allocation(text.cast());
    let mut length = 0usize;
    // SAFETY: successful conversion guarantees a NUL-terminated UTF-16 string.
    // The allocation owner remains alive throughout the scan and slice borrow.
    unsafe {
        while *text.add(length) != 0 {
            length += 1;
        }
        String::from_utf16(std::slice::from_raw_parts(text, length)).map_err(|_| invalid())
    }
}
pub(super) fn descriptor() -> io::Result<Allocation> {
    let sid = current_sid()?;
    descriptor_from_sddl(&format!("O:{sid}D:P(A;;FA;;;{sid})"))
}
fn workcell_descriptor() -> io::Result<Allocation> {
    let sid = current_sid()?;
    descriptor_from_sddl(&format!("O:{sid}D:P(A;OICI;FA;;;{sid})(A;OICI;FA;;;SY)"))
}
fn state_directory_descriptor() -> io::Result<Allocation> {
    let sid = current_sid()?;
    descriptor_from_sddl(&format!("O:{sid}D:P(A;OICI;FA;;;{sid})"))
}
fn workcell_file_descriptor() -> io::Result<Allocation> {
    let sid = current_sid()?;
    descriptor_from_sddl(&format!("O:{sid}D:P(A;;FA;;;{sid})(A;;FA;;;SY)"))
}
fn descriptor_from_sddl(value: &str) -> io::Result<Allocation> {
    let sddl: Vec<u16> = value.encode_utf16().chain(Some(0)).collect();
    let mut raw = ptr::null_mut();
    // SAFETY: sddl is NUL-terminated and live; output receives allocated SD.
    if unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            sddl.as_ptr(),
            SDDL_REVISION_1,
            &mut raw,
            ptr::null_mut(),
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    Ok(Allocation(raw))
}
fn canonical_descriptor(sd: &Allocation) -> io::Result<Vec<u16>> {
    let mut text = ptr::null_mut();
    let mut length = 0u32;
    // SAFETY: sd owns a valid OS-returned security descriptor; outputs are valid.
    if unsafe {
        ConvertSecurityDescriptorToStringSecurityDescriptorW(
            sd.0,
            SDDL_REVISION_1,
            OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
            &mut text,
            &mut length,
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    let _allocation = Allocation(text.cast());
    if length == 0 || length > 1024 * 1024 {
        return Err(invalid());
    }
    let mut used = 0usize;
    // SAFETY: successful conversion guarantees a terminated UTF-16 string in
    // the returned length-sized allocation. Stop at its first NUL; do not read
    // or copy any allocation padding after the terminator.
    unsafe {
        while used < length as usize && *text.add(used) != 0 {
            used += 1;
        }
        if used == length as usize {
            return Err(invalid());
        }
        Ok(std::slice::from_raw_parts(text, used).to_vec())
    }
}
pub(super) fn create_private_file(path: &Path) -> io::Result<File> {
    create_private_file_name(wide(path)?)
}
fn create_private_file_name(path: Vec<u16>) -> io::Result<File> {
    let descriptor = descriptor()?;
    let attributes = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: descriptor.0,
        bInheritHandle: 0,
    };
    // SAFETY: path and SD/attributes live through synchronous creation. No
    // inherited handle and share=0. CREATE_NEW never truncates an existing file.
    let raw = unsafe {
        CreateFileW(
            path.as_ptr(),
            GENERIC_READ | GENERIC_WRITE | READ_CONTROL,
            0,
            &attributes,
            CREATE_NEW,
            FILE_FLAG_OPEN_REPARSE_POINT,
            ptr::null_mut(),
        )
    };
    if raw == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: successful creation transfers its unique handle into File once.
    let file = unsafe { File::from_raw_handle(raw) };
    verify_private_file(&file)?;
    Ok(file)
}
pub(super) fn verify_private_file(file: &File) -> io::Result<()> {
    verify_shape(file, false)?;
    verify_acl(file)
}
fn verify_shape(file: &File, directory: bool) -> io::Result<()> {
    // SAFETY: file owns a live handle throughout this type query.
    if unsafe { GetFileType(file.as_raw_handle()) } != FILE_TYPE_DISK {
        return Err(invalid());
    }
    // SAFETY: this POD output struct admits all-zero initialization.
    let mut information: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
    // SAFETY: borrowed file handle stays live; output has the exact API layout.
    if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut information) } == 0 {
        return Err(io::Error::last_os_error());
    }
    if information.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0
        || (information.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY != 0) != directory
        || (!directory && information.nNumberOfLinks != 1)
    {
        return Err(invalid());
    }
    Ok(())
}
pub(super) fn verify_acl(file: &File) -> io::Result<()> {
    verify_expected_acl(file, &descriptor()?)
}
/// Tighten only a current-user-owned, non-reparse object through its held handle.
pub(super) fn restrict_owned_path(path: &Path, directory: bool) -> io::Result<()> {
    use windows_sys::Win32::{
        Security::Authorization::SetSecurityInfo,
        Security::{GetSecurityDescriptorDacl, PROTECTED_DACL_SECURITY_INFORMATION},
        Storage::FileSystem::WRITE_DAC,
    };
    let name = wide_owned(path)?;
    // SAFETY: terminated validated path; no-follow opens links themselves.
    let raw = unsafe {
        CreateFileW(
            name.as_ptr(),
            READ_CONTROL | WRITE_DAC | FILE_READ_ATTRIBUTES,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            ptr::null(),
            OPEN_EXISTING,
            FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS,
            ptr::null_mut(),
        )
    };
    if raw == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: successful open transfers the unique handle to File.
    let file = unsafe { File::from_raw_handle(raw) };
    verify_shape(&file, directory)?;
    let expected = if directory {
        state_directory_descriptor()?
    } else {
        descriptor()?
    };
    if verify_expected_acl(&file, &expected).is_ok() {
        return Ok(());
    }
    let mut actual = ptr::null_mut();
    // SAFETY: live object handle and valid descriptor output allocation.
    let status = unsafe {
        GetSecurityInfo(
            file.as_raw_handle(),
            SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null_mut(),
            &mut actual,
        )
    };
    if status != 0 {
        return Err(io::Error::from_raw_os_error(status as i32));
    }
    let actual = Allocation(actual);
    let actual_text = String::from_utf16(&canonical_descriptor(&actual)?).map_err(|_| invalid())?;
    let expected_text =
        String::from_utf16(&canonical_descriptor(&expected)?).map_err(|_| invalid())?;
    if actual_text.split("D:").next() != expected_text.split("D:").next() {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "state owner differs",
        ));
    }
    // SQLite may recreate WAL/SHM itself. Under the protected state directory
    // the resulting sole inherited ACE grants exactly the current owner FA.
    // Accept only that exact principal/access set, never an additional ACE.
    if !directory
        && actual_text
            .replace("D:AI(", "D:P(")
            .replace("D:(", "D:P(")
            .replace("D:PAI(", "D:P(")
            .replace("(A;ID;", "(A;;")
            == expected_text
    {
        return Ok(());
    }
    let (mut present, mut defaulted, mut acl) = (0, 0, ptr::null_mut());
    // SAFETY: expected owns a valid descriptor; ACL borrow remains alive below.
    if unsafe { GetSecurityDescriptorDacl(expected.0, &mut present, &mut acl, &mut defaulted) } == 0
        || present == 0
    {
        return Err(invalid());
    }
    // SAFETY: current ownership checked; only DACL of the held object is changed.
    let status = unsafe {
        SetSecurityInfo(
            file.as_raw_handle(),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
            ptr::null_mut(),
            ptr::null_mut(),
            acl,
            ptr::null_mut(),
        )
    };
    if status != 0 {
        return Err(io::Error::from_raw_os_error(status as i32));
    }
    verify_expected_acl(&file, &expected).map_err(|_| {
        io::Error::new(
            io::ErrorKind::PermissionDenied,
            "state ACL verification differs",
        )
    })
}
fn ordinary_path(path: &Path) -> PathBuf {
    let original: Vec<u16> = path.as_os_str().encode_wide().collect();
    PathBuf::from(std::ffi::OsString::from_wide(
        original
            .strip_prefix(&[92, 92, 63, 92])
            .unwrap_or(&original),
    ))
}
/// Validate ordinary drive syntax, then use verbatim Win32 syntax for I/O so
/// validated state paths retain long-path support. UNC/device paths stay denied.
fn wide_owned(path: &Path) -> io::Result<Vec<u16>> {
    let ordinary = ordinary_path(path);
    wide(&ordinary)
}
pub(super) fn create_owned_directory(path: &Path) -> io::Result<()> {
    let text = wide_owned(path)?;
    let descriptor = state_directory_descriptor()?;
    let attributes = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: descriptor.0,
        bInheritHandle: 0,
    };
    // SAFETY: validated terminated path and live protected current-user-only SD.
    if unsafe { CreateDirectoryW(text.as_ptr(), &attributes) } == 0 {
        return Err(io::Error::last_os_error());
    }
    restrict_owned_path(path, true)
}
pub(super) fn create_owned_file(path: &Path) -> io::Result<File> {
    create_private_file_name(wide_owned(path)?)
}
pub(super) fn publish_owned_file(source: &Path, target: &Path) -> io::Result<()> {
    let source = wide_owned(source)?;
    let target = wide_owned(target)?;
    // SAFETY: both terminated buffers remain live during this call. No replace
    // flag: an existing immutable target must never be overwritten.
    let result = unsafe {
        windows_sys::Win32::Storage::FileSystem::MoveFileExW(
            source.as_ptr(),
            target.as_ptr(),
            windows_sys::Win32::Storage::FileSystem::MOVEFILE_WRITE_THROUGH,
        )
    };
    if result == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}
fn verify_expected_acl(file: &File, expected: &Allocation) -> io::Result<()> {
    let mut raw = ptr::null_mut();
    // SAFETY: live file handle, all optional outputs null; descriptor out is
    // writable and will be owned/freed with LocalFree on success.
    let status = unsafe {
        GetSecurityInfo(
            file.as_raw_handle(),
            SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null_mut(),
            &mut raw,
        )
    };
    if status != 0 {
        return Err(io::Error::from_raw_os_error(status as i32));
    }
    let actual = Allocation(raw);
    // SetSecurityInfo may retain the auto-inherited bookkeeping bit alongside
    // protected DACL. With identical owner and ACEs it grants no extra access.
    let normalized = |sd: &Allocation| -> io::Result<String> {
        Ok(String::from_utf16(&canonical_descriptor(sd)?)
            .map_err(|_| invalid())?
            .replace("D:PAI(", "D:P("))
    };
    if normalized(&actual)? != normalized(expected)? {
        return Err(invalid());
    }
    Ok(())
}

/// Ordinary directory identity and ancestry binding, without ACL authorization.
pub(super) struct DirectoryBinding {
    path: PathBuf,
    _ancestors: Vec<File>,
}
impl DirectoryBinding {
    pub(super) fn open(path: &Path) -> io::Result<Self> {
        Self::acquire(path, false)
    }
    fn acquire(path: &Path, workcell_acl: bool) -> io::Result<Self> {
        // Only the exact local-drive verbatim prefix is removable. wide()
        // subsequently rejects UNC, device namespaces, traversal and aliases.
        let original: Vec<u16> = path.as_os_str().encode_wide().collect();
        let text = original
            .strip_prefix(&[92, 92, 63, 92])
            .unwrap_or(&original);
        if text.len() > 32762 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "directory path too long",
            ));
        }
        let normal = PathBuf::from(std::ffi::OsString::from_wide(text));
        let is_root = text.len() == 3
            && text[1] == 58
            && matches!(text[2], 47 | 92)
            && ((65..=90).contains(&text[0]) || (97..=122).contains(&text[0]));
        if is_root {
            wide(&normal.join("validation-only"))?;
        } else {
            wide(&normal)?;
        }
        // Normalize separators only after the lexical validation above.
        let normal = PathBuf::from(std::ffi::OsString::from_wide(
            &text
                .iter()
                .map(|v| if *v == 47 { 92 } else { *v })
                .collect::<Vec<_>>(),
        ));
        let mut ancestors = Vec::new();
        let chain: Vec<_> = normal.ancestors().collect();
        for current in chain.into_iter().rev() {
            let final_component = current == normal;
            let name: Vec<u16> = [92, 92, 63, 92]
                .into_iter()
                .chain(current.as_os_str().encode_wide())
                .chain(Some(0))
                .collect();
            // SAFETY: validated local absolute path, NUL terminated, with a
            // trusted internal verbatim prefix. Parent handles remain alive.
            // No-follow exposes a reparse point itself for shape rejection.
            // Write sharing as in PrivateDirectory::acquire.
            let raw = unsafe {
                CreateFileW(
                    name.as_ptr(),
                    FILE_LIST_DIRECTORY
                        | FILE_READ_ATTRIBUTES
                        | if final_component && workcell_acl {
                            READ_CONTROL
                        } else {
                            0
                        },
                    FILE_SHARE_READ | FILE_SHARE_WRITE,
                    ptr::null(),
                    OPEN_EXISTING,
                    FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS,
                    ptr::null_mut(),
                )
            };
            if raw == INVALID_HANDLE_VALUE {
                return Err(io::Error::last_os_error());
            }
            // SAFETY: successful open transfers the uniquely owned handle once.
            let file = unsafe { File::from_raw_handle(raw) };
            verify_shape(&file, true)?;
            if final_component && workcell_acl {
                verify_expected_acl(&file, &workcell_descriptor()?)?;
            }
            ancestors.push(file);
        }
        let prefixed = PathBuf::from(std::ffi::OsString::from_wide(
            &[92, 92, 63, 92]
                .into_iter()
                .chain(normal.as_os_str().encode_wide())
                .collect::<Vec<_>>(),
        ));
        let canonical = std::fs::canonicalize(prefixed)?;
        // A drive-letter input may resolve to a mapped network share. Keep the
        // published native binding within the supported verbatim-drive form,
        // rather than allowing an output UNC path that child APIs would use.
        let resolved: Vec<u16> = canonical.as_os_str().encode_wide().collect();
        if resolved.len() < 7
            || resolved[..4] != [92, 92, 63, 92]
            || !((65..=90).contains(&resolved[4]) || (97..=122).contains(&resolved[4]))
            || resolved[5..7] != [58, 92]
        {
            return Err(invalid());
        }
        Ok(Self {
            path: canonical,
            _ancestors: ancestors,
        })
    }
    pub(super) fn path(&self) -> &Path {
        &self.path
    }
    fn workcell_child(&self, name: &str) -> io::Result<PathBuf> {
        if name.is_empty()
            || name.chars().count() > 240
            || name.chars().any(char::is_control)
            || name.contains(['/', '\\'])
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid workcell child name",
            ));
        }
        // Validate the component with the same portable device/ADS rules before
        // appending it to our already validated canonical verbatim parent.
        wide(&Path::new("C:\\").join(name))?;
        let path = self.path.join(name);
        if path.as_os_str().encode_wide().count() > 32766 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "workcell path too long",
            ));
        }
        Ok(path)
    }
    pub(super) fn open_source_directory(&self, name: &str) -> io::Result<Self> {
        Self::acquire(&self.workcell_child(name)?, false)
    }
    pub(super) fn open_workcell_child(&self, name: &str) -> io::Result<Self> {
        Self::acquire(&self.workcell_child(name)?, true)
    }
    pub(super) fn open_source_file(&self, name: &str) -> io::Result<File> {
        let path = self.workcell_child(name)?;
        let text: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
        // SAFETY: validated child of retained directory, terminated native path.
        // No-follow and restrictive sharing keep this source stable against new
        // compatible write/delete opens while its returned handle is alive.
        let raw = unsafe {
            CreateFileW(
                text.as_ptr(),
                GENERIC_READ | FILE_READ_ATTRIBUTES,
                FILE_SHARE_READ,
                ptr::null(),
                OPEN_EXISTING,
                FILE_FLAG_OPEN_REPARSE_POINT,
                ptr::null_mut(),
            )
        };
        if raw == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: successful open transfers the unique handle exactly once.
        let file = unsafe { File::from_raw_handle(raw) };
        verify_shape(&file, false)?;
        Ok(file)
    }
    pub(super) fn create_workcell_file(&self, name: &str) -> io::Result<File> {
        let path = self.workcell_child(name)?;
        let text: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
        let sd = workcell_file_descriptor()?;
        let attributes = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: sd.0,
            bInheritHandle: 0,
        };
        // SAFETY: live protected descriptor, terminated validated child path,
        // retained parent handles; CREATE_NEW never truncates an existing entry.
        let raw = unsafe {
            CreateFileW(
                text.as_ptr(),
                GENERIC_READ | GENERIC_WRITE | READ_CONTROL | FILE_READ_ATTRIBUTES,
                0,
                &attributes,
                CREATE_NEW,
                FILE_FLAG_OPEN_REPARSE_POINT,
                ptr::null_mut(),
            )
        };
        if raw == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: successful creation transfers the unique handle exactly once.
        let file = unsafe { File::from_raw_handle(raw) };
        verify_shape(&file, false)?;
        verify_expected_acl(&file, &sd)?;
        Ok(file)
    }
    pub(super) fn create_workcell_child(&self, name: &str) -> io::Result<Self> {
        let path = self.workcell_child(name)?;
        let text: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
        let sd = workcell_descriptor()?;
        let attributes = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: sd.0,
            bInheritHandle: 0,
        };
        // SAFETY: held parent ancestry, validated single child, terminated native
        // long path and live descriptor. Creates only a new directory; no repair
        // or ACL changes to any existing entry are attempted.
        if unsafe { CreateDirectoryW(text.as_ptr(), &attributes) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Self::acquire(&path, true)
    }
}

/// Holds every ancestor from the volume root through the protected directory.
/// Share restrictions prevent compatible rename/delete/write opens while held;
/// they do not revoke pre-existing privileged handles or same-SID authority.
pub(super) struct PrivateDirectory {
    path: PathBuf,
    _ancestors: Vec<File>,
}
impl PrivateDirectory {
    pub(super) fn create(path: &Path) -> io::Result<Self> {
        Self::acquire(path, true)
    }
    pub(super) fn open(path: &Path) -> io::Result<Self> {
        Self::acquire(path, false)
    }
    fn acquire(path: &Path, create: bool) -> io::Result<Self> {
        wide(path)?;
        let chain: Vec<&Path> = path.ancestors().collect();
        let mut ancestors = Vec::with_capacity(chain.len());
        for current in chain.into_iter().rev() {
            let final_component = current == path;
            // The full path passed wide(), so these are solely its drive root
            // and validated prefixes. The root-only exception is internal.
            let mut name: Vec<u16> = vec![92, 92, 63, 92];
            name.extend(
                current
                    .as_os_str()
                    .encode_wide()
                    .map(|c| if c == 47 { 92 } else { c }),
            );
            name.push(0);
            if final_component && create {
                let sd = descriptor()?;
                let attributes = SECURITY_ATTRIBUTES {
                    nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
                    lpSecurityDescriptor: sd.0,
                    bInheritHandle: 0,
                };
                // SAFETY: validated terminated path and live security attributes;
                // parents are already held. This API creates only the last part.
                if unsafe { CreateDirectoryW(name.as_ptr(), &attributes) } == 0 {
                    return Err(io::Error::last_os_error());
                }
            }
            // SAFETY: each validated prefix is terminated and alive. No-follow
            // opens the final reparse point itself, which verify_shape rejects.
            // No component shares deletion, so none can be renamed or replaced.
            // Write sharing is needed for the internal open of any rename inside
            // the directory, also one by another process. It cannot turn an
            // ancestor into a reparse point: that requires an empty directory,
            // and every ancestor contains the next component, which is held.
            // Its verified DACL excludes other SIDs; same-SID changes excluded.
            let raw = unsafe {
                CreateFileW(
                    name.as_ptr(),
                    FILE_LIST_DIRECTORY
                        | FILE_READ_ATTRIBUTES
                        | if final_component { READ_CONTROL } else { 0 },
                    FILE_SHARE_READ | FILE_SHARE_WRITE,
                    ptr::null(),
                    OPEN_EXISTING,
                    FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS,
                    ptr::null_mut(),
                )
            };
            if raw == INVALID_HANDLE_VALUE {
                return Err(io::Error::last_os_error());
            }
            // SAFETY: successful open transfers unique handle ownership once.
            let file = unsafe { File::from_raw_handle(raw) };
            verify_shape(&file, true)?;
            if final_component {
                verify_acl(&file)
                    .or_else(|_| verify_expected_acl(&file, &state_directory_descriptor()?))?;
            }
            ancestors.push(file);
        }
        Ok(Self {
            path: path.to_owned(),
            _ancestors: ancestors,
        })
    }
    pub(super) fn path(&self) -> &Path {
        &self.path
    }
    fn child(&self, name: &str) -> io::Result<PathBuf> {
        if name.is_empty() || name.contains(['/', '\\']) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid private file name",
            ));
        }
        let path = self.path.join(name);
        wide(&path)?;
        Ok(path)
    }
    pub(super) fn create_file(&self, name: &str) -> io::Result<File> {
        create_private_file(&self.child(name)?)
    }
    pub(super) fn lock_file(&self, name: &str) -> io::Result<File> {
        let path = wide(&self.child(name)?)?;
        let sd = descriptor()?;
        let attributes = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: sd.0,
            bInheritHandle: 0,
        };
        let access = GENERIC_READ | GENERIC_WRITE | READ_CONTROL;
        // SAFETY: validated terminated child path and live descriptor. Exclusive
        // sharing denies concurrent read/write/delete opens; CREATE_NEW cannot
        // truncate an existing lock file or modify its security descriptor.
        let mut raw = unsafe {
            CreateFileW(
                path.as_ptr(),
                access,
                0,
                &attributes,
                CREATE_NEW,
                FILE_FLAG_OPEN_REPARSE_POINT,
                ptr::null_mut(),
            )
        };
        if raw == INVALID_HANDLE_VALUE {
            let error = io::Error::last_os_error();
            if error.kind() != io::ErrorKind::AlreadyExists {
                return Err(lock_error(error));
            }
            // SAFETY: same validated path, no-follow and non-truncating open.
            // Existing security is verified on the returned handle before use.
            raw = unsafe {
                CreateFileW(
                    path.as_ptr(),
                    access,
                    0,
                    ptr::null(),
                    OPEN_EXISTING,
                    FILE_FLAG_OPEN_REPARSE_POINT,
                    ptr::null_mut(),
                )
            };
            if raw == INVALID_HANDLE_VALUE {
                return Err(lock_error(io::Error::last_os_error()));
            }
        }
        // SAFETY: successful native open transfers unique handle ownership once.
        let file = unsafe { File::from_raw_handle(raw) };
        verify_private_file(&file)?;
        Ok(file)
    }
    pub(super) fn replace_file(&self, name: &str, bytes: &[u8]) -> io::Result<()> {
        let target = self.child(name)?;
        match self.open_file(name) {
            Ok(file) => drop(file),
            Err(error) if error.kind() == io::ErrorKind::NotFound => (),
            Err(error) => return Err(error),
        }
        let mut stage = None;
        for _ in 0..32 {
            let sequence = NEXT_STAGE
                .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_add(1))
                .map_err(|_| io::Error::other("private stage counter exhausted"))?;
            let stage_name = format!(".plugness-stage-{}-{sequence}", std::process::id());
            if stage_name == name {
                continue;
            }
            let path = wide(&self.child(&stage_name)?)?;
            let sd = descriptor()?;
            let attributes = SECURITY_ATTRIBUTES {
                nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
                lpSecurityDescriptor: sd.0,
                bInheritHandle: 0,
            };
            // SAFETY: terminated validated child and live SD/attributes; creates
            // an exclusive new file with DELETE needed for rename/rollback.
            let raw = unsafe {
                CreateFileW(
                    path.as_ptr(),
                    GENERIC_READ | GENERIC_WRITE | READ_CONTROL | DELETE,
                    0,
                    &attributes,
                    CREATE_NEW,
                    FILE_FLAG_OPEN_REPARSE_POINT,
                    ptr::null_mut(),
                )
            };
            if raw == INVALID_HANDLE_VALUE {
                let error = io::Error::last_os_error();
                if error.kind() == io::ErrorKind::AlreadyExists {
                    continue;
                }
                return Err(error);
            }
            // SAFETY: successful creation transfers unique handle once. Stage
            // cleanup is armed before ACL verification or writing can fail.
            let created = Stage {
                // SAFETY: successful creation yielded a uniquely owned handle.
                file: unsafe { File::from_raw_handle(raw) },
                committed: false,
            };
            verify_private_file(&created.file)?;
            stage = Some(created);
            break;
        }
        let mut stage = stage.ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::AlreadyExists,
                "private stage collision limit",
            )
        })?;
        stage.file.write_all(bytes)?;
        stage.file.sync_all()?;
        let target = wide(&target)?;
        let units = target.len() - 1;
        let offset = std::mem::offset_of!(FILE_RENAME_INFO, FileName);
        let size = (offset + target.len() * size_of::<u16>()).max(size_of::<FILE_RENAME_INFO>());
        let mut buffer = vec![0usize; size.div_ceil(size_of::<usize>())];
        // SAFETY: usize allocation provides FILE_RENAME_INFO alignment; size
        // covers the header plus the UTF-16 path and trailing NUL. Write only
        // fields so all padding remains initialized zero, then copy the tail.
        // FileNameLength excludes NUL; no reference to a fake larger array.
        unsafe {
            let header = buffer.as_mut_ptr().cast::<FILE_RENAME_INFO>();
            // REPLACE_IF_EXISTS | POSIX_SEMANTICS: readers that explicitly
            // share deletion retain the old object while new opens see the
            // replacement. Restrictive private readers still prevent rename.
            ptr::addr_of_mut!((*header).Anonymous.Flags).write(0x00000003);
            ptr::addr_of_mut!((*header).RootDirectory).write(ptr::null_mut());
            ptr::addr_of_mut!((*header).FileNameLength).write((units * 2) as u32);
            let tail = buffer.as_mut_ptr().cast::<u8>().add(offset).cast::<u16>();
            ptr::copy_nonoverlapping(target.as_ptr(), tail, target.len());
            if SetFileInformationByHandle(
                stage.file.as_raw_handle(),
                FileRenameInfoEx,
                buffer.as_ptr().cast(),
                size as u32,
            ) == 0
            {
                return Err(io::Error::last_os_error());
            }
        }
        stage.committed = true;
        Ok(())
    }
    pub(super) fn open_file(&self, name: &str) -> io::Result<File> {
        let path = wide(&self.child(name)?)?;
        // SAFETY: validated terminated child path, held ancestor handles and
        // no-follow open. The returned handle has read and security-query access.
        let raw = unsafe {
            CreateFileW(
                path.as_ptr(),
                GENERIC_READ | READ_CONTROL,
                FILE_SHARE_READ,
                ptr::null(),
                OPEN_EXISTING,
                FILE_FLAG_OPEN_REPARSE_POINT,
                ptr::null_mut(),
            )
        };
        if raw == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: unique successful native handle is transferred once.
        let file = unsafe { File::from_raw_handle(raw) };
        verify_private_file(&file)?;
        Ok(file)
    }
}

fn lock_error(error: io::Error) -> io::Error {
    match error.raw_os_error() {
        Some(32 | 33) => io::Error::new(io::ErrorKind::WouldBlock, "private lock unavailable"),
        _ => error,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs,
        io::Write,
        sync::atomic::{AtomicU64, Ordering},
    };
    static NEXT: AtomicU64 = AtomicU64::new(0);
    fn root() -> std::path::PathBuf {
        let path = std::env::temp_dir().join(format!(
            "plugness-platform-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        path
    }
    #[test]
    fn owned_state_files_keep_verbatim_long_path_support() {
        let root = root().canonicalize().unwrap();
        let mut directory = root.clone();
        for n in 0..5 {
            directory.push(format!("{n}{}", "x".repeat(65)));
            create_owned_directory(&directory).unwrap();
        }
        assert!(directory.as_os_str().encode_wide().count() > 300);
        let stage = directory.join("stage");
        let target = directory.join("published");
        let mut file = create_owned_file(&stage).unwrap();
        file.write_all(b"private").unwrap();
        file.sync_all().unwrap();
        drop(file);
        publish_owned_file(&stage, &target).unwrap();
        restrict_owned_path(&target, false).unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"private");
        let mut duplicate = create_owned_file(&stage).unwrap();
        duplicate.write_all(b"different").unwrap();
        drop(duplicate);
        assert!(publish_owned_file(&stage, &target).is_err());
        assert_eq!(fs::read(&target).unwrap(), b"private");
        let private = PrivateDirectory::open(&ordinary_path(&directory)).unwrap();
        let lock = private.lock_file("long-path.lock").unwrap();
        private.replace_file("notification", b"first").unwrap();
        private.replace_file("notification", b"second").unwrap();
        assert_eq!(fs::read(directory.join("notification")).unwrap(), b"second");
        drop(lock);
        drop(private);
        assert_eq!(
            root.parent().unwrap(),
            std::env::temp_dir().canonicalize().unwrap()
        );
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn private_creation_verified_before_write_and_reopen() {
        let root = root();
        let path = root.join("private");
        let mut file = create_private_file(&path).unwrap();
        verify_private_file(&file).unwrap();
        file.write_all(b"fixture").unwrap();
        assert!(File::open(&path).is_err());
        drop(file);
        verify_private_file(&File::open(&path).unwrap()).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"fixture");
        fs::remove_file(path).unwrap();
        fs::remove_dir(root).unwrap();
    }
    #[test]
    fn existing_file_and_directory_are_not_overwritten() {
        let root = root();
        let path = root.join("existing");
        fs::write(&path, b"preserve").unwrap();
        assert!(create_private_file(&path).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"preserve");
        assert!(create_private_file(&root).is_err());
        fs::remove_file(path).unwrap();
        fs::remove_dir(root).unwrap();
    }
    #[test]
    fn default_permissions_are_not_treated_as_private() {
        let root = root();
        let path = root.join("default");
        let file = File::create(&path).unwrap();
        assert!(verify_private_file(&file).is_err());
        drop(file);
        fs::remove_file(path).unwrap();
        fs::remove_dir(root).unwrap();
    }
    #[test]
    fn ambiguous_and_nonlocal_paths_are_rejected_before_creation() {
        for path in [
            "relative",
            "C:relative",
            "C:\\",
            "\\\\server\\share\\file",
            "\\\\.\\NUL",
            "\\\\?\\C:\\file",
            "C:\\file:stream",
            "C:\\a\\..\\file",
            "C:\\a\\.\\file",
            "C:\\file.",
            "C:\\file ",
            "C:\\CON.txt",
            "C:\\NUL",
            "C:\\aux",
            "C:\\PRN.log",
            "C:\\COM1",
            "C:\\LPT9.txt",
        ] {
            assert!(wide(Path::new(path)).is_err(), "{path}");
        }
        assert!(wide(Path::new("C:\\valid\\COM10.txt")).is_ok());
    }
    #[test]
    fn ordinal_containment_observes_unicode_and_component_boundaries() {
        use std::cmp::Ordering;
        assert_eq!(
            compare_names_ordinal("ÄREA", "ärea").unwrap(),
            Ordering::Equal
        );
        assert_eq!(compare_names_ordinal("a", "B").unwrap(), Ordering::Less);
        assert_eq!(compare_names_ordinal("b", "A").unwrap(), Ordering::Greater);
        assert_eq!(compare_names_ordinal("", "").unwrap(), Ordering::Equal);
        assert!(compare_names_ordinal("a\0b", "ab").is_err());
        assert!(path_within(Path::new("C:\\ÄREA\\file"), Path::new("c:\\ärea")).unwrap());
        assert!(!path_within(Path::new("C:\\ÄREAS\\file"), Path::new("c:\\ärea")).unwrap());
        assert!(!path_within(Path::new("D:\\ärea"), Path::new("C:\\ärea")).unwrap());
        assert!(path_within(Path::new("relative"), Path::new("C:\\ärea")).is_err());
    }
    #[test]
    fn hardlinked_private_files_are_rejected() {
        let root = root();
        let path = root.join("private");
        let alias = root.join("alias");
        drop(create_private_file(&path).unwrap());
        fs::hard_link(&path, &alias).unwrap();
        assert!(verify_private_file(&File::open(&path).unwrap()).is_err());
        fs::remove_file(alias).unwrap();
        fs::remove_file(path).unwrap();
        fs::remove_dir(root).unwrap();
    }
    #[test]
    fn replacement_initial_publish_and_rotation_preserve_private_acl() {
        let root = root();
        let home = root.join("home");
        let directory = PrivateDirectory::create(&home).unwrap();
        directory.replace_file("operator.token", b"first").unwrap();
        directory.replace_file("operator.token", b"second").unwrap();
        let file = directory.open_file("operator.token").unwrap();
        verify_private_file(&file).unwrap();
        drop(file);
        assert_eq!(fs::read(home.join("operator.token")).unwrap(), b"second");
        assert_eq!(fs::read_dir(&home).unwrap().count(), 1);
        drop(directory);
        fs::remove_file(home.join("operator.token")).unwrap();
        fs::remove_dir(home).unwrap();
        fs::remove_dir(root).unwrap();
    }
    #[test]
    fn replacement_names_remain_exact_at_every_utf16_alignment() {
        let root = root();
        let home = root.join("home");
        let directory = PrivateDirectory::create(&home).unwrap();
        let names: Vec<String> = (1..=16)
            .map(|n| format!("한{}", "x".repeat(n - 1)))
            .collect();
        for name in &names {
            directory.replace_file(name, b"fixture").unwrap();
            assert_eq!(fs::read(home.join(name)).unwrap(), b"fixture");
        }
        let mut actual: Vec<_> = fs::read_dir(&home)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        let mut expected = names.clone();
        actual.sort();
        expected.sort();
        assert_eq!(actual, expected);
        drop(directory);
        for name in names {
            fs::remove_file(home.join(name)).unwrap();
        }
        fs::remove_dir(home).unwrap();
        fs::remove_dir(root).unwrap();
    }
    #[test]
    fn exclusive_lock_reacquires_without_truncating_and_rejects_broad_acl() {
        let root = root();
        let home = root.join("home");
        let directory = PrivateDirectory::create(&home).unwrap();
        let mut lock = directory.lock_file("daemon.lock").unwrap();
        lock.write_all(b"preserved fixture").unwrap();
        assert!(
            matches!(directory.lock_file("daemon.lock"), Err(error) if error.kind()==io::ErrorKind::WouldBlock)
        );
        drop(lock);
        let lock = directory.lock_file("daemon.lock").unwrap();
        assert_eq!(lock.metadata().unwrap().len(), 17);
        drop(lock);
        assert_eq!(
            fs::read(home.join("daemon.lock")).unwrap(),
            b"preserved fixture"
        );
        fs::write(home.join("broad"), b"unchanged").unwrap();
        assert!(directory.lock_file("broad").is_err());
        assert_eq!(fs::read(home.join("broad")).unwrap(), b"unchanged");
        drop(directory);
        fs::remove_file(home.join("daemon.lock")).unwrap();
        fs::remove_file(home.join("broad")).unwrap();
        fs::remove_dir(home).unwrap();
        fs::remove_dir(root).unwrap();
    }
    #[test]
    fn held_binding_permits_replacement_in_ancestors_but_not_their_rename() {
        let root = std::env::temp_dir().join(format!("plugness-held-{}", std::process::id()));
        let inner = root.join("state").join("inner");
        std::fs::create_dir_all(&inner).unwrap();
        let binding = DirectoryBinding::open(&inner).unwrap();
        let (from, to) = (root.join("state/new"), root.join("state/current"));
        std::fs::write(&to, b"old").unwrap();
        std::fs::write(&from, b"new").unwrap();
        std::fs::rename(&from, &to).unwrap();
        assert_eq!(std::fs::read(&to).unwrap(), b"new");
        assert!(std::fs::rename(root.join("state"), root.join("moved")).is_err());
        assert!(std::fs::rename(&inner, root.join("state/moved")).is_err());
        drop(binding);
        std::fs::remove_dir_all(&root).unwrap();
    }
    #[test]
    fn replacement_preserves_delete_sharing_reader() {
        use std::io::Read;
        let root = root();
        let home = root.join("home");
        let directory = PrivateDirectory::create(&home).unwrap();
        directory.replace_file("live", b"old").unwrap();
        let mut reader = File::open(home.join("live")).unwrap();
        directory.replace_file("live", b"new").unwrap();
        let mut old = Vec::new();
        reader.read_to_end(&mut old).unwrap();
        assert_eq!(old, b"old");
        assert_eq!(fs::read(home.join("live")).unwrap(), b"new");
        drop(reader);
        drop(directory);
        fs::remove_file(home.join("live")).unwrap();
        fs::remove_dir(home).unwrap();
        fs::remove_dir(root).unwrap();
    }
    #[test]
    fn replacement_unsafe_and_locked_targets_preserved() {
        let root = root();
        let home = root.join("home");
        let directory = PrivateDirectory::create(&home).unwrap();
        // Inheritance is disabled on home, so an ordinary new file does not
        // acquire the required explicitly protected DACL.
        fs::write(home.join("unsafe"), b"old").unwrap();
        assert!(directory.replace_file("unsafe", b"new").is_err());
        assert_eq!(fs::read(home.join("unsafe")).unwrap(), b"old");
        directory.replace_file("private", b"old").unwrap();
        let locked = directory.open_file("private").unwrap();
        assert!(directory.replace_file("private", b"new").is_err());
        drop(locked);
        assert_eq!(fs::read(home.join("private")).unwrap(), b"old");
        assert_eq!(fs::read_dir(&home).unwrap().count(), 2);
        drop(directory);
        fs::remove_file(home.join("unsafe")).unwrap();
        fs::remove_file(home.join("private")).unwrap();
        fs::remove_dir(home).unwrap();
        fs::remove_dir(root).unwrap();
    }
}
