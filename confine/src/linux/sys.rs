//! The system calls, and nothing else. Every `unsafe` of the project is in
//! this file.
//!
//! Each call here passes the kernel plain numbers, or a pointer to a
//! structure that lives on this function's stack for the length of the
//! call and is laid out as the kernel's own headers lay it out. None keeps
//! a pointer afterwards, and none is given memory to write to.
#![allow(unsafe_code)]

use std::ffi::{c_int, c_long, c_ulong};
use std::fs::File;
use std::io;
use std::os::fd::FromRawFd;

extern "C" {
    fn syscall(number: c_long, ...) -> c_long;
    fn prctl(option: c_int, ...) -> c_int;
}

pub const O_PATH: i32 = 0o10_000_000;
pub const O_CLOEXEC: i32 = 0o2_000_000;

// The same numbers on every machine Linux runs on.
const LANDLOCK_CREATE_RULESET: c_long = 444;
const LANDLOCK_ADD_RULE: c_long = 445;
const LANDLOCK_RESTRICT_SELF: c_long = 446;
const LANDLOCK_CREATE_RULESET_VERSION: c_ulong = 1;
const LANDLOCK_RULE_PATH_BENEATH: c_int = 1;
const NET_BIND_TCP: u64 = 1 << 0;
const NET_CONNECT_TCP: u64 = 1 << 1;
const SCOPE_ABSTRACT_UNIX_SOCKET: u64 = 1 << 0;
const SCOPE_SIGNAL: u64 = 1 << 1;

const PR_SET_NO_NEW_PRIVS: c_int = 38;
const PR_SET_SECCOMP: c_int = 22;
const SECCOMP_MODE_FILTER: c_ulong = 2;

/// `struct landlock_ruleset_attr`, as of version 6 of the interface. An
/// older kernel is given only as much of it as it knows.
#[repr(C)]
struct RulesetAttr {
    handled_access_fs: u64,
    handled_access_net: u64,
    scoped: u64,
}

/// `struct landlock_path_beneath_attr`.
#[repr(C, packed)]
struct PathBeneathAttr {
    allowed_access: u64,
    parent_fd: i32,
}

fn checked(result: c_long) -> io::Result<c_long> {
    if result < 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(result)
    }
}

/// The version of the Landlock interface this kernel has; 0 for none.
pub fn landlock_version() -> u32 {
    // SAFETY: no pointer is passed; the kernel answers with a number.
    let version = unsafe {
        syscall(
            LANDLOCK_CREATE_RULESET,
            std::ptr::null::<RulesetAttr>(),
            0_usize,
            LANDLOCK_CREATE_RULESET_VERSION,
        )
    };
    u32::try_from(version).unwrap_or(0)
}

/// A set of rules that refuses, of what this version handles, everything
/// about files, all of TCP, and signals and abstract sockets to the outside.
pub fn landlock_ruleset(files: u64, version: u32) -> io::Result<File> {
    let attr = RulesetAttr {
        handled_access_fs: files,
        handled_access_net: if version >= 4 {
            NET_BIND_TCP | NET_CONNECT_TCP
        } else {
            0
        },
        scoped: if version >= 6 {
            SCOPE_ABSTRACT_UNIX_SOCKET | SCOPE_SIGNAL
        } else {
            0
        },
    };
    // A kernel is told only of the fields its version has.
    let size: usize = match version {
        0..=3 => 8,
        4..=5 => 16,
        _ => 24,
    };
    // SAFETY: `attr` lives until the call returns, and `size` is no more
    // than its size; the kernel only reads it.
    let fd = checked(unsafe {
        syscall(
            LANDLOCK_CREATE_RULESET,
            &attr as *const RulesetAttr,
            size,
            0 as c_ulong,
        )
    })?;
    let fd = c_int::try_from(fd).map_err(|_| io::Error::other("not a descriptor"))?;
    // SAFETY: the kernel has just given this descriptor to this process,
    // and nothing else owns it.
    Ok(unsafe { File::from_raw_fd(fd) })
}

