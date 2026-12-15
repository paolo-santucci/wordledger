//! The memory limits of the worker: a counting allocator and, behind it, a
//! limit that the operating system enforces.
//!
//! This is the only module of the worker with `unsafe` code. Invariants:
//!
//! - The allocator hands every call to [`System`] with the caller's own
//!   pointer and layout. It adds only atomic counting, so validity, alignment,
//!   aliasing and ownership are exactly those of `System`.
//! - It never unwinds: exhaustion writes a constant to standard error and
//!   aborts. Neither step allocates.
//! - The counter is atomic, so any thread may allocate or free.
//! - The operating-system calls take pointers to live, fully initialised locals
//!   of the declared size and keep none of them.

use std::alloc::{GlobalAlloc, Layout, System};
use std::io::{self, Write};
use std::sync::atomic::{AtomicU64, Ordering};

use wl_documents::client::MEMORY_MARKER;
use wl_documents::protocol::WorkerLimits;

#[global_allocator]
static ALLOCATOR: Counting = Counting {
    used: AtomicU64::new(0),
    limit: AtomicU64::new(u64::MAX),
};

struct Counting {
    used: AtomicU64,
    limit: AtomicU64,
}

/// Bounds the heap from now on. What is already allocated counts.
pub fn set_memory_limit(bytes: u64) {
    ALLOCATOR.limit.store(bytes, Ordering::Relaxed);
}

/// Twice the largest default heap, for memory the allocator does not see.
fn backstop_bytes() -> u64 {
    WorkerLimits::default().memory_bytes.saturating_mul(2)
}

fn exhausted() -> ! {
    let _ = io::stderr().write_all(MEMORY_MARKER.as_bytes());
    std::process::abort()
}

impl Counting {
    fn reserve(&self, bytes: usize) {
        let bytes = bytes as u64;
        let used = self.used.fetch_add(bytes, Ordering::Relaxed);
        if used.saturating_add(bytes) > self.limit.load(Ordering::Relaxed) {
            exhausted();
        }
    }

    fn release(&self, bytes: usize) {
        self.used.fetch_sub(bytes as u64, Ordering::Relaxed);
    }
}

/// A refusal of the system is the limit of the operating system at work.
fn granted(pointer: *mut u8) -> *mut u8 {
    if pointer.is_null() {
        exhausted();
    }
    pointer
}

// SAFETY: every method forwards its arguments unchanged to `System`, which
// upholds the `GlobalAlloc` contract, and none of them unwinds.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        self.reserve(layout.size());
        // SAFETY: the caller's contract for `layout` is passed on.
        granted(unsafe { System.alloc(layout) })
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        self.reserve(layout.size());
        // SAFETY: the caller's contract for `layout` is passed on.
        granted(unsafe { System.alloc_zeroed(layout) })
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        // SAFETY: `pointer` came from `System` with this `layout`.
        unsafe { System.dealloc(pointer, layout) };
        self.release(layout.size());
    }

    unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        self.reserve(new_size.saturating_sub(layout.size()));
        // SAFETY: `pointer` came from `System` with this `layout`, and the
        // caller guarantees that `new_size` is valid for its alignment.
        let grown = granted(unsafe { System.realloc(pointer, layout, new_size) });
        self.release(layout.size().saturating_sub(new_size));
        grown
    }
}

/// Lowers the address-space limit; a lower inherited one stays.
#[cfg(target_os = "linux")]
pub fn install_backstop() -> io::Result<()> {
    // Address space counts every reserved malloc arena, and glibc reserves them
    // by the core count: unbounded, many cores would fail a modest document.
    // SAFETY: `mallopt` takes two integers, and no other thread exists yet.
    #[cfg(target_env = "gnu")]
    if unsafe { libc::mallopt(libc::M_ARENA_MAX, 2) } == 0 {
        return Err(io::Error::other("could not bound the malloc arenas"));
    }
    let mut limit = libc::rlimit {
        rlim_cur: 0,
        rlim_max: 0,
    };
    // SAFETY: `limit` is a live, writable `rlimit`.
    if unsafe { libc::getrlimit(libc::RLIMIT_AS, &mut limit) } != 0 {
        return Err(io::Error::last_os_error());
    }
    // `RLIM_INFINITY` is the largest value, so `min` also replaces it.
    limit.rlim_cur = limit.rlim_cur.min(backstop_bytes());
    // SAFETY: `limit` is initialised and only read.
    if unsafe { libc::setrlimit(libc::RLIMIT_AS, &limit) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// Puts the process in a job that bounds its committed memory. Jobs nest, so
/// this also works inside another job (Windows 8 or later).
#[cfg(windows)]
pub fn install_backstop() -> io::Result<()> {
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_PROCESS_MEMORY,
        JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
        SetInformationJobObject,
    };
    use windows_sys::Win32::System::Threading::GetCurrentProcess;

    let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_PROCESS_MEMORY;
    limits.ProcessMemoryLimit = usize::try_from(backstop_bytes()).unwrap_or(usize::MAX);
    let size = size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32;
    // SAFETY: no security attributes and no name are both allowed. The handle
    // is checked, and left open for the life of the process.
    let job = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
    if job.is_null() {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: `job` is valid and `limits` is a live structure of `size` bytes of
    // the class named.
    let set = unsafe {
        SetInformationJobObject(
            job,
            JobObjectExtendedLimitInformation,
            (&raw const limits).cast(),
            size,
        )
    };
    // SAFETY: `job` is valid; the pseudo handle always names this process.
    if set == 0 || unsafe { AssignProcessToJobObject(job, GetCurrentProcess()) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// No backstop on other systems; the counting allocator still applies.
#[cfg(not(any(target_os = "linux", windows)))]
pub fn install_backstop() -> io::Result<()> {
    Ok(())
}
