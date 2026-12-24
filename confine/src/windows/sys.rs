//! The calls into Windows, and nothing else. Every `unsafe` of the Windows
//! part is in this file.
//!
//! Each call here passes the system numbers, texts that end in a zero and
//! live for the length of the call, structures laid out as the system's own
//! headers lay them out, living in this function for the length of the
//! call, or a place of this function's for the system to write one value
//! to. What the system hands back to be freed is freed here, once.
#![allow(unsafe_code)]
// The names are the system's own; the fields are read by the system.
#![allow(non_snake_case, dead_code)]

use std::ffi::c_void;
use std::io;
use std::mem::size_of;
use std::ptr::{null, null_mut};

type Handle = *mut c_void;
type Psid = *mut c_void;

/// `TRUSTEE_W`.
#[repr(C)]
struct Trustee {
    multiple: *mut c_void,
    operation: u32,
    form: u32,
    kind: u32,
    name: *mut u16,
}

/// `EXPLICIT_ACCESS_W`.
#[repr(C)]
struct ExplicitAccess {
    permissions: u32,
    mode: u32,
    inheritance: u32,
    trustee: Trustee,
}

/// `SECURITY_CAPABILITIES`.
#[repr(C)]
struct SecurityCapabilities {
    sid: Psid,
    capabilities: *mut c_void,
    count: u32,
    reserved: u32,
}

/// `STARTUPINFOW`.
#[repr(C)]
struct StartupInfo {
    cb: u32,
    reserved: *mut u16,
    desktop: *mut u16,
    title: *mut u16,
    x: u32,
    y: u32,
    x_size: u32,
    y_size: u32,
    x_chars: u32,
    y_chars: u32,
    fill: u32,
    flags: u32,
    show: u16,
    reserved2_len: u16,
    reserved2: *mut u8,
    input: Handle,
    output: Handle,
    error: Handle,
}

/// `STARTUPINFOEXW`.
#[repr(C)]
struct StartupInfoEx {
    info: StartupInfo,
    attributes: *mut c_void,
}

/// `PROCESS_INFORMATION`.
#[repr(C)]
struct ProcessInformation {
    process: Handle,
    thread: Handle,
    process_id: u32,
    thread_id: u32,
}

#[link(name = "kernel32")]
extern "system" {
    fn LocalFree(memory: *mut c_void) -> *mut c_void;
    fn GetStdHandle(which: u32) -> Handle;
    fn CloseHandle(handle: Handle) -> i32;
    fn WaitForSingleObject(handle: Handle, milliseconds: u32) -> u32;
    fn GetExitCodeProcess(process: Handle, code: *mut u32) -> i32;
    fn InitializeProcThreadAttributeList(
        list: *mut c_void,
        count: u32,
        flags: u32,
        size: *mut usize,
    ) -> i32;
    fn UpdateProcThreadAttribute(
        list: *mut c_void,
        flags: u32,
        attribute: usize,
        value: *const c_void,
        size: usize,
        previous: *mut c_void,
        returned: *mut usize,
    ) -> i32;
    fn DeleteProcThreadAttributeList(list: *mut c_void);
    fn CreateProcessW(
        application: *const u16,
        command_line: *mut u16,
        process_attributes: *mut c_void,
        thread_attributes: *mut c_void,
        inherit_handles: i32,
        flags: u32,
        environment: *mut c_void,
        directory: *const u16,
        startup: *mut StartupInfo,
        made: *mut ProcessInformation,
    ) -> i32;
}

