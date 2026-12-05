//! Phase 4 Lane A (task-2a) offline load child: `arc-load-fixture
//! <rss_bytes> <cpu_millis> [<ready_file> <release_file> [<holders>]]`
//! keeps `rss_bytes` of memory resident, burns CPU until its own user+system
//! CPU time reaches `cpu_millis`, then (with the two optional paths) creates
//! `ready_file` and holds until `release_file` exists, prints `done` and
//! exits 0.
//!
//! The memory is filled with pseudo-random 64 KiB blocks, so the compressor
//! cannot shrink it, and re-read while holding, so it stays resident.
//! `holders` forked processes share those pages copy-on-write and read them
//! too: the job's process tree then has `(holders + 1) * rss_bytes` of
//! summed resident memory (what the Meter's tree RSS measures) for one copy
//! of physical memory. No network and no environment input; the only files
//! are the two paths the test names (an empty path counts as absent). An
//! orphaned holder (its fixture directory removed, or 120 s unreleased)
//! exits 4 instead of holding forever.
use std::{
    hint::black_box,
    path::Path,
    time::{Duration, Instant},
};

const BLOCK: usize = 64 * 1024;
const PAGE: usize = 16 * 1024;

fn cpu_millis() -> u64 {
    // SAFETY: getrusage writes one rusage for this process.
    let mut usage: libc::rusage = unsafe { std::mem::zeroed() };
    if unsafe { libc::getrusage(libc::RUSAGE_SELF, &mut usage) } != 0 {
        return u64::MAX;
    }
    let ms = |t: libc::timeval| t.tv_sec as u64 * 1000 + t.tv_usec as u64 / 1000;
    ms(usage.ru_utime) + ms(usage.ru_stime)
}

/// One block of xorshift output; copied over the whole allocation.
fn random_block() -> Vec<u8> {
    let mut state = 0x9E37_79B9_7F4A_7C15_u64;
    let mut block = Vec::with_capacity(BLOCK);
    while block.len() < BLOCK {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        block.extend_from_slice(&state.to_le_bytes());
    }
    block
}

/// Read one byte of every page, so each page is resident in this process.
fn touch(memory: &[u8]) -> u64 {
    memory.iter().step_by(PAGE).fold(0u64, |sum, byte| {
        sum.wrapping_add(u64::from(black_box(*byte)))
    })
}

/// Hold until `release` exists, keeping `memory` resident. `false` when
/// orphaned: the fixture directory is gone or 120 s passed.
fn hold(memory: &[u8], release: &Path) -> bool {
    let deadline = Instant::now() + Duration::from_secs(120);
    let fixture = release.parent().unwrap_or(release);
    while !release.exists() {
        if !fixture.exists() || Instant::now() >= deadline {
            return false;
        }
        black_box(touch(memory));
        std::thread::sleep(Duration::from_millis(20));
    }
    true
}

/// Fork `holders` processes that touch and hold `memory`; returns once each
/// has its pages resident.
fn fork_holders(memory: &[u8], release: &Path, holders: usize) -> Result<Vec<libc::pid_t>, ()> {
    let mut fds = [0; 2];
    // SAFETY: pipe writes two descriptors into `fds`.
    if unsafe { libc::pipe(fds.as_mut_ptr()) } != 0 {
        return Err(());
    }
    let mut pids = Vec::with_capacity(holders);
    for _ in 0..holders {
        // SAFETY: this process is single-threaded; the child only reads
        // memory, polls a path and calls _exit.
        match unsafe { libc::fork() } {
            -1 => return Err(()),
            0 => {
                black_box(touch(memory));
                // SAFETY: one byte from a valid buffer to the pipe.
                unsafe { libc::write(fds[1], b"x".as_ptr().cast(), 1) };
                let code = if hold(memory, release) { 0 } else { 4 };
                // SAFETY: leave the forked child without running destructors.
                unsafe { libc::_exit(code) }
            }
            pid => pids.push(pid),
        }
    }
    // SAFETY: closing this process's write end; reading the readiness bytes.
    unsafe { libc::close(fds[1]) };
    let mut byte = 0u8;
    for _ in 0..holders {
        if unsafe { libc::read(fds[0], (&mut byte as *mut u8).cast(), 1) } != 1 {
            return Err(());
        }
    }
    unsafe { libc::close(fds[0]) };
    Ok(pids)
}

fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (Some(rss), Some(cpu)) = (
        args.first().and_then(|a| a.parse::<usize>().ok()),
        args.get(1).and_then(|a| a.parse::<u64>().ok()),
    ) else {
        eprintln!(
            "usage: arc-load-fixture <rss_bytes> <cpu_millis> [<ready_file> <release_file> [<holders>]]"
        );
        return std::process::ExitCode::from(2);
    };
    let path = |index: usize| args.get(index).filter(|p| !p.is_empty()).map(Path::new);
    let (ready, release) = (path(2), path(3));
    let holders = args
        .get(4)
        .and_then(|a| a.parse::<usize>().ok())
        .unwrap_or(0);
    let block = random_block();
    let mut memory = vec![0u8; rss];
    for chunk in memory.chunks_mut(BLOCK) {
        chunk.copy_from_slice(&block[..chunk.len()]);
    }
    let mut x = 0u64;
    while cpu_millis() < cpu {
        x = black_box(x.wrapping_mul(6364136223846793005).wrapping_add(1));
    }
    if let (Some(ready), Some(release)) = (ready, release) {
        let Ok(pids) = fork_holders(&memory, release, holders) else {
            return std::process::ExitCode::from(5);
        };
        if std::fs::write(ready, b"ready").is_err() {
            return std::process::ExitCode::from(3);
        }
        let released = hold(&memory, release);
        let mut clean = released;
        for pid in pids {
            let mut status = 0;
            // SAFETY: reaping this process's own forked holder.
            let reaped = unsafe { libc::waitpid(pid, &mut status, 0) } == pid;
            clean &= reaped && libc::WIFEXITED(status) && libc::WEXITSTATUS(status) == 0;
        }
        if !clean {
            return std::process::ExitCode::from(4);
        }
    }
    black_box(&memory);
    println!("done");
    std::process::ExitCode::SUCCESS
}
