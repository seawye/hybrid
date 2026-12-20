//! `logs/latest.log` like Vanilla: the console's lines without colours, written by a thread of
//! its own. At the start, at the first line of a new day (UTC like the log times) and when it
//! reaches [`MAX_FILE_BYTES`], the file becomes `logs/<yyyy-MM-dd>-<n>.log.gz` (the day it was
//! last written). Files are readable by their owner and group only.

use std::fs::{self, File};
use std::io::{self, BufWriter, Write as _};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{SystemTime, UNIX_EPOCH};

use flate2::Compression;
use flate2::write::GzEncoder;

/// The name of the writer's thread.
pub const WRITER_THREAD: &str = "Log writer";
/// Size after which `latest.log` is archived and a new one started.
const MAX_FILE_BYTES: u64 = 128 << 20;
/// Lines waiting for the writer at most: past them lines are dropped (and counted) instead of
/// holding up the thread that logs, or growing without bound. The channel grows with what
/// waits, so an idle log costs no queue memory.
const QUEUE: usize = 65_536;

/// The sending side of the writer: never blocks.
pub struct LogFile {
    tx: Sender<Message>,
    /// Lines sent and not yet taken by the writer.
    queued: Arc<AtomicUsize>,
    dropped: AtomicUsize,
}

impl LogFile {
    /// Queues a line; a full queue drops it.
    pub fn line(&self, line: String) {
        let dropped = self.dropped.load(Ordering::Relaxed);
        if dropped > 0
            && self.send(format!(
                "[log] {dropped} lines were left out of this file (writing fell behind)\n"
            ))
        {
            self.dropped.fetch_sub(dropped, Ordering::Relaxed);
        }
        if !self.send(line) {
            self.dropped.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Sends a line unless [`QUEUE`] lines are waiting already.
    fn send(&self, line: String) -> bool {
        if self.queued.fetch_add(1, Ordering::Relaxed) >= QUEUE {
            self.queued.fetch_sub(1, Ordering::Relaxed);
            return false;
        }
        // A closed channel (the writer gave up) counts as written, like before.
        let _ = self.tx.send(Message::Line(line));
        true
    }

    /// Waits until everything queued so far is written.
    pub fn flush(&self) {
        let (answer, done) = mpsc::channel();
        if self.tx.send(Message::Flush(answer)).is_ok() {
            let _ = done.recv();
        }
    }
}

/// What the writer thread gets.
pub enum Message {
    Line(String),
    /// Write what came before, then answer.
    Flush(Sender<()>),
}

/// Starts the writer thread for `<dir>/logs/latest.log`; lines sent before the file is ready
/// wait in the channel.
pub fn start(dir: &Path) -> io::Result<LogFile> {
    let logs = dir.join("logs");
    let (tx, rx) = mpsc::channel();
    let queued = Arc::new(AtomicUsize::new(0));
    let taken = Arc::clone(&queued);
    hybrid_platform::thread::named(WRITER_THREAD.to_owned()).spawn(move || {
        if let Err(e) = write(&logs, &rx, &taken) {
            eprintln!("Cannot write {}: {e}", logs.join("latest.log").display());
        }
    })?;
    Ok(LogFile {
        tx,
        queued,
        dropped: AtomicUsize::new(0),
    })
}

/// Creates a log file only its owner and group can read (the log holds addresses and chat).
fn create(path: &Path, new: bool) -> io::Result<File> {
    let mut options = fs::OpenOptions::new();
    options.write(true);
    if new {
        options.create_new(true);
    } else {
        options.create(true).truncate(true);
    }
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o640);
    options.open(path)
}

/// Days since 1970 (UTC).
fn today() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() / 86_400)
}

