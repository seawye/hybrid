//! What Linux reports in `/proc`.

/// The number of CPUs in the process's affinity mask (`Cpus_allowed_list`, which also reflects
/// the cpuset of its cgroup); `None` where the kernel does not say.
pub(super) fn allowed_cpus() -> Option<usize> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let list = status
        .lines()
        .find_map(|l| l.strip_prefix("Cpus_allowed_list:"))?;
    cpu_list_len(list.trim())
}

/// The number of CPUs in a kernel CPU list such as `0-3,13,26-27`.
fn cpu_list_len(list: &str) -> Option<usize> {
    let mut n = 0;
    for part in list.split(',').filter(|p| !p.is_empty()) {
        let (a, b) = part.split_once('-').unwrap_or((part, part));
        let (a, b): (usize, usize) = (a.parse().ok()?, b.parse().ok()?);
        n += b.checked_sub(a)? + 1;
    }
    (n > 0).then_some(n)
}

/// A field of `/proc/meminfo` such as `MemTotal:` in bytes.
pub(super) fn meminfo(field: &str) -> Option<u64> {
    let info = std::fs::read_to_string("/proc/meminfo").ok()?;
    kib(&info, field)
}

/// The value of a `<field> <n> kB` line in bytes.
fn kib(text: &str, field: &str) -> Option<u64> {
    let kib: u64 = text
        .lines()
        .find_map(|l| l.strip_prefix(field))?
        .trim()
        .trim_end_matches("kB")
        .trim()
        .parse()
        .ok()?;
    Some(kib << 10)
}

/// The CPU model of `/proc/cpuinfo` (the field differs between architectures).
pub(super) fn cpu_model() -> Option<String> {
    let info = std::fs::read_to_string("/proc/cpuinfo").ok()?;
    ["model name", "Model", "Hardware", "CPU part"]
        .iter()
        .find_map(|field| {
            info.lines()
                .find(|l| l.starts_with(field))
                .and_then(|l| l.split_once(':'))
                .map(|(_, v)| v.trim().to_owned())
        })
}

/// Share of the CPU time the hypervisor took since boot (`steal` of `/proc/stat`).
pub(super) fn steal_share() -> f64 {
    let Ok(stat) = std::fs::read_to_string("/proc/stat") else {
        return 0.0;
    };
    let Some(line) = stat.lines().find(|l| l.starts_with("cpu ")) else {
        return 0.0;
    };
    // user nice system idle iowait irq softirq steal
    let fields: Vec<f64> = line
        .split_whitespace()
        .skip(1)
        .take(8)
        .filter_map(|f| f.parse().ok())
        .collect();
    let total: f64 = fields.iter().sum();
    match fields.get(7) {
        Some(steal) if total > 0.0 => (steal / total).clamp(0.0, 0.9),
        _ => 0.0,
    }
}

/// `MADV_PAGEOUT` on every read-only file mapping of `/proc/self/maps`.
pub(super) fn page_out_program() {
    let Ok(maps) = std::fs::read_to_string("/proc/self/maps") else {
        return;
    };
    for line in maps.lines() {
        // `start-end perms offset dev inode path`
        let mut fields = line.split_ascii_whitespace();
        let (Some(range), Some(perms)) = (fields.next(), fields.next()) else {
            continue;
        };
        let inode = fields.nth(2);
        if !matches!(perms, "r-xp" | "r--p") || matches!(inode, None | Some("0")) {
            continue;
        }
        let Some((Ok(start), Ok(end))) = range
            .split_once('-')
            .map(|(s, e)| (usize::from_str_radix(s, 16), usize::from_str_radix(e, 16)))
        else {
            continue;
        };
        // SAFETY: the range is a mapping of this process; `MADV_PAGEOUT` only reclaims its
        // pages and keeps what they contain. A failure changes nothing.
        unsafe {
            libc::madvise(
                start as *mut libc::c_void,
                end.saturating_sub(start),
                libc::MADV_PAGEOUT,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::cpu_list_len;

    #[test]
    fn cpu_lists() {
        assert_eq!(cpu_list_len("0-3,13,17,26-27"), Some(8));
        assert_eq!(cpu_list_len("5"), Some(1));
        assert_eq!(cpu_list_len(""), None);
        assert_eq!(cpu_list_len("3-1"), None);
    }
}