#[link(name = "advapi32")]
extern "system" {
    fn GetNamedSecurityInfoW(
        name: *const u16,
        kind: u32,
        which: u32,
        owner: *mut Psid,
        group: *mut Psid,
        dacl: *mut *mut c_void,
        sacl: *mut *mut c_void,
        descriptor: *mut *mut c_void,
    ) -> u32;
    fn SetNamedSecurityInfoW(
        name: *mut u16,
        kind: u32,
        which: u32,
        owner: Psid,
        group: Psid,
        dacl: *mut c_void,
        sacl: *mut c_void,
    ) -> u32;
    fn SetEntriesInAclW(
        count: u32,
        entries: *const ExplicitAccess,
        old: *mut c_void,
        new: *mut *mut c_void,
    ) -> u32;
    fn FreeSid(sid: Psid) -> *mut c_void;
}

#[link(name = "userenv")]
extern "system" {
    fn DeriveAppContainerSidFromAppContainerName(name: *const u16, sid: *mut Psid) -> i32;
    fn CreateAppContainerProfile(
        name: *const u16,
        display_name: *const u16,
        description: *const u16,
        capabilities: *mut c_void,
        count: u32,
        sid: *mut Psid,
    ) -> i32;
}

const SE_FILE_OBJECT: u32 = 1;
const DACL_SECURITY_INFORMATION: u32 = 4;
const GRANT_ACCESS: u32 = 1;
const TRUSTEE_IS_SID: u32 = 0;
const TRUSTEE_IS_WELL_KNOWN_GROUP: u32 = 5;
const PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES: usize = 0x0002_0009;
const PROC_THREAD_ATTRIBUTE_HANDLE_LIST: usize = 0x0002_0002;
const EXTENDED_STARTUPINFO_PRESENT: u32 = 0x0008_0000;
/// The new process is given no console: not this one's, and none of its own.
const DETACHED_PROCESS: u32 = 0x8;
const WAIT_OBJECT_0: u32 = 0;
/// What the system gives for a handle there is none of.
const INVALID_HANDLE: isize = -1;
const STARTF_USESTDHANDLES: u32 = 0x100;
const STD_INPUT_HANDLE: u32 = -10_i32 as u32;
const STD_OUTPUT_HANDLE: u32 = -11_i32 as u32;
const STD_ERROR_HANDLE: u32 = -12_i32 as u32;
const INFINITE: u32 = 0xffff_ffff;

/// The name the system knows an AppContainer by, owned.
pub struct Sid(Psid);

impl Drop for Sid {
    fn drop(&mut self) {
        // SAFETY: the system made this, handed it over to be freed with
        // this call, and it is freed nowhere else.
        unsafe {
            FreeSid(self.0);
        }
    }
}

/// A text as the system takes it. One with a zero in it is refused.
fn ended(text: &[u16]) -> io::Result<Vec<u16>> {
    if text.contains(&0) {
        return Err(io::Error::other("a zero in a name"));
    }
    let mut ended = text.to_vec();
    ended.push(0);
    Ok(ended)
}

/// The name the system gives the AppContainer that goes by this name. No
/// such AppContainer has to have been made: the name is worked out.
pub fn derive(name: &[u16]) -> io::Result<Sid> {
    let name = ended(name)?;
    let mut sid: Psid = null_mut();
    // SAFETY: `name` ends in a zero and lives through the call; `sid` is
    // where the system puts what it made.
    let result = unsafe { DeriveAppContainerSidFromAppContainerName(name.as_ptr(), &mut sid) };
    if result < 0 || sid.is_null() {
        return Err(io::Error::other(format!(
            "no AppContainer name can be had: {result:#x}"
        )));
    }
    Ok(Sid(sid))
}

/// The AppContainer of this name, made known to the system if it was not:
/// the system starts no process in one it has not been told of. It is
/// given no capabilities. One that is known already is taken as it is.
pub fn container(name: &[u16]) -> io::Result<Sid> {
    let ended_name = ended(name)?;
    let mut sid: Psid = null_mut();
    // SAFETY: the name ends in a zero and lives through the call, and is
    // given three times over, as name, as what is shown, and as what is
    // said of it; `sid` is where the system puts what it made.
    let result = unsafe {
        CreateAppContainerProfile(
            ended_name.as_ptr(),
            ended_name.as_ptr(),
            ended_name.as_ptr(),
            null_mut(),
            0,
            &mut sid,
        )
    };
    if result >= 0 && !sid.is_null() {
        return Ok(Sid(sid));
    }
    // Known already, or not to be made: its name can still be worked out,
    // and whether a process starts in it is then seen.
    derive(name)
}

