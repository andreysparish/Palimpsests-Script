//! The calls into Windows that limit a process, and nothing else.
//!
//! A job is the system's own thing for it: processes are put in one, and
//! what the job is limited to holds for all of them together, and for
//! every process they start. Each call here passes the system numbers, or
//! a structure laid out as the system's own headers lay it out, living in
//! this function for the length of the call. The one thing the system
//! hands back, a handle, is closed here.
#![allow(unsafe_code)]
// The names are the system's own; the fields are read by the system.
#![allow(non_snake_case, dead_code)]

use std::ffi::c_void;
use std::io;
use std::mem::size_of;
use std::ptr::null;

type Handle = *mut c_void;

/// `JOBOBJECT_BASIC_LIMIT_INFORMATION`.
#[repr(C)]
struct BasicLimits {
    per_process_user_time: i64,
    per_job_user_time: i64,
    flags: u32,
    minimum_working_set: usize,
    maximum_working_set: usize,
    active_processes: u32,
    affinity: usize,
    priority_class: u32,
    scheduling_class: u32,
}

/// `IO_COUNTERS`.
#[repr(C)]
struct IoCounters {
    counts: [u64; 6],
}

/// `JOBOBJECT_EXTENDED_LIMIT_INFORMATION`.
#[repr(C)]
struct ExtendedLimits {
    basic: BasicLimits,
    io: IoCounters,
    process_memory: usize,
    job_memory: usize,
    peak_process_memory: usize,
    peak_job_memory: usize,
}

/// The time on a processor of all the job's processes together is limited.
const LIMIT_JOB_TIME: u32 = 0x0000_0004;
/// The memory of all the job's processes together is limited.
const LIMIT_JOB_MEMORY: u32 = 0x0000_0200;
/// A process of the job that fails is ended, with nothing shown.
const DIE_ON_UNHANDLED_EXCEPTION: u32 = 0x0000_0400;
/// `JobObjectExtendedLimitInformation`.
const EXTENDED_LIMIT_INFORMATION: i32 = 9;

#[link(name = "kernel32")]
extern "system" {
    fn CreateJobObjectW(attributes: *const c_void, name: *const u16) -> Handle;
    fn SetInformationJobObject(
        job: Handle,
        class: i32,
        information: *const c_void,
        length: u32,
    ) -> i32;
    fn AssignProcessToJobObject(job: Handle, process: Handle) -> i32;
    fn GetCurrentProcess() -> Handle;
    fn CloseHandle(handle: Handle) -> i32;
}

/// Put this process in a job of its own, limited to so many bytes of
/// memory and so many seconds on a processor, for it and all it starts
/// together. The job has no name and no handle to it is kept: nothing
/// can change its limits afterwards, and a process leaves it only by ending.
pub fn hold(memory: Option<u64>, seconds: Option<u64>) -> io::Result<()> {
    // Not held to less than was asked, where the system counts less than that.
    let memory = memory
        .map(usize::try_from)
        .transpose()
        .map_err(|_| io::Error::other("more memory than this system counts"))?;
    // SAFETY: no attributes and no name: two null pointers the system takes as that.
    let job = unsafe { CreateJobObjectW(null(), null()) };
    if job.is_null() {
        return Err(io::Error::last_os_error());
    }
    let mut limits = ExtendedLimits {
        basic: BasicLimits {
            per_process_user_time: 0,
            per_job_user_time: 0,
            flags: DIE_ON_UNHANDLED_EXCEPTION,
            minimum_working_set: 0,
            maximum_working_set: 0,
            active_processes: 0,
            affinity: 0,
            priority_class: 0,
            scheduling_class: 0,
        },
        io: IoCounters { counts: [0; 6] },
        process_memory: 0,
        job_memory: 0,
        peak_process_memory: 0,
        peak_job_memory: 0,
    };
    if let Some(memory) = memory {
        limits.basic.flags |= LIMIT_JOB_MEMORY;
        limits.job_memory = memory;
    }
    if let Some(seconds) = seconds {
        limits.basic.flags |= LIMIT_JOB_TIME;
        // Counted by the system in tenths of a millionth of a second.
        let ticks = seconds.saturating_mul(10_000_000);
        limits.basic.per_job_user_time = i64::try_from(ticks).unwrap_or(i64::MAX);
    }
    // SAFETY: `limits` is laid out as the system's header has it, lives until
    // the call returns, and its length is given; the system reads it and keeps nothing.
    let set = unsafe {
        SetInformationJobObject(
            job,
            EXTENDED_LIMIT_INFORMATION,
            (&raw const limits).cast(),
            size_of::<ExtendedLimits>() as u32,
        )
    };
    // SAFETY: the job's handle is this function's own, and what
    // `GetCurrentProcess` gives stands for this process and needs no closing.
    let held = set != 0 && unsafe { AssignProcessToJobObject(job, GetCurrentProcess()) } != 0;
    let failed = (!held).then(io::Error::last_os_error);
    // SAFETY: the handle is this function's own, and is not used again. The
    // job lives on for as long as a process is in it.
    unsafe { CloseHandle(job) };
    match failed {
        Some(error) => Err(error),
        None => Ok(()),
    }
}
