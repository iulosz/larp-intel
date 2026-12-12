//! Opt-in accounting alongside the existing once-a-minute memory line.
use std::collections::BTreeMap;
use std::sync::{LazyLock, Mutex};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEM_PRIVATE, MEMORY_BASIC_INFORMATION, VirtualQuery};

const POOL_COUNT: usize = crate::hostmem::POOLS.len();
const MAX_REGIONS: usize = 64;
const MAX_QUERIES: usize = 16_384;
static ENABLED: LazyLock<bool> = LazyLock::new(|| std::env::var_os("LARP_COMMIT_DIAG").is_some_and(|v| v == "1"));
// Counts and bytes entering/leaving the existing host memory account.
static TRAFFIC: [[[AtomicU64; 4]; 2]; POOL_COUNT] =
    [const { [const { [const { AtomicU64::new(0) }; 4] }; 2] }; POOL_COUNT];
type Previous = BTreeMap<(usize, usize), u64>;
static PREVIOUS: Mutex<Option<Previous>> = Mutex::new(None);

pub(crate) fn account(pool: usize, place: usize, bytes: u64, returned: bool) {
    if !*ENABLED {
        return;
    }
    let i = usize::from(returned) * 2;
    TRAFFIC[pool][place][i].fetch_add(1, Relaxed);
    TRAFFIC[pool][place][i + 1].fetch_add(bytes, Relaxed);
}

/// Windows reports adjacent ranges with the same page state as one query.
/// Never credit a failed scan or a non-advancing result as a complete sample.
fn scan(
    base: usize,
    len: usize,
    budget: &mut usize,
    mut query: impl FnMut(usize) -> Option<(usize, bool)>,
) -> Option<u64> {
    let end = base.checked_add(len)?;
    let mut at = base;
    let mut bytes = 0;
    while at < end {
        *budget = budget.checked_sub(1)?;
        let (next, committed) = query(at)?;
        let next = next.min(end);
        if next <= at {
            return None;
        }
        if committed {
            bytes += (next - at) as u64;
        }
        at = next;
    }
    Some(bytes)
}

/// Cumulative 100 ns ticks; system total includes idle.
#[derive(Clone, Copy)]
struct Cpu {
    process: u64,
    total: u64,
    idle: u64,
}

impl Cpu {
    fn rates(self, before: Self) -> Option<(f64, f64)> {
        let total = self.total.checked_sub(before.total)?;
        let active = total.checked_sub(self.idle.checked_sub(before.idle)?)?;
        let process = self.process.checked_sub(before.process)?;
        if total == 0 || process > total {
            return None;
        }
        Some((100.0 * process as f64 / total as f64, 100.0 * active as f64 / total as f64))
    }
}

fn cpu_ticks() -> Option<Cpu> {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::Threading::{
        GetActiveProcessorGroupCount, GetCurrentProcess, GetProcessTimes, GetSystemTimes,
    };
    fn ticks(t: FILETIME) -> u64 {
        (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime)
    }
    let [mut idle, mut kernel, mut user, mut created, mut exited, mut process_kernel, mut process_user] =
        [FILETIME::default(); 7];
    // SAFETY: output pointers are valid and refer to distinct local values.
    // On multi-group machines GetSystemTimes may only see the caller's group,
    // while the process time covers every group. Do not compare those.
    unsafe {
        if GetActiveProcessorGroupCount() != 1
            || GetSystemTimes(&mut idle, &mut kernel, &mut user) == 0
            || GetProcessTimes(GetCurrentProcess(), &mut created, &mut exited, &mut process_kernel, &mut process_user) == 0
        {
            return None;
        }
    }
    Some(Cpu {
        process: ticks(process_kernel).checked_add(ticks(process_user))?,
        total: ticks(kernel).checked_add(ticks(user))?,
        idle: ticks(idle),
    })
}

fn system_pressure() {
    static PREVIOUS_CPU: Mutex<Option<Cpu>> = Mutex::new(None);
    let now = cpu_ticks();
    let previous = std::mem::replace(
        &mut *PREVIOUS_CPU.lock().unwrap_or_else(|e| e.into_inner()), now
    );
    let rates = now.zip(previous).and_then(|(now, before)| now.rates(before));
    let available_ram_bytes = crate::host::available_physical_ram();
    tracing::info!(
        process_cpu_pct = ?rates.map(|r| r.0),
        system_cpu_pct = ?rates.map(|r| r.1),
        ?available_ram_bytes,
        "commit diag: system pressure"
    );
}

