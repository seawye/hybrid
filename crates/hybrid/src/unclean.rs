//! A run that ends without its shutdown leaves its marker `logs/.running`: it was killed, or
//! it crashed so hard that no handler could write a line (on Windows an exception that cannot
//! even be delivered, such as one on an exhausted stack). The next start says so in the log,
//! on Windows with what Windows Error Reporting recorded about the end of that process
//! (exception, module and offset), so such an end never goes unexplained.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// The marker of the running process; [`Running::ended`] removes it at a clean end.
#[derive(Debug)]
pub struct Running {
    path: PathBuf,
}

impl Running {
    /// Reports the end of the previous run if it left its marker, then writes this run's.
    /// `continued`: this process takes over from the previous one (an upgrade), which is
    /// still ending. A run that goes to sleep removes its marker first.
    pub fn start(dir: &Path, continued: bool) -> Running {
        let path = dir.join("logs").join(".running");
        if let Ok(previous) = std::fs::read_to_string(&path)
            && !continued
        {
            report(&previous);
        }
        let started = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        if let Err(e) = std::fs::write(&path, format!("{}\n{started}\n", std::process::id())) {
            log::debug!("Cannot write {}: {e}", path.display());
        }
        Running { path }
    }

    /// The process ends on purpose (a stop, a restart, a failed start that was logged). The
    /// marker of a process that took over stays.
    pub fn ended(self) {
        let own = std::process::id().to_string();
        if std::fs::read_to_string(&self.path).is_ok_and(|m| m.lines().next() == Some(&own)) {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

/// Logs that the run of `marker` (`<pid>\n<start in Unix seconds>\n`) did not shut down.
fn report(marker: &str) {
    let mut lines = marker.lines();
    let pid = lines.next().and_then(|l| l.trim().parse::<u32>().ok());
    let started = lines.next().and_then(|l| l.trim().parse::<u64>().ok());
    let since = started
        .and_then(|s| {
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .ok()?
                .as_secs()
                .checked_sub(s)
        })
        .map_or_else(String::new, |s| format!(", started {} ago", ago(s)));
    let pid_text = pid.map_or_else(String::new, |p| format!(" (process {p}{since})"));
    log::warn!(
        "The previous run{pid_text} ended without shutting down: it was killed, or it crashed \
         without a crash report (see the end of its log in logs/)"
    );
    #[cfg(windows)]
    if let Some(pid) = pid {
        let _ = hybrid_platform::thread::named("Previous run".to_owned())
            .spawn(move || windows::report(pid));
    }
}

/// `secs` as minutes, hours or days.
fn ago(secs: u64) -> String {
    match secs {
        0..120 => format!("{secs} s"),
        120..7200 => format!("{} min", secs / 60),
        7200..172_800 => format!("{} h", secs / 3600),
        _ => format!("{} days", secs / 86_400),
    }
}

#[cfg(any(windows, test))]
mod windows {
    //! The crash record of Windows Error Reporting (`Application Error`, event 1000) for a
    //! process, from the Application event log.

    /// What Windows recorded about the crash of a process.
    #[derive(Debug, PartialEq)]
    pub(super) struct Record {
        pub(super) module: String,
        pub(super) module_version: String,
        pub(super) code: String,
        pub(super) offset: String,
    }

    /// Logs the crash record of process `pid`, if Windows has one.
    #[cfg(windows)]
    pub(super) fn report(pid: u32) {
        let output = std::process::Command::new("wevtutil")
            .args([
                "qe",
                "Application",
                "/c:20",
                "/rd:true",
                "/f:xml",
                "/q:*[System[Provider[@Name='Application Error'] and (EventID=1000)]]",
            ])
            .output();
        let xml = match output {
            Ok(out) if out.status.success() => String::from_utf8_lossy(&out.stdout).into_owned(),
            Ok(out) => {
                log::debug!("wevtutil: {}", String::from_utf8_lossy(&out.stderr).trim());
                return;
            }
            Err(e) => {
                log::debug!("wevtutil: {e}");
                return;
            }
        };
        match find(&xml, pid) {
            Some(r) => log::error!(
                "Windows recorded the crash of the previous run (process {pid}): exception {} \
                 in {} {} at offset {}",
                r.code,
                r.module,
                r.module_version,
                r.offset
            ),
            None => log::info!(
                "Windows has no crash record of the previous run (process {pid}): it was \
                 ended from outside, or its fault handling failed too (a stack overflow in a \
                 fault handler leaves no record)"
            ),
        }
    }

    /// The record of process `pid` among the events of `xml` (`wevtutil /f:xml`).
    pub(super) fn find(xml: &str, pid: u32) -> Option<Record> {
        xml.split("<Event ").skip(1).find_map(|event| {
            let data = data(event);
            let value = |name: &str, index: usize| -> Option<String> {
                data.iter()
                    .find(|(n, _)| n.as_deref() == Some(name))
                    .or_else(|| data.get(index).filter(|(n, _)| n.is_none()))
                    .map(|(_, v)| v.clone())
            };
            let process = value("ProcessId", 8)?;
            let process = process.trim();
            let process = process.strip_prefix("0x").map_or_else(
                || process.parse().ok(),
                |hex| u32::from_str_radix(hex, 16).ok(),
            )?;
            (process == pid).then(|| Record {
                module: value("ModuleName", 3).unwrap_or_default(),
                module_version: value("ModuleVersion", 4).unwrap_or_default(),
                code: value("ExceptionCode", 6).map_or_else(String::new, |c| hex(&c)),
                offset: value("FaultingOffset", 7).map_or_else(String::new, |o| hex(&o)),
            })
        })
    }

    /// `0x`-prefixed, as Windows shows codes and offsets.
    fn hex(value: &str) -> String {
        let value = value.trim();
        if value.starts_with("0x") {
            value.to_owned()
        } else {
            format!("0x{value}")
        }
    }

    /// The `<Data>` elements of an event: (name, text).
    fn data(event: &str) -> Vec<(Option<String>, String)> {
        let mut out = Vec::new();
        let mut rest = event;
        while let Some(start) = rest.find("<Data") {
            rest = &rest[start + 5..];
            let Some(close) = rest.find('>') else { break };
            let head = &rest[..close];
            let name = head
                .split_once("Name='")
                .or_else(|| head.split_once("Name=\""))
                .and_then(|(_, n)| n.split(['\'', '"']).next().map(str::to_owned));
            if head.ends_with('/') {
                out.push((name, String::new()));
                rest = &rest[close + 1..];
                continue;
            }
            rest = &rest[close + 1..];
            let Some(end) = rest.find("</Data>") else {
                break;
            };
            out.push((name, rest[..end].to_owned()));
            rest = &rest[end + 7..];
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::windows::{Record, find};

    const EVENTS: &str = "<Events><Event xmlns='x'><System><Provider Name='Application Error'/>\
        <EventID>1000</EventID></System><EventData>\
        <Data Name='AppName'>hybrid.exe</Data><Data Name='AppVersion'>0.0.0.0</Data>\
        <Data Name='AppTimeStamp'>6b1c3b11</Data><Data Name='ModuleName'>other.dll</Data>\
        <Data Name='ModuleVersion'>1.0</Data><Data Name='ModuleTimeStamp'>0</Data>\
        <Data Name='ExceptionCode'>c0000409</Data><Data Name='FaultingOffset'>0000000000000010</Data>\
        <Data Name='ProcessId'>0x10</Data></EventData></Event>\
        <Event xmlns='x'><EventData><Data Name='AppName'>hybrid.exe</Data>\
        <Data Name='ModuleName'>jvm.dll</Data><Data Name='ModuleVersion'>27.0.1.1</Data>\
        <Data Name='ExceptionCode'>c0000005</Data><Data Name='FaultingOffset'>00000000004a6f33</Data>\
        <Data Name='ProcessId'>0x45f4</Data><Data Name='PackageFullName'/></EventData></Event>\
        <Event xmlns='x'><EventData><Data>a.exe</Data><Data>1</Data><Data>t</Data><Data>b.dll</Data>\
        <Data>2</Data><Data>t</Data><Data>c00000fd</Data><Data>0x20</Data><Data>0x7</Data>\
        </EventData></Event></Events>";

    #[test]
    fn finds_the_record_of_the_process() {
        assert_eq!(
            find(EVENTS, 0x45f4),
            Some(Record {
                module: "jvm.dll".to_owned(),
                module_version: "27.0.1.1".to_owned(),
                code: "0xc0000005".to_owned(),
                offset: "0x00000000004a6f33".to_owned(),
            })
        );
        assert_eq!(
            find(EVENTS, 7).map(|r| r.code),
            Some("0xc00000fd".to_owned())
        );
        assert_eq!(find(EVENTS, 0x99), None);
    }
}
