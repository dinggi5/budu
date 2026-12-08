// Windows 실행 파일·부모/조상 디렉터리 NTFS 소유자·DACL 검증 —
// 현재 사용자·SYSTEM·Administrators·TrustedInstaller 외의 어떤 계정·그룹에게도
// 소유권 또는 유효 쓰기·삭제·권한 변경·리파스 포인트 변경 권한이 열려 있으면 차단한다(닫힌 쪽).

use std::ffi::c_void;
use std::os::windows::ffi::OsStrExt as _;
use std::os::windows::fs::MetadataExt as _;
use std::path::Path;

const FILE_WRITE_DATA: u32 = 0x0002;
const FILE_APPEND_DATA: u32 = 0x0004;
const FILE_WRITE_EA: u32 = 0x0010;
const FILE_DELETE_CHILD: u32 = 0x0040;
const FILE_WRITE_ATTRIBUTES: u32 = 0x0100;
const DELETE: u32 = 0x0001_0000;
const WRITE_DAC: u32 = 0x0004_0000;
const WRITE_OWNER: u32 = 0x0008_0000;
const GENERIC_ALL: u32 = 0x1000_0000;
const GENERIC_WRITE: u32 = 0x4000_0000;

/// 파일·직계 부모·리파스 포인트(심링크/정션)에서 거절할 쓰기·삭제·권한/속성 변경 비트.
const DIRECT_WRITE_MASK: u32 = FILE_WRITE_DATA
    | FILE_APPEND_DATA
    | FILE_WRITE_EA
    | FILE_DELETE_CHILD
    | FILE_WRITE_ATTRIBUTES
    | DELETE
    | WRITE_DAC
    | WRITE_OWNER;

/// 일반 상위 조상 디렉터리에서 거절할 하위 폴더 교체·삭제·ACL 탈취 비트.
const ANCESTOR_REPLACE_MASK: u32 = FILE_DELETE_CHILD | DELETE | WRITE_DAC | WRITE_OWNER;

const SE_FILE_OBJECT: u32 = 1;
const OWNER_SECURITY_INFORMATION: u32 = 1;
const DACL_SECURITY_INFORMATION: u32 = 4;
const ACL_SIZE_INFORMATION_CLASS: u32 = 2;
const TOKEN_QUERY: u32 = 0x0008;
const TOKEN_USER_CLASS: u32 = 1;
const READ_CONTROL: u32 = 0x0002_0000;
const FILE_SHARE_ALL: u32 = 0x1 | 0x2 | 0x4;
const OPEN_EXISTING: u32 = 3;
const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;

// winnt.h ACE_TYPE · WELL_KNOWN_SID_TYPE
const ACCESS_ALLOWED_ACE_TYPE: u8 = 0;
const ACCESS_DENIED_ACE_TYPE: u8 = 1;
const ACCESS_DENIED_OBJECT_ACE_TYPE: u8 = 6;
const ACCESS_ALLOWED_CALLBACK_ACE_TYPE: u8 = 9;
const ACCESS_DENIED_CALLBACK_ACE_TYPE: u8 = 10;
const ACCESS_DENIED_CALLBACK_OBJECT_ACE_TYPE: u8 = 12;
const INHERIT_ONLY_ACE: u8 = 0x08;
const WIN_WORLD_SID: u32 = 1; // Everyone (S-1-1-0)
const WIN_LOCAL_SYSTEM_SID: u32 = 22; // NT AUTHORITY\SYSTEM
const WIN_BUILTIN_ADMINISTRATORS_SID: u32 = 26; // BUILTIN\Administrators
const TRUSTED_INSTALLER_SID: &str = "S-1-5-80-956008885-3418522649-1831038044-1853292631-2271478464";

#[repr(C)]
struct AclSizeInformation {
    ace_count: u32,
    acl_bytes_in_use: u32,
    acl_bytes_free: u32,
}

#[repr(C)]
struct AceHeader {
    ace_type: u8,
    ace_flags: u8,
    ace_size: u16,
}

#[repr(C)]
struct StandardAce {
    header: AceHeader,
    mask: u32,
    sid_start: u32,
}

#[repr(C)]
struct SidAndAttributes {
    sid: *mut c_void,
    attributes: u32,
}

#[link(name = "advapi32")]
extern "system" {
    fn GetSecurityInfo(
        handle: *mut c_void,
        object_type: u32,
        security_info: u32,
        owner: *mut *mut c_void,
        group: *mut *mut c_void,
        dacl: *mut *mut c_void,
        sacl: *mut *mut c_void,
        sd: *mut *mut c_void,
    ) -> u32;
    fn GetAclInformation(acl: *mut c_void, info: *mut c_void, len: u32, class: u32) -> i32;
    fn GetAce(acl: *mut c_void, idx: u32, ace: *mut *mut c_void) -> i32;
    fn IsWellKnownSid(sid: *const c_void, well_known: u32) -> i32;
    fn EqualSid(sid1: *const c_void, sid2: *const c_void) -> i32;
    fn OpenProcessToken(proc: *mut c_void, access: u32, token: *mut *mut c_void) -> i32;
    fn GetTokenInformation(
        token: *mut c_void,
        class: u32,
        info: *mut c_void,
        len: u32,
        ret_len: *mut u32,
    ) -> i32;
    fn ConvertStringSidToSidW(str_sid: *const u16, sid: *mut *mut c_void) -> i32;
}