/// Add to what is at `path` an entry that allows `sid` these rights, passed
/// on to what lies under it as `inheritance` says. What is there already
/// stays.
pub fn grant(path: &[u16], sid: &Sid, rights: u32, inheritance: u32) -> io::Result<()> {
    let mut path = ended(path)?;
    let failed = |code: u32| io::Error::from_raw_os_error(code as i32);
    let (mut dacl, mut descriptor): (*mut c_void, *mut c_void) = (null_mut(), null_mut());
    // SAFETY: `path` ends in a zero; the two places are where the system
    // puts a list and the block that holds it, to be freed below.
    let code = unsafe {
        GetNamedSecurityInfoW(
            path.as_ptr(),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION,
            null_mut(),
            null_mut(),
            &mut dacl,
            null_mut(),
            &mut descriptor,
        )
    };
    if code != 0 {
        return Err(failed(code));
    }
    if dacl.is_null() {
        // No list means everyone is allowed everything; a list with one
        // entry in its place would shut everyone else out.
        // SAFETY: handed over by the system to be freed with this call.
        unsafe { LocalFree(descriptor) };
        return Err(io::Error::other("it has no access list to add to"));
    }
    let entry = ExplicitAccess {
        permissions: rights,
        mode: GRANT_ACCESS,
        inheritance,
        trustee: Trustee {
            multiple: null_mut(),
            operation: 0,
            form: TRUSTEE_IS_SID,
            kind: TRUSTEE_IS_WELL_KNOWN_GROUP,
            name: sid.0.cast(),
        },
    };
    let mut new: *mut c_void = null_mut();
    // SAFETY: `entry` and the old list live through the call; `new` is
    // where the system puts the list it makes, to be freed below.
    let code = unsafe { SetEntriesInAclW(1, &entry, dacl, &mut new) };
    let code = if code == 0 {
        // SAFETY: `path` ends in a zero and is not changed by the call;
        // `new` is the list just made.
        unsafe {
            SetNamedSecurityInfoW(
                path.as_mut_ptr(),
                SE_FILE_OBJECT,
                DACL_SECURITY_INFORMATION,
                null_mut(),
                null_mut(),
                new,
                null_mut(),
            )
        }
    } else {
        code
    };
    // SAFETY: both were handed over by the system to be freed with this
    // call, and neither is used after it. A null is taken and passed over.
    unsafe {
        LocalFree(new);
        LocalFree(descriptor);
    }
    if code != 0 {
        return Err(failed(code));
    }
    Ok(())
}