/// Allow these rights under the place `parent_fd` is open on.
pub fn landlock_allow_path(ruleset: c_int, rights: u64, parent_fd: c_int) -> io::Result<()> {
    let attr = PathBeneathAttr {
        allowed_access: rights,
        parent_fd,
    };
    // SAFETY: `attr` lives until the call returns; the kernel only reads it.
    checked(unsafe {
        syscall(
            LANDLOCK_ADD_RULE,
            ruleset,
            LANDLOCK_RULE_PATH_BENEATH,
            &attr as *const PathBeneathAttr,
            0 as c_ulong,
        )
    })
    .map(|_| ())
}

/// Put the rules on this process, for good.
pub fn landlock_restrict(ruleset: c_int) -> io::Result<()> {
    // SAFETY: only numbers are passed.
    checked(unsafe { syscall(LANDLOCK_RESTRICT_SELF, ruleset, 0 as c_ulong) }).map(|_| ())
}

/// From here on no program this process runs gains privileges by being run.
pub fn no_new_privileges() -> io::Result<()> {
    // SAFETY: only numbers are passed.
    let done = unsafe {
        prctl(
            PR_SET_NO_NEW_PRIVS,
            1 as c_ulong,
            0 as c_ulong,
            0 as c_ulong,
            0 as c_ulong,
        )
    };
    checked(c_long::from(done)).map(|_| ())
}

/// One instruction of a filter: `struct sock_filter`.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Instruction {
    pub code: u16,
    pub jt: u8,
    pub jf: u8,
    pub k: u32,
}

/// `struct sock_fprog`.
#[repr(C)]
struct Program {
    len: u16,
    filter: *const Instruction,
}

pub const LOAD: u16 = 0x20; // BPF_LD | BPF_W | BPF_ABS
pub const AND: u16 = 0x54; // BPF_ALU | BPF_AND | BPF_K
pub const JUMP_IF_EQUAL: u16 = 0x15; // BPF_JMP | BPF_JEQ | BPF_K
pub const JUMP_IF_AT_LEAST: u16 = 0x35; // BPF_JMP | BPF_JGE | BPF_K
pub const RETURN: u16 = 0x06; // BPF_RET | BPF_K
pub const KILL_PROCESS: u32 = 0x8000_0000;
pub const REFUSE: u32 = 0x0005_0000 | 1; // SECCOMP_RET_ERRNO, with EPERM
/// As if the kernel did not have the call: SECCOMP_RET_ERRNO, with ENOSYS.
pub const NOT_THERE: u32 = 0x0005_0000 | 38;
pub const ALLOW: u32 = 0x7fff_0000;
// Where things are in `struct seccomp_data`. These machines are
// little-endian: the lower half of an argument comes first.
pub const NUMBER: u32 = 0;
pub const MACHINE: u32 = 4;
/// Where the lower half of an argument is; its upper half is four further.
pub const fn argument(which: u32) -> u32 {
    16 + 8 * which
}
/// The kind of a socket is the low four bits of its type; flags lie above.
pub const KIND: u32 = 0xf;
pub const SOCK_STREAM: u32 = 1;
pub const SOCK_SEQPACKET: u32 = 5;
/// The flags of `clone` that give the new process a world of its own:
/// CLONE_NEWNS, NEWCGROUP, NEWUTS, NEWIPC, NEWUSER, NEWPID, NEWNET.
pub const NEW_WORLDS: u32 = 0x7e02_0000;

/// What this filter is written for: the machine and the numbers of its calls.
pub struct Machine {
    pub audit: u32,
    /// Numbers from here up are another set of calls (x32 on x86-64).
    pub other_calls_from: Option<u32>,
    pub socket: u32,
    pub socketpair: u32,
    pub clone: u32,
    pub clone3: u32,
    /// Calls refused outright.
    pub refused: &'static [(&'static str, u32)],
    /// Calls refused unless the argument named is nothing: the argument is
    /// another process (nothing stands for the caller itself), or a path
    /// (nothing stands for a file already open). Where nothing can also
    /// stand for a whole group or user, another argument says which is
    /// meant, and must be the value that means one process: those are the
    /// last two numbers, which argument and what it must be.
    pub only_on_itself: &'static [OnItself],
}