#[link(name = "kernel32")]
extern "system" {
    fn GetCurrentProcess() -> *mut c_void;
    fn CreateFileW(
        name: *const u16,
        access: u32,
        share: u32,
        sec: *const c_void,
        disp: u32,
        flags: u32,
        template: *mut c_void,
    ) -> *mut c_void;
    fn CloseHandle(h: *mut c_void) -> i32;
    fn LocalFree(mem: *mut c_void) -> *mut c_void;
}

struct LocalMem(*mut c_void);
impl Drop for LocalMem {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { LocalFree(self.0); }
        }
    }
}

struct WinHandle(*mut c_void);
impl Drop for WinHandle {
    fn drop(&mut self) {
        let invalid = (-1isize) as *mut c_void;
        if !self.0.is_null() && self.0 != invalid {
            unsafe { CloseHandle(self.0); }
        }
    }
}

fn expand_generic_write(mask: u32) -> u32 {
    let mut out = mask;
    if (mask & GENERIC_ALL) != 0 {
        out |= DIRECT_WRITE_MASK;
    }
    if (mask & GENERIC_WRITE) != 0 {
        out |= FILE_WRITE_DATA | FILE_APPEND_DATA | FILE_WRITE_EA | FILE_WRITE_ATTRIBUTES;
    }
    out
}

struct TrustedPrincipals {
    _token_buf: Vec<u8>,
    user_sid: *const c_void,
    trusted_installer: Option<LocalMem>,
}

impl TrustedPrincipals {
    fn load() -> Option<Self> {
        let mut tok: *mut c_void = std::ptr::null_mut();
        if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut tok) } == 0 || tok.is_null() {
            return None;
        }
        let _tok = WinHandle(tok);
        let mut needed: u32 = 0;
        unsafe { GetTokenInformation(tok, TOKEN_USER_CLASS, std::ptr::null_mut(), 0, &mut needed); }
        if needed < std::mem::size_of::<SidAndAttributes>() as u32 {
            return None;
        }
        let mut buf = vec![0u8; needed as usize];
        let ok = unsafe {
            GetTokenInformation(tok, TOKEN_USER_CLASS, buf.as_mut_ptr().cast(), needed, &mut needed)
        };
        if ok == 0 {
            return None;
        }
        let user_sid = unsafe { (*(buf.as_ptr() as *const SidAndAttributes)).sid } as *const c_void;
        if user_sid.is_null() {
            return None;
        }
        let ti_wide: Vec<u16> = TRUSTED_INSTALLER_SID.encode_utf16().chain(std::iter::once(0)).collect();
        let mut ti_sid: *mut c_void = std::ptr::null_mut();
        let trusted_installer =
            (unsafe { ConvertStringSidToSidW(ti_wide.as_ptr(), &mut ti_sid) } != 0 && !ti_sid.is_null())
                .then_some(LocalMem(ti_sid));
        Some(Self { _token_buf: buf, user_sid, trusted_installer })
    }

    fn is_trusted(&self, sid: *const c_void) -> bool {
        if sid.is_null() {
            return false;
        }
        (unsafe { EqualSid(sid, self.user_sid) != 0 })
            || (unsafe { IsWellKnownSid(sid, WIN_LOCAL_SYSTEM_SID) != 0 })
            || (unsafe { IsWellKnownSid(sid, WIN_BUILTIN_ADMINISTRATORS_SID) != 0 })
            || self.trusted_installer.as_ref().is_some_and(|ti| unsafe { EqualSid(sid, ti.0) != 0 })
    }
}

fn is_reparse_point(path: &Path) -> bool {
    std::fs::symlink_metadata(path)
        .map(|m| (m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) != 0)
        .unwrap_or(true)
}

