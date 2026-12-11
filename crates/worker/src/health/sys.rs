//! 이 PC와 이 프로세스의 상태를 읽는다. 표준 라이브러리와 `sysinfo`만 쓴다
//! (이 파일 하나만 다른 대상으로 따로 컴파일해 볼 수 있어야 한다).

use std::time::Instant;

use sysinfo::{MINIMUM_CPU_UPDATE_INTERVAL, Pid, ProcessRefreshKind, ProcessesToUpdate, System};

/// 한 번 읽은 값. 못 읽은 칸은 0이 아니라 `None`.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct SysReading {
    pub proc_cpu_permille: Option<u32>,
    pub sys_cpu_permille: Option<u32>,
    pub proc_mem_bytes: Option<u64>,
    pub used_mem_bytes: Option<u64>,
    pub swap_used_bytes: Option<u64>,
}

pub(crate) trait SysReader: Send {
    /// (논리 코어 수, PC 전체 메모리 바이트) — 못 읽으면 0.
    fn host(&mut self) -> (u32, u64);
    fn read(&mut self) -> SysReading;
}

pub(crate) struct SysinfoReader {
    sys: System,
    pid: Option<Pid>,
    cpu_count: u32,
    last_cpu_refresh: Instant,
}

impl SysinfoReader {
    pub(crate) fn new() -> Self {
        let mut sys = System::new();
        let pid = sysinfo::get_current_pid().ok();
        // 첫 CPU 값은 앞선 갱신과의 차이라, 만들 때 한 번씩 갱신해 둔다.
        sys.refresh_cpu_usage();
        if let Some(pid) = pid {
            sys.refresh_processes_specifics(
                ProcessesToUpdate::Some(&[pid]),
                true,
                ProcessRefreshKind::nothing().with_cpu().with_memory(),
            );
        }
        let cpu_count = u32::try_from(sys.cpus().len()).unwrap_or(u32::MAX);
        Self {
            sys,
            pid,
            cpu_count,
            last_cpu_refresh: Instant::now(),
        }
    }
}

impl SysReader for SysinfoReader {
    fn host(&mut self) -> (u32, u64) {
        self.sys.refresh_memory();
        (self.cpu_count, self.sys.total_memory())
    }

    fn read(&mut self) -> SysReading {
        let now = Instant::now();
        let cpu_fresh = now.duration_since(self.last_cpu_refresh) >= MINIMUM_CPU_UPDATE_INTERVAL;
        self.sys.refresh_memory();
        let (used_mem_bytes, swap_used_bytes) = mem_reading(
            self.sys.total_memory(),
            self.sys.used_memory(),
            self.sys.used_swap(),
        );
        let mut out = SysReading {
            used_mem_bytes,
            swap_used_bytes,
            ..SysReading::default()
        };
        let kind = if cpu_fresh {
            ProcessRefreshKind::nothing().with_cpu().with_memory()
        } else {
            ProcessRefreshKind::nothing().with_memory()
        };
        if cpu_fresh {
            self.sys.refresh_cpu_usage();
            self.last_cpu_refresh = now;
            out.sys_cpu_permille = permille(self.sys.global_cpu_usage());
        }
        if let Some(pid) = self.pid {
            self.sys
                .refresh_processes_specifics(ProcessesToUpdate::Some(&[pid]), true, kind);
            if let Some(p) = self.sys.process(pid) {
                // 도는 프로세스의 상주 메모리가 0일 수는 없다 — 0은 못 읽은 것이다.
                out.proc_mem_bytes = Some(p.memory()).filter(|&m| m > 0);
                if cpu_fresh {
                    out.proc_cpu_permille = proc_permille(p.cpu_usage(), self.cpu_count);
                }
            }
        }
        out
    }
}

/// PC 메모리 칸 둘. 전체 메모리가 0이면 못 읽은 것이라 둘 다 None(그때의 스왑 값도 믿을 수
/// 없다). 읽었으면 스왑 0도 진짜 값이다.
pub(crate) fn mem_reading(total: u64, used: u64, swap: u64) -> (Option<u64>, Option<u64>) {
    if total == 0 {
        (None, None)
    } else {
        (Some(used), Some(swap))
    }
}

/// % → ‰. 유한하지 않거나 음수면 None, 1000 초과는 1000.
pub(crate) fn permille(pct: f32) -> Option<u32> {
    if !pct.is_finite() || pct < 0.0 {
        return None;
    }
    Some(((pct * 10.0).round() as u32).min(1000))
}

/// 프로세스 CPU %(코어 하나 = 100)와 코어 수 → PC 전체에 대한 ‰. 코어 수 0이면 None.
pub(crate) fn proc_permille(pct: f32, cpu_count: u32) -> Option<u32> {
    if cpu_count == 0 {
        return None;
    }
    permille(pct / cpu_count as f32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn permille_rounds_and_clamps() {
        assert_eq!(permille(0.0), Some(0));
        assert_eq!(permille(97.64), Some(976));
        assert_eq!(permille(100.0), Some(1000));
        assert_eq!(permille(250.0), Some(1000));
        assert_eq!(permille(f32::NAN), None);
        assert_eq!(permille(-1.0), None);
    }

    #[test]
    fn proc_permille_divides_by_core_count() {
        assert_eq!(proc_permille(1200.0, 12), Some(1000));
        assert_eq!(proc_permille(600.0, 12), Some(500));
        assert_eq!(proc_permille(50.0, 0), None);
    }

    #[test]
    fn real_reader_reads_this_machine() {
        let mut r = SysinfoReader::new();
        let (cores, mem) = r.host();
        assert!(cores >= 1, "cores = {cores}");
        assert!(mem > 0);
        std::thread::sleep(Duration::from_millis(250));
        let s = r.read();
        assert!(s.used_mem_bytes.is_some_and(|v| v > 0), "{s:?}");
        assert!(s.proc_mem_bytes.is_some_and(|v| v > 0), "{s:?}");
        assert!(s.sys_cpu_permille.is_some_and(|v| v <= 1000), "{s:?}");
    }

    #[test]
    fn mem_reading_is_none_when_total_is_zero() {
        assert_eq!(mem_reading(0, 0, 0), (None, None));
        assert_eq!(mem_reading(100, 40, 0), (Some(40), Some(0)));
        assert_eq!(mem_reading(100, 0, 7), (Some(0), Some(7)));
    }

    #[test]
    fn cpu_is_none_before_minimum_interval() {
        let mut r = SysinfoReader::new();
        let s = r.read();
        assert_eq!(s.proc_cpu_permille, None);
        assert_eq!(s.sys_cpu_permille, None);
        assert!(s.used_mem_bytes.is_some());
        assert!(s.swap_used_bytes.is_some());
        assert!(s.proc_mem_bytes.is_some());
    }
}