/// A call, its number, the argument that must be nothing, and, for some, an
/// argument that must be a given value besides.
pub type OnItself = (&'static str, u32, u32, Option<(u32, u32)>);
/// `PRIO_PROCESS`: the priority asked about is one process's.
const ONE_PROCESS: Option<(u32, u32)> = Some((0, 0));
/// `IOPRIO_WHO_PROCESS`.
const ONE_PROCESS_IO: Option<(u32, u32)> = Some((0, 1));

/// Calls that have one number on every machine: all of those added since
/// the numbers were made the same everywhere.
const EVERYWHERE: [(&str, u32); 15] = [
    ("io_uring_setup", 425),
    // Another way to change what the file system looks like.
    ("open_tree", 428),
    ("move_mount", 429),
    ("fsopen", 430),
    ("fsconfig", 431),
    ("fsmount", 432),
    ("fspick", 433),
    ("mount_setattr", 442),
    ("open_tree_attr", 467),
    // Other processes, by other means than signals.
    ("process_madvise", 440),
    ("process_mrelease", 448),
    // What is recorded about a file, by name.
    ("fchmodat2", 452),
    ("setxattrat", 463),
    ("removexattrat", 466),
    ("file_setattr", 469),
];

const fn joined<const N: usize, const M: usize>(
    own: [(&'static str, u32); N],
) -> [(&'static str, u32); M] {
    assert!(M == N + EVERYWHERE.len());
    let mut all = [("", 0); M];
    let mut at = 0;
    while at < N {
        all[at] = own[at];
        at += 1;
    }
    while at < M {
        all[at] = EVERYWHERE[at - N];
        at += 1;
    }
    all
}

const X86_64_REFUSED: [(&str, u32); 67] = joined([
    ("ptrace", 101),
    ("process_vm_readv", 310),
    ("process_vm_writev", 311),
    ("migrate_pages", 256),
    ("mount", 165),
    ("umount2", 166),
    ("pivot_root", 155),
    ("chroot", 161),
    ("unshare", 272),
    ("setns", 308),
    ("bpf", 321),
    ("perf_event_open", 298),
    ("kexec_load", 246),
    ("kexec_file_load", 320),
    ("init_module", 175),
    ("finit_module", 313),
    ("delete_module", 176),
    ("reboot", 169),
    ("swapon", 167),
    ("swapoff", 168),
    ("keyctl", 250),
    ("add_key", 248),
    ("request_key", 249),
    ("userfaultfd", 323),
    ("open_by_handle_at", 304),
    // What is recorded about a file, by name: the rules about files do not
    // cover it. A file that is open can still be changed through its
    // descriptor.
    ("chmod", 90),
    ("fchmodat", 268),
    ("chown", 92),
    ("lchown", 94),
    ("fchownat", 260),
    ("setxattr", 188),
    ("lsetxattr", 189),
    ("removexattr", 197),
    ("lremovexattr", 198),
    ("utime", 132),
    ("utimes", 235),
    ("futimesat", 261),
    // Memory and queues shared by name with any process of the same user.
    ("shmget", 29),
    ("msgget", 68),
    ("semget", 64),
    ("mq_open", 240),
    // And by number: what is there can be found without its name.
    ("shmat", 30),
    ("shmctl", 31),
    ("semop", 65),
    ("semctl", 66),
    ("semtimedop", 220),
    ("msgsnd", 69),
    ("msgrcv", 70),
    ("msgctl", 71),
    ("mq_unlink", 241),
    // A session or a group of its own is where what stops a group does not reach.
    ("setsid", 112),
    ("setpgid", 109),
]);

pub const X86_64: Machine = Machine {
    audit: 0xc000_003e,
    other_calls_from: Some(0x4000_0000),
    socket: 41,
    socketpair: 53,
    clone: 56,
    clone3: 435,
    refused: &X86_64_REFUSED,
    only_on_itself: &[
        ("prlimit64", 302, 0, None),
        ("setpriority", 141, 1, ONE_PROCESS),
        ("sched_setscheduler", 144, 0, None),
        ("sched_setparam", 142, 0, None),
        ("sched_setattr", 314, 0, None),
        ("sched_setaffinity", 203, 0, None),
        ("ioprio_set", 251, 1, ONE_PROCESS_IO),
        ("move_pages", 279, 0, None),
        ("utimensat", 280, 1, None),
    ],
};

const AARCH64_REFUSED: [(&str, u32); 61] = joined([
    ("ptrace", 117),
    ("process_vm_readv", 270),
    ("process_vm_writev", 271),
    ("migrate_pages", 238),
    ("mount", 40),
    ("umount2", 39),
    ("pivot_root", 41),
    ("chroot", 51),
    ("unshare", 97),
    ("setns", 268),
    ("bpf", 280),
    ("perf_event_open", 241),
    ("kexec_load", 104),
    ("kexec_file_load", 294),
    ("init_module", 105),
    ("finit_module", 273),
    ("delete_module", 106),
    ("reboot", 142),
    ("swapon", 224),
    ("swapoff", 225),
    ("keyctl", 219),
    ("add_key", 217),
    ("request_key", 218),
    ("userfaultfd", 282),
    ("open_by_handle_at", 265),
    ("fchmodat", 53),
    ("fchownat", 54),
    ("setxattr", 5),
    ("lsetxattr", 6),
    ("removexattr", 14),
    ("lremovexattr", 15),
    ("shmget", 194),
    ("msgget", 186),
    ("semget", 190),
    ("mq_open", 180),
    ("shmat", 196),
    ("shmctl", 195),
    ("semop", 193),
    ("semctl", 191),
    ("semtimedop", 192),
    ("msgsnd", 189),
    ("msgrcv", 188),
    ("msgctl", 187),
    ("mq_unlink", 181),
    ("setsid", 157),
    ("setpgid", 154),
]);

pub const AARCH64: Machine = Machine {
    audit: 0xc000_00b7,
    other_calls_from: None,
    socket: 198,
    socketpair: 199,
    clone: 220,
    clone3: 435,
    refused: &AARCH64_REFUSED,
    only_on_itself: &[
        ("prlimit64", 261, 0, None),
        ("setpriority", 140, 1, ONE_PROCESS),
        ("sched_setscheduler", 119, 0, None),
        ("sched_setparam", 118, 0, None),
        ("sched_setattr", 274, 0, None),
        ("sched_setaffinity", 122, 0, None),
        ("ioprio_set", 30, 1, ONE_PROCESS_IO),
        ("move_pages", 239, 0, None),
        ("utimensat", 88, 1, None),
    ],
};

/// The machine this was built for, if the filter is written for it.
pub fn machine_here() -> Option<&'static Machine> {
    if cfg!(target_arch = "x86_64") {
        Some(&X86_64)
    } else if cfg!(target_arch = "aarch64") {
        Some(&AARCH64)
    } else {
        None
    }
}

/// The filter for a machine.
///
/// It reads: a call made for another machine ends the process; `socket` is
/// refused; `socketpair` is refused unless it asks for a pair that is a
/// stream or a sequence of packets; `clone` is refused if it asks for a
/// world of its own, and `clone3`, whose flags cannot be read here, is
/// answered as a call this kernel does not have, so that a program falls
/// back to `clone`; a call that reaches another process, or a file by its
/// name, is refused unless it is made on the caller itself, or on a file
/// that is open; each call of the list is refused; everything else goes
/// through.
///
/// Why no socket at all: a local socket can be connected to any socket that
/// has a name on the file system and that the user may write to, and the
/// Landlock rules do not stand in the way of that. A pair is two ends
/// already joined; of the kinds let through neither end can be joined to
/// anything else, where an end of a pair of datagram sockets can be sent
/// from to any name.
///
/// Through every part that does not end the matter, the number of the call
/// is what is held when the next part begins.
pub fn filter_for(machine: &Machine) -> Vec<Instruction> {
    let step = |code, jt, jf, k| Instruction { code, jt, jf, k };
    let mut filter = vec![
        step(LOAD, 0, 0, MACHINE),
        step(JUMP_IF_EQUAL, 1, 0, machine.audit),
        step(RETURN, 0, 0, KILL_PROCESS),
        step(LOAD, 0, 0, NUMBER),
    ];
    if let Some(from) = machine.other_calls_from {
        filter.push(step(JUMP_IF_AT_LEAST, 0, 1, from));
        filter.push(step(RETURN, 0, 0, KILL_PROCESS));
    }
    filter.push(step(JUMP_IF_EQUAL, 0, 1, machine.socket));
    filter.push(step(RETURN, 0, 0, REFUSE));
    // Not `socketpair`: six steps ahead.
    filter.push(step(JUMP_IF_EQUAL, 0, 6, machine.socketpair));
    filter.push(step(LOAD, 0, 0, argument(1)));
    filter.push(step(AND, 0, 0, KIND));
    filter.push(step(JUMP_IF_EQUAL, 2, 0, SOCK_STREAM));
    filter.push(step(JUMP_IF_EQUAL, 1, 0, SOCK_SEQPACKET));
    filter.push(step(RETURN, 0, 0, REFUSE));
    filter.push(step(RETURN, 0, 0, ALLOW));
    filter.push(step(JUMP_IF_EQUAL, 0, 1, machine.clone3));
    filter.push(step(RETURN, 0, 0, NOT_THERE));
    // Not `clone`: five steps ahead. Its flags are its first argument.
    filter.push(step(JUMP_IF_EQUAL, 0, 5, machine.clone));
    filter.push(step(LOAD, 0, 0, argument(0)));
    filter.push(step(AND, 0, 0, NEW_WORLDS));
    filter.push(step(JUMP_IF_EQUAL, 1, 0, 0));
    filter.push(step(RETURN, 0, 0, REFUSE));
    filter.push(step(RETURN, 0, 0, ALLOW));
    for &(_, number, which, must) in machine.only_on_itself {
        // How far ahead the refusal is from the step after each check: the
        // checks still to come, and the step that lets the call through.
        let more: u8 = if must.is_some() { 2 } else { 0 };
        // Not this call: past all of it. Both halves of the argument must
        // be nothing.
        filter.push(step(JUMP_IF_EQUAL, 0, 6 + more, number));
        filter.push(step(LOAD, 0, 0, argument(which)));
        filter.push(step(JUMP_IF_EQUAL, 0, 3 + more, 0));
        filter.push(step(LOAD, 0, 0, argument(which) + 4));
        filter.push(step(JUMP_IF_EQUAL, 0, 1 + more, 0));
        if let Some((other, value)) = must {
            // And it is one process that is meant by nothing, not a group
            // or everything of a user.
            filter.push(step(LOAD, 0, 0, argument(other)));
            filter.push(step(JUMP_IF_EQUAL, 0, 1, value));
        }
        filter.push(step(RETURN, 0, 0, ALLOW));
        filter.push(step(RETURN, 0, 0, REFUSE));
    }
    for &(_, number) in machine.refused {
        filter.push(step(JUMP_IF_EQUAL, 0, 1, number));
        filter.push(step(RETURN, 0, 0, REFUSE));
    }
    filter.push(step(RETURN, 0, 0, ALLOW));
    filter
}

/// Put the filter on this process, for good.
pub fn seccomp() -> io::Result<()> {
    let machine = machine_here().ok_or_else(|| io::Error::other("not written for this machine"))?;
    let filter = filter_for(machine);
    let program = Program {
        len: u16::try_from(filter.len()).map_err(|_| io::Error::other("too long"))?,
        filter: filter.as_ptr(),
    };
    // SAFETY: `program` and the instructions it points to live until the
    // call returns; the kernel copies them and keeps no pointer.
    let done = unsafe {
        prctl(
            PR_SET_SECCOMP,
            SECCOMP_MODE_FILTER,
            &program as *const Program,
        )
    };
    checked(c_long::from(done)).map(|_| ())
}