pub(crate) fn sample() {
    if !*ENABLED {
        return;
    }
    system_pressure();
    crate::pipeline::commit_diag_shaders();
    let accounted = crate::hostmem::now();
    let [placed, returned, lost, heaps, heaps_released] = crate::heaps::counts();
    let (kept_lists, idle_lists, idle_upload_bytes) = crate::list::commit_diag_counts();
    tracing::info!(
        process_private_bytes = crate::host::private_bytes(),
        placed, returned, lost, heaps, heaps_released, kept_lists, idle_lists, idle_upload_bytes,
        "commit diag: host accounting and placed buffer totals"
    );
    crate::heaps::commit_diag();
    for (i, pool) in crate::hostmem::POOLS.into_iter().enumerate() {
        for (j, place) in ["card", "pc"].into_iter().enumerate() {
            // Totals, not differences: concurrent create/release callbacks need
            // not be sampled at exactly the same instant.
            let [added, added_bytes, removed, removed_bytes] = TRAFFIC[i][j].each_ref().map(|v| v.load(Relaxed));
            let live_pool_bytes = accounted.pools[i][j];
            if added != 0 || removed != 0 || live_pool_bytes != 0 {
                tracing::info!(
                    pool = pool.name(), place, added, added_bytes, removed, removed_bytes, live_pool_bytes,
                    "commit diag: D3D12 accounted pool"
                );
            }
        }
    }

    let mut ranges = crate::regions::commit_candidates();
    // One candidate per base (prefer the outer description). The Windows
    // allocation base check below keeps nested descriptions from double counting.
    ranges.sort_unstable_by_key(|&(base, len, _, _)| (base, std::cmp::Reverse(len)));
    ranges.dedup_by_key(|r| r.0);
    ranges.sort_unstable_by_key(|&(base, len, _, _)| (std::cmp::Reverse(len), base));
    let candidates = ranges.len();
    let mut budget = MAX_QUERIES;
    let mut complete = 0;
    let mut reports = Vec::new();
    let mut previous = PREVIOUS.lock().unwrap_or_else(|e| e.into_inner());
    let old = previous.take().unwrap_or_default();
    let mut current = Previous::new();
    for (base, len, flags, protection) in ranges.into_iter().take(MAX_REGIONS) {
        let Some(bytes) = scan(base, len, &mut budget, |at| {
            let mut m = MEMORY_BASIC_INFORMATION::default();
            // SAFETY: VirtualQuery inspects our address space, without reading
            // the bytes at 'at'; m is a writable buffer of the requested size.
            let n = unsafe { VirtualQuery(at as _, &mut m, std::mem::size_of_val(&m)) };
            if n == 0 || m.AllocationBase as usize != base {
                return None;
            }
            let end = (m.BaseAddress as usize).checked_add(m.RegionSize)?;
            Some((end, m.State == MEM_COMMIT && m.Type == MEM_PRIVATE))
        }) else {
            continue;
        };
        complete += 1;
        let delta = old.get(&(base, len)).map(|&before| bytes as i64 - before as i64);
        current.insert((base, len), bytes);
        if bytes != 0 || delta.is_some_and(|d| d != 0) {
            reports.push((base, len, flags, protection, bytes, delta));
        }
    }
    *previous = Some(current);
    drop(previous);
    reports.sort_unstable_by_key(|&(base, _, _, _, bytes, delta)| {
        (std::cmp::Reverse(delta.map_or(0, i64::unsigned_abs)), std::cmp::Reverse(bytes), base)
    });
    tracing::info!(candidates, complete, queries = MAX_QUERIES - budget, "commit diag: title region coverage");
    for (base, len, flags, protection, private_commit_bytes, delta_bytes) in reports.into_iter().take(8) {
        tracing::info!(
            base = format_args!("{base:#x}"), span_bytes = len, flags, protection, private_commit_bytes, ?delta_bytes,
            "commit diag: tracked title region"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::{Cpu, scan};

    #[test]
    fn distinguishes_global_cpu_busy_from_process_share() {
        let before = Cpu { process: 50, total: 400, idle: 100 };
        let after = Cpu { process: 150, total: 800, idle: 200 };
        assert_eq!(after.rates(before), Some((25.0, 75.0)));
        assert_eq!(before.rates(before), None);
        assert_eq!(before.rates(after), None);
    }

    #[test]
    fn counts_only_committed_bytes_and_clips_at_region_end() {
        let mut budget = 4;
        assert_eq!(scan(100, 90, &mut budget, |at| match at {
            100 => Some((135, true)),
            135 => Some((160, false)),
            160 => Some((200, true)),
            _ => None,
        }), Some(65));
        assert_eq!(budget, 1);
    }

    #[test]
    fn discards_incomplete_or_invalid_queries() {
        assert_eq!(scan(100, 10, &mut 1, |_| Some((105, true))), None);
        assert_eq!(scan(100, 10, &mut 1, |_| Some((100, true))), None);
        assert_eq!(scan(100, 10, &mut 1, |_| None), None);
    }
}
