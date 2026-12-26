//! Self-process CPU% and resident-set-size sampling for the dashboard
//! metric grid. Hand-rolled per platform, no `sysinfo` / `procfs`
//! dependency: Windows uses kernel32/psapi FFI, Linux reads `/proc/self`.
//! Any other Unix (macOS) compiles to an inert stub that reports zero
//! until a Mach impl is added.

use crate::sync::Mutex;
use std::time::{Duration, Instant};

/// How long one reading is handed out. Every open page asks several times a
/// second: a fresh one each time would be too short to mean anything, and
/// would send every page a new state for a number that only jittered.
const SAMPLE_EVERY: Duration = Duration::from_secs(1);

/// One sampler per process, shared by every open page.
pub struct SysStat {
    // Previous (user + kernel) jiffy total and the wall time we read it.
    prev: Mutex<Option<(u64, Instant)>>,
    /// The last reading and when it was taken.
    last: Mutex<Option<(Instant, (f32, u64))>>,
}

impl SysStat {
    pub fn new() -> Self {
        Self {
            prev: Mutex::new(None),
            last: Mutex::new(None),
        }
    }

    /// Returns (cpu_percent, rss_bytes). On unsupported platforms, both
    /// are zero. Errors are swallowed - a missing metric is better than
    /// a 500 from /state.
    pub fn sample(&self) -> (f32, u64) {
        let mut last = self.last.lock();
        match *last {
            Some((at, reading)) if at.elapsed() < SAMPLE_EVERY => reading,
            _ => {
                let reading = platform::sample(self);
                *last = Some((Instant::now(), reading));
                reading
            }
        }
    }
}

#[cfg(target_os = "windows")]
mod platform {
    use super::SysStat;
    use std::time::Instant;

    #[repr(C)]
    struct Filetime {
        dw_low_date_time: u32,
        dw_high_date_time: u32,
    }

    #[repr(C)]
    struct ProcessMemoryCounters {
        cb: u32,
        page_fault_count: u32,
        peak_working_set_size: usize,
        working_set_size: usize,
        // remaining fields unused - laid out for size only so cb is correct.
        _quota_peak_paged_pool_usage: usize,
        _quota_paged_pool_usage: usize,
        _quota_peak_non_paged_pool_usage: usize,
        _quota_non_paged_pool_usage: usize,
        _pagefile_usage: usize,
        _peak_pagefile_usage: usize,
        _private_usage: usize,
        // PROCESS_MEMORY_COUNTERS_EX2, Windows 10 22H2 and newer.
        private_working_set_size: usize,
        _shared_commit_usage: usize,
    }

    /// The size of the original PROCESS_MEMORY_COUNTERS, for older Windows.
    const BASIC_COUNTERS_SIZE: usize = std::mem::offset_of!(ProcessMemoryCounters, _private_usage);

    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentProcess() -> *mut std::ffi::c_void;
        fn GetProcessTimes(
            h_process: *mut std::ffi::c_void,
            lp_creation_time: *mut Filetime,
            lp_exit_time: *mut Filetime,
            lp_kernel_time: *mut Filetime,
            lp_user_time: *mut Filetime,
        ) -> i32;
    }
    #[link(name = "psapi")]
    extern "system" {
        fn GetProcessMemoryInfo(
            process: *mut std::ffi::c_void,
            ppsmem_counters: *mut ProcessMemoryCounters,
            cb: u32,
        ) -> i32;
    }

    fn ft_to_100ns(ft: &Filetime) -> u64 {
        ((ft.dw_high_date_time as u64) << 32) | (ft.dw_low_date_time as u64)
    }

    pub fn sample(s: &SysStat) -> (f32, u64) {
        let proc = unsafe { GetCurrentProcess() };

        // CPU: user + kernel jiffies (in 100 ns units). We compute the
        // delta since last call and divide by wall-time delta to get %.
        let mut creation = Filetime {
            dw_low_date_time: 0,
            dw_high_date_time: 0,
        };
        let mut exit = Filetime {
            dw_low_date_time: 0,
            dw_high_date_time: 0,
        };
        let mut kernel = Filetime {
            dw_low_date_time: 0,
            dw_high_date_time: 0,
        };
        let mut user = Filetime {
            dw_low_date_time: 0,
            dw_high_date_time: 0,
        };
        let now = Instant::now();
        let cpu_pct =
            if unsafe { GetProcessTimes(proc, &mut creation, &mut exit, &mut kernel, &mut user) }
                != 0
            {
                let total = ft_to_100ns(&kernel).saturating_add(ft_to_100ns(&user));
                let mut prev = s.prev.lock();
                let pct = if let Some((prev_total, prev_t)) = *prev {
                    let dt_ns = now.duration_since(prev_t).as_nanos() as u64;
                    let dt_100ns = dt_ns / 100;
                    let work = total.saturating_sub(prev_total);
                    if dt_100ns == 0 {
                        0.0
                    } else {
                        (work as f64 / dt_100ns as f64) as f32 * 100.0
                    }
                } else {
                    0.0
                };
                *prev = Some((total, now));
                pct
            } else {
                0.0
            };

        // RSS: the private working set, which is what Task Manager's memory
        // column shows. The plain working set adds the pages shared with
        // Windows' own DLLs, several times the app's own use. Windows too old
        // to know the longer struct refuses it: ask again for the plain one.
        let mut pmc: ProcessMemoryCounters = unsafe { std::mem::zeroed() };
        pmc.cb = std::mem::size_of::<ProcessMemoryCounters>() as u32;
        let rss = if unsafe { GetProcessMemoryInfo(proc, &mut pmc, pmc.cb) } != 0 {
            // Some older Windows may take the longer struct and leave this empty.
            match pmc.private_working_set_size as u64 {
                0 => pmc.working_set_size as u64,
                private => private,
            }
        } else {
            pmc.cb = BASIC_COUNTERS_SIZE as u32;
            if unsafe { GetProcessMemoryInfo(proc, &mut pmc, pmc.cb) } != 0 {
                pmc.working_set_size as u64
            } else {
                0
            }
        };

        // CPU% can briefly exceed 100 on multi-core spikes; clamp display
        // to a friendlier ceiling so the UI doesn't show "732%".
        (cpu_pct.clamp(0.0, 100.0 * num_cpus_hint() as f32), rss)
    }

    fn num_cpus_hint() -> u32 {
        // std::thread::available_parallelism is the cheapest cross-version
        // path; fall back to 1 to avoid clamping to zero on weird hosts.
        std::thread::available_parallelism()
            .map(|n| n.get() as u32)
            .unwrap_or(1)
    }
}

