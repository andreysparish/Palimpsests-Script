//! The system calls that limit a process, and nothing else.
//!
//! Each passes the system a number and a pointer to a structure of two
//! numbers that lives on this function's stack for the length of the
//! call. None keeps a pointer afterwards.
#![allow(unsafe_code)]

use std::ffi::c_int;
use std::io;

/// `struct rlimit` where a limit is 64 bits wide: every 64-bit Linux and macOS.
#[repr(C)]
struct Pair {
    soft: u64,
    hard: u64,
}

extern "C" {
    fn getrlimit(which: c_int, pair: *mut Pair) -> c_int;
    fn setrlimit(which: c_int, pair: *const Pair) -> c_int;
}

/// What is limited.
#[derive(Debug, Clone, Copy)]
pub enum Which {
    /// Seconds on a processor.
    Cpu,
    /// The length of a file written.
    File,
    /// The length of the image of its memory a failed process leaves.
    Core,
    /// Address space.
    Memory,
}

impl Which {
    /// The number the system knows it by.
    fn number(self) -> c_int {
        match self {
            Which::Cpu => 0,
            Which::File => 1,
            Which::Core => 4,
            // The one number of these that differs between systems.
            Which::Memory if cfg!(target_os = "linux") => 9,
            Which::Memory => 5,
        }
    }
}

/// Lower a limit of this process to `limit`, or leave it where it is if it
/// is lower already. Past `limit` the process is told; `room` more and it
/// is ended whatever it does about being told. Neither can be raised again.
pub fn lower(which: Which, limit: u64, room: u64) -> io::Result<()> {
    let mut now = Pair { soft: 0, hard: 0 };
    // SAFETY: `now` is a structure of two 64-bit numbers, as the system
    // lays `struct rlimit` out here, and lives until the call returns.
    if unsafe { getrlimit(which.number(), &mut now) } != 0 {
        return Err(io::Error::last_os_error());
    }
    let hard = limit.saturating_add(room).min(now.hard);
    let wanted = Pair {
        soft: limit.min(now.soft).min(hard),
        hard,
    };
    // SAFETY: as above; the system reads the structure and keeps nothing.
    if unsafe { setrlimit(which.number(), &wanted) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}