fn write(logs: &Path, rx: &Receiver<Message>, queued: &AtomicUsize) -> io::Result<()> {
    fs::create_dir_all(logs)?;
    let latest = logs.join("latest.log");
    if let Err(e) = rotate(logs, &latest) {
        eprintln!("Cannot archive {}: {e}", latest.display());
    }
    let mut out = BufWriter::with_capacity(64 * 1024, create(&latest, false)?);
    let (mut day, mut size) = (today(), 0u64);
    let mut answers = Vec::new();
    while let Ok(first) = rx.recv() {
        let mut next = Some(first);
        while let Some(message) = next {
            match message {
                Message::Line(line) => {
                    queued.fetch_sub(1, Ordering::Relaxed);
                    let len = u64::try_from(line.len()).unwrap_or(u64::MAX);
                    if size > 0 && (size.saturating_add(len) > MAX_FILE_BYTES || today() != day) {
                        out.flush()?;
                        if let Err(e) = rotate(logs, &latest) {
                            eprintln!("Cannot archive {}: {e}", latest.display());
                        }
                        out = BufWriter::with_capacity(64 * 1024, create(&latest, false)?);
                        (day, size) = (today(), 0);
                    }
                    out.write_all(line.as_bytes())?;
                    size = size.saturating_add(len);
                }
                Message::Flush(answer) => answers.push(answer),
            }
            next = rx.try_recv().ok();
        }
        // Nothing waiting: the file is complete up to here, for whoever reads it.
        out.flush()?;
        for answer in answers.drain(..) {
            let _ = answer.send(());
        }
    }
    out.flush()
}

/// Compresses a non-empty `latest` into the next free `<date>-<n>.log.gz` and removes it.
fn rotate(logs: &Path, latest: &Path) -> io::Result<()> {
    let modified = match fs::metadata(latest) {
        Ok(meta) if meta.len() > 0 => meta.modified().unwrap_or_else(|_| SystemTime::now()),
        Ok(_) => return Ok(()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    let target = archive_path(logs, &date(modified));
    let mut encoder = GzEncoder::new(
        BufWriter::new(create(&target, true)?),
        Compression::default(),
    );
    io::copy(&mut File::open(latest)?, &mut encoder)?;
    encoder.finish()?.flush()?;
    fs::remove_file(latest)
}

/// The first `<date>-<n>.log.gz` in `logs` that does not exist, `n` from 1.
fn archive_path(logs: &Path, date: &str) -> PathBuf {
    (1..=u32::MAX)
        .map(|n| logs.join(format!("{date}-{n}.log.gz")))
        .find(|path| !path.exists())
        .unwrap_or_else(|| logs.join(format!("{date}.log.gz")))
}

/// `yyyy-MM-dd` of `time` in the local time zone.
fn date(time: SystemTime) -> String {
    let secs = hybrid_base::date::local_secs(
        time.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs()),
    );
    let (y, m, d) = civil(secs / 86_400);
    format!("{y:04}-{m:02}-{d:02}")
}

/// Year, month and day of `days` since 1970-01-01 (proleptic Gregorian calendar).
fn civil(days: u64) -> (u64, u64, u64) {
    let z = days + 719_468;
    let era = z / 146_097;
    let doe = z % 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + u64::from(m <= 2);
    (y, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn civil_dates() {
        assert_eq!(civil(0), (1970, 1, 1));
        assert_eq!(civil(11_016), (2000, 2, 29));
        assert_eq!(civil(20_791), (2026, 12, 4));
    }

    #[test]
    fn rotates_into_numbered_archives() {
        let dir = std::env::temp_dir().join(format!("hybrid-logfile-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        for line in ["first\n", "second\n"] {
            let file = start(&dir).unwrap();
            file.line(line.to_owned());
            file.flush();
        }
        let logs = dir.join("logs");
        assert_eq!(
            fs::read_to_string(logs.join("latest.log")).unwrap(),
            "second\n"
        );
        let first = logs.join(format!("{}-1.log.gz", date(SystemTime::now())));
        let mut text = String::new();
        let mut gz = flate2::read::GzDecoder::new(File::open(first).unwrap());
        io::Read::read_to_string(&mut gz, &mut text).unwrap();
        assert_eq!(text, "first\n");
        let _ = fs::remove_dir_all(&dir);
    }
}