#[cfg(target_os = "linux")]
mod platform {
    use super::SysStat;
    use std::time::Instant;

    /// (cpu_percent, rss_bytes) from `/proc/self`. Mirrors the Windows
    /// sampler's contract: CPU% is the process's user+system time consumed
    /// since the previous call over the wall-clock delta, clamped so a
    /// multi-core spike can't render as "700%". Any read/parse failure
    /// degrades to zero rather than 500-ing the /state endpoint.
    pub fn sample(s: &SysStat) -> (f32, u64) {
        let now = Instant::now();
        let cpu_pct = match read_proc_ticks() {
            Some(ticks) => {
                let mut prev = s.prev.lock();
                let pct = match *prev {
                    Some((prev_ticks, prev_t)) => {
                        let dt = now.duration_since(prev_t).as_secs_f64();
                        let work = ticks.saturating_sub(prev_ticks) as f64 / clk_tck();
                        if dt <= 0.0 {
                            0.0
                        } else {
                            (work / dt) as f32 * 100.0
                        }
                    }
                    None => 0.0,
                };
                *prev = Some((ticks, now));
                pct
            }
            None => 0.0,
        };
        let rss = read_proc_rss().unwrap_or(0);
        (cpu_pct.clamp(0.0, 100.0 * num_cpus_hint() as f32), rss)
    }

    /// Sum of utime + stime (clock ticks) from `/proc/self/stat`. The comm
    /// field (field 2) can contain spaces and parentheses, so we split after
    /// the final ')': the first token past it is `state` (field 3), which
    /// puts utime at index 11 and stime at index 12.
    fn read_proc_ticks() -> Option<u64> {
        let stat = std::fs::read_to_string("/proc/self/stat").ok()?;
        let rest = &stat[stat.rfind(')')? + 1..];
        let fields: Vec<&str> = rest.split_whitespace().collect();
        let utime: u64 = fields.get(11)?.parse().ok()?;
        let stime: u64 = fields.get(12)?.parse().ok()?;
        Some(utime.saturating_add(stime))
    }

    /// Resident set size in bytes: field 2 of `/proc/self/statm` (pages)
    /// times the page size.
    fn read_proc_rss() -> Option<u64> {
        let statm = std::fs::read_to_string("/proc/self/statm").ok()?;
        let resident_pages: u64 = statm.split_whitespace().nth(1)?.parse().ok()?;
        Some(resident_pages.saturating_mul(page_size()))
    }

    /// Ticks per second. Effectively always 100 on Linux, but read it so an
    /// exotic kernel config can't skew the percentage. Falls back to 100.
    fn clk_tck() -> f64 {
        let v = unsafe { libc::sysconf(libc::_SC_CLK_TCK) };
        if v > 0 {
            v as f64
        } else {
            100.0
        }
    }

    fn page_size() -> u64 {
        let v = unsafe { libc::sysconf(libc::_SC_PAGESIZE) };
        if v > 0 {
            v as u64
        } else {
            4096
        }
    }

    fn num_cpus_hint() -> u32 {
        std::thread::available_parallelism()
            .map(|n| n.get() as u32)
            .unwrap_or(1)
    }
}

// Any Unix that is not Linux (macOS) has no /proc; report zero until a
// native sampler is added. Windows and Linux are handled above.
#[cfg(not(any(target_os = "windows", target_os = "linux")))]
mod platform {
    use super::SysStat;
    pub fn sample(_s: &SysStat) -> (f32, u64) {
        (0.0, 0)
    }
}

// Linux-only: the /proc sampler is the only platform impl worth a self-test
// here (Windows FFI needs a live process to mean anything). Gating the whole
// module to Linux keeps the `SysStat` import from reading as unused elsewhere.
#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::SysStat;

    /// The sampler must read a real resident-set size from /proc/self/statm - a
    /// non-zero RSS is the whole point of the port (the old stub returned 0).
    /// CPU% is 0 on the first sample by design (no prior reading to diff), so
    /// we only assert RSS here.
    #[test]
    fn linux_sampler_reports_nonzero_rss() {
        let (_cpu, rss) = SysStat::new().sample();
        assert!(rss > 0, "expected a real RSS from /proc/self/statm, got 0");
    }
}