/// Start a program as a process in the AppContainer `sid`, with this
/// process's input and outputs and nothing else that is open in it, and no
/// console; wait for it, and give the code it ended with. `command_line`
/// is the whole line, the program's name first.
pub fn start(program: &[u16], command_line: &[u16], sid: &Sid) -> io::Result<u32> {
    let program = ended(program)?;
    let mut command_line = ended(command_line)?;
    let capabilities = SecurityCapabilities {
        sid: sid.0,
        capabilities: null_mut(),
        count: 0,
        reserved: 0,
    };
    // SAFETY: only numbers are passed; the handles are this process's own.
    let (input, output, error) = unsafe {
        (
            GetStdHandle(STD_INPUT_HANDLE),
            GetStdHandle(STD_OUTPUT_HANDLE),
            GetStdHandle(STD_ERROR_HANDLE),
        )
    };
    // The only handles the new process is to have: each once, and none
    // that is not there.
    let mut handles: Vec<Handle> = Vec::new();
    for handle in [input, output, error] {
        if !handle.is_null() && handle as isize != INVALID_HANDLE && !handles.contains(&handle) {
            handles.push(handle);
        }
    }
    // How much room a list of two attributes takes: the call fails, and says.
    let mut size: usize = 0;
    // SAFETY: with no list given the system only writes the size.
    unsafe {
        InitializeProcThreadAttributeList(null_mut(), 2, 0, &mut size);
    }
    if size == 0 {
        return Err(io::Error::last_os_error());
    }
    // Whole words, so that the room is aligned as the system wants it.
    let mut room = vec![0_usize; size.div_ceil(size_of::<usize>())];
    let list: *mut c_void = room.as_mut_ptr().cast();
    // SAFETY: `list` points to at least `size` bytes that live to the end
    // of this function.
    if unsafe { InitializeProcThreadAttributeList(list, 2, 0, &mut size) } == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: `list` was made ready above; `capabilities` and `handles`
    // live until the list is deleted, and their sizes are given.
    let updated = unsafe {
        UpdateProcThreadAttribute(
            list,
            0,
            PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES,
            (&capabilities as *const SecurityCapabilities).cast(),
            size_of::<SecurityCapabilities>(),
            null_mut(),
            null_mut(),
        ) != 0
            && (handles.is_empty()
                || UpdateProcThreadAttribute(
                    list,
                    0,
                    PROC_THREAD_ATTRIBUTE_HANDLE_LIST,
                    handles.as_ptr().cast(),
                    handles.len() * size_of::<Handle>(),
                    null_mut(),
                    null_mut(),
                ) != 0)
    };
    if !updated {
        let error = io::Error::last_os_error();
        // SAFETY: the list was made ready above and is not used again.
        unsafe { DeleteProcThreadAttributeList(list) };
        return Err(error);
    }
    let mut startup = StartupInfoEx {
        info: StartupInfo {
            cb: size_of::<StartupInfoEx>() as u32,
            reserved: null_mut(),
            desktop: null_mut(),
            title: null_mut(),
            x: 0,
            y: 0,
            x_size: 0,
            y_size: 0,
            x_chars: 0,
            y_chars: 0,
            fill: 0,
            flags: STARTF_USESTDHANDLES,
            show: 0,
            reserved2_len: 0,
            reserved2: null_mut(),
            input,
            output,
            error,
        },
        attributes: list,
    };
    let mut made = ProcessInformation {
        process: null_mut(),
        thread: null_mut(),
        process_id: 0,
        thread_id: 0,
    };
    // SAFETY: both texts end in a zero and live through the call, and the
    // line may be written to by the system, which is why it is this
    // function's own copy; `startup` is the longer structure the flag says
    // it is, and it and `made` live through the call.
    let created = unsafe {
        CreateProcessW(
            program.as_ptr(),
            command_line.as_mut_ptr(),
            null_mut(),
            null_mut(),
            i32::from(!handles.is_empty()),
            EXTENDED_STARTUPINFO_PRESENT | DETACHED_PROCESS,
            null_mut(),
            null(),
            (&mut startup as *mut StartupInfoEx).cast(),
            &mut made,
        )
    };
    let error = io::Error::last_os_error();
    // SAFETY: the list was made ready above and is not used again.
    unsafe { DeleteProcThreadAttributeList(list) };
    if created == 0 {
        return Err(error);
    }
    let mut code: u32 = 0;
    // SAFETY: both handles were just given to this process by the system
    // and are closed here, once; `code` is where the system puts a number.
    let told = unsafe {
        CloseHandle(made.thread);
        let waited = WaitForSingleObject(made.process, INFINITE);
        let told = GetExitCodeProcess(made.process, &mut code);
        CloseHandle(made.process);
        waited == WAIT_OBJECT_0 && told != 0
    };
    if !told {
        return Err(io::Error::other("how the process ended cannot be told"));
    }
    Ok(code)
}