/// 단일 파일·디렉터리·리파스 포인트 자체의 소유자와 DACL 을 Windows 평가 순서대로 검사한다.
fn path_security_safe(path: &Path, check_mask: u32, principals: &TrustedPrincipals) -> bool {
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
    let invalid = (-1isize) as *mut c_void;
    let handle = unsafe {
        CreateFileW(
            wide.as_ptr(),
            READ_CONTROL,
            FILE_SHARE_ALL,
            std::ptr::null(),
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT,
            std::ptr::null_mut(),
        )
    };
    if handle.is_null() || handle == invalid {
        return false;
    }
    let _h = WinHandle(handle);

    let (mut owner, mut dacl, mut sd) = (std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut());
    let rc = unsafe {
        GetSecurityInfo(
            handle,
            SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
            &mut owner,
            std::ptr::null_mut(),
            &mut dacl,
            std::ptr::null_mut(),
            &mut sd,
        )
    };
    let _sd = LocalMem(sd);
    if rc != 0 || dacl.is_null() || !principals.is_trusted(owner) {
        return false;
    }

    let mut info = AclSizeInformation { ace_count: 0, acl_bytes_in_use: 0, acl_bytes_free: 0 };
    let ok = unsafe {
        GetAclInformation(
            dacl,
            (&mut info as *mut AclSizeInformation).cast(),
            std::mem::size_of::<AclSizeInformation>() as u32,
            ACL_SIZE_INFORMATION_CLASS,
        )
    };
    if ok == 0 {
        return false;
    }
    let mut world_denied = 0u32;
    let mut sid_denied: Vec<(*const c_void, u32)> = Vec::new();
    for idx in 0..info.ace_count {
        let mut ace_ptr: *mut c_void = std::ptr::null_mut();
        if unsafe { GetAce(dacl, idx, &mut ace_ptr) } == 0 || ace_ptr.is_null() {
            return false;
        }
        let header = unsafe { &*(ace_ptr as *const AceHeader) };
        if (header.ace_flags & INHERIT_ONLY_ACE) != 0 {
            continue;
        }
        match header.ace_type {
            ACCESS_DENIED_ACE_TYPE => {
                if usize::from(header.ace_size) < std::mem::size_of::<StandardAce>() {
                    continue;
                }
                let ace = unsafe { &*(ace_ptr as *const StandardAce) };
                let sid = std::ptr::addr_of!(ace.sid_start).cast::<c_void>();
                let bits = expand_generic_write(ace.mask);
                if unsafe { IsWellKnownSid(sid, WIN_WORLD_SID) } != 0 {
                    world_denied |= bits;
                } else if let Some(slot) = sid_denied.iter_mut().find(|(s, _)| unsafe { EqualSid(*s, sid) } != 0) {
                    slot.1 |= bits;
                } else {
                    sid_denied.push((sid, bits));
                }
            }
            ACCESS_ALLOWED_ACE_TYPE | ACCESS_ALLOWED_CALLBACK_ACE_TYPE => {
                if usize::from(header.ace_size) < std::mem::size_of::<StandardAce>() {
                    return false;
                }
                let ace = unsafe { &*(ace_ptr as *const StandardAce) };
                let sid = std::ptr::addr_of!(ace.sid_start).cast::<c_void>();
                if principals.is_trusted(sid) {
                    continue;
                }
                let specific_denied = sid_denied
                    .iter()
                    .find(|(s, _)| unsafe { EqualSid(*s, sid) } != 0)
                    .map(|(_, m)| *m)
                    .unwrap_or(0);
                if (expand_generic_write(ace.mask) & check_mask & !(world_denied | specific_denied)) != 0 {
                    return false;
                }
            }
            // 조건부/객체 DENY 는 deny 로 인정하지 않고 안전하게 넘어간다.
            ACCESS_DENIED_OBJECT_ACE_TYPE
            | ACCESS_DENIED_CALLBACK_ACE_TYPE
            | ACCESS_DENIED_CALLBACK_OBJECT_ACE_TYPE => {}
            // 객체 허용(ACCESS_ALLOWED_OBJECT_ACE·콜백 객체) 및 알 수 없는 ACE 는 닫힌 쪽 거절.
            _ => return false,
        }
    }
    true
}

/// 실행 파일·직계 부모·상위 조상(심링크/정션 자체 및 실제 대상 포함)의 NTFS 소유자·DACL 이 안전한지 확인한다.
pub(super) fn windows_executable_dacl_safe(p: &Path) -> bool {
    let Some(principals) = TrustedPrincipals::load() else {
        return false;
    };
    let check_chain = |target: &Path| -> bool {
        let Some(parent) = target.parent() else {
            return false;
        };
        if !path_security_safe(target, DIRECT_WRITE_MASK, &principals)
            || !path_security_safe(parent, DIRECT_WRITE_MASK, &principals)
        {
            return false;
        }
        let mut cur = parent.parent();
        while let Some(anc) = cur {
            let mask = if is_reparse_point(anc) { DIRECT_WRITE_MASK } else { ANCESTOR_REPLACE_MASK };
            if !path_security_safe(anc, mask, &principals) {
                return false;
            }
            cur = anc.parent();
        }
        true
    };
    let Ok(real) = std::fs::canonicalize(p) else {
        return false;
    };
    if !check_chain(p) {
        return false;
    }
    if real != p && !check_chain(&real) {
        return false;
    }
    true
}
