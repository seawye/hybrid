//! A small logger in Vanilla's console format: `[HH:MM:SS] [thread/LEVEL]: message`.
//!
//! Times are UTC: the standard library has no time zone database and the logger is not worth
//! a dependency.
//!
//! On a console that shows colours, the time and thread are dim, the level has its colour, WARN
//! lines are yellow, ERROR lines red, DEBUG and TRACE lines dim, and `§` codes in messages
//! become terminal colours (the server marks its important lines with them, in the colours of
//! its commands: `hybrid_protocol::text::style::console`). Everywhere else the codes are
//! stripped and lines stay plain text. ANSI colours in messages (plugins that colour their own
//! output) are read as the same codes, and the carriage returns of Windows line ends are left
//! out. `HYBRID_COLOR=always|never` overrides the detection,
//! `NO_COLOR` turns colours off, `FORCE_COLOR` or `CLICOLOR_FORCE` on.
//!
//! With [`start_file`] the same lines, always plain, also go to `logs/latest.log` ([`logfile`]).

use std::fmt::{self, Write as _};
use std::io::{IsTerminal as _, Write as _};
use std::path::Path;
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use log::{Level, LevelFilter, Log, Metadata, Record};

use crate::logfile::{self, LogFile};

/// Where log lines go while the console line editor runs: it prints them above the input line.
type Printer = Box<dyn rustyline::ExternalPrinter + Send>;

static PRINTER: Mutex<Option<Printer>> = Mutex::new(None);

/// The writer thread of `logs/latest.log`, once started.
static FILE: OnceLock<LogFile> = OnceLock::new();

/// Gets every line without its line end ([`set_tap`]): plain, and with its colours as `§` codes
/// when it has any.
type Tap = Box<dyn Fn(&str, Option<&str>) + Send + Sync>;

/// The control socket's copy of the console ([`crate::control`]).
static TAP: OnceLock<Tap> = OnceLock::new();

/// Lines one place in the server's code logs per second on average below ERROR, in bursts of
/// [`SITE_BURST`]: a client that triggers a warning with every packet cannot flood the log
/// and the disk. What is left out is counted on the next line from that place.
const SITE_RATE: f64 = 20.0;
const SITE_BURST: f64 = 200.0;

static SITES: Sites = Sites(Mutex::new(None));

/// Per place in the code (file and line): tokens, last refill, lines left out.
type SiteMap = std::collections::HashMap<(usize, u32), (f64, Instant, u64)>;

struct Sites(Mutex<Option<SiteMap>>);

impl Sites {
    /// `None`: leave the line out; else the number of lines left out before it.
    fn admit(&self, record: &Record<'_>) -> Option<u64> {
        let (Some(file), Some(line)) = (record.file_static(), record.line()) else {
            return Some(0);
        };
        if record.level() == Level::Error
            || !record
                .module_path_static()
                .is_some_and(|m| m.starts_with("hybrid"))
        {
            return Some(0);
        }
        let now = Instant::now();
        let mut sites = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let (tokens, last, left_out) = sites
            .get_or_insert_with(Default::default)
            .entry((file.as_ptr().addr(), line))
            .or_insert((SITE_BURST, now, 0));
        let elapsed = now.saturating_duration_since(*last).as_secs_f64();
        *tokens = (*tokens + elapsed * SITE_RATE).min(SITE_BURST);
        *last = now;
        if *tokens < 1.0 {
            *left_out = left_out.saturating_add(1);
            return None;
        }
        *tokens -= 1.0;
        Some(std::mem::take(left_out))
    }
}

struct ConsoleLogger {
    level: LevelFilter,
    color: bool,
}

/// `log-ips=false`: IP addresses are left out of every line
/// ([`hybrid_server::control::redact_ips`]).
static HIDE_IPS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

impl Log for ConsoleLogger {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        // The line editor's own records would print through itself while it waits for them.
        metadata.level() <= self.level && !metadata.target().starts_with("rustyline")
    }

    fn log(&self, record: &Record<'_>) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let Some(left_out) = SITES.admit(record) else {
            return;
        };
        if left_out > 0 {
            self.emit(
                &Record::builder()
                    .level(record.level())
                    .target(record.target())
                    .module_path(record.module_path())
                    .file(record.file())
                    .line(record.line())
                    .args(format_args!(
                        "{} ({left_out} similar lines left out)",
                        record.args()
                    ))
                    .build(),
            );
        } else {
            self.emit(record);
        }
    }

    fn flush(&self) {
        let _ = std::io::stderr().flush();
        if let Some(file) = FILE.get() {
            file.flush();
        }
    }
}

thread_local! {
    /// This thread is writing a log line: a panic there must not log through the logger again.
    static IN_LOG: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

impl ConsoleLogger {
    fn emit(&self, record: &Record<'_>) {
        IN_LOG.with(|f| f.set(true));
        self.write(record);
        IN_LOG.with(|f| f.set(false));
    }

    fn write(&self, record: &Record<'_>) {
        let secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let tap = TAP.get();
        if HIDE_IPS.load(std::sync::atomic::Ordering::Relaxed) {
            return self.write_hidden(secs, record, tap);
        }
        if let Some(tap) = tap {
            let mut line = String::with_capacity(128);
            let _ = write_line(&mut line, false, secs, record);
            let coded = coded_line(secs, record, &line);
            tap(line.trim_end_matches('\n'), coded.as_deref());
        }
        let file = FILE.get().map(|file| {
            let mut line = String::with_capacity(128);
            let _ = write_line(&mut line, false, secs, record);
            (file, line)
        });
        let mut printer = PRINTER.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(printer) = printer.as_mut() {
            let line = match &file {
                Some((_, line)) if !self.color => line.clone(),
                _ => {
                    let mut line = String::with_capacity(128);
                    let _ = write_line(&mut line, self.color, secs, record);
                    line
                }
            };
            let _ = printer.print(line);
        } else if let Some((_, line)) = file.as_ref().filter(|_| !self.color) {
            let _ = std::io::stderr().lock().write_all(line.as_bytes());
        } else {
            let mut out = IoWriter(std::io::stderr().lock());
            let _ = write_line(&mut out, self.color, secs, record);
        }
        drop(printer);
        if let Some((file, line)) = file {
            file.line(line);
        }
    }
}

impl ConsoleLogger {
    /// [`Self::write`] with the IP addresses left out of the console, the file and the tap.
    fn write_hidden(&self, secs: u64, record: &Record<'_>, tap: Option<&Tap>) {
        let hide = |line: String| match hybrid_server::control::redact_ips(&line) {
            std::borrow::Cow::Borrowed(_) => line,
            std::borrow::Cow::Owned(hidden) => hidden,
        };
        let mut plain = String::with_capacity(128);
        let _ = write_line(&mut plain, false, secs, record);
        let plain = hide(plain);
        if let Some(tap) = tap {
            let coded = coded_line(secs, record, &plain).map(hide);
            tap(plain.trim_end_matches('\n'), coded.as_deref());
        }
        let console = if self.color {
            let mut line = String::with_capacity(128);
            let _ = write_line(&mut line, true, secs, record);
            hide(line)
        } else {
            plain.clone()
        };
        let mut printer = PRINTER.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(printer) = printer.as_mut() {
            let _ = printer.print(console);
        } else {
            let _ = std::io::stderr().lock().write_all(console.as_bytes());
        }
        drop(printer);
        if let Some(file) = FILE.get() {
            file.line(plain);
        }
    }
}

/// The line of `record` with its colours as `§` codes (the ANSI colours of plugin output
/// included), without its line end; `None` when it has none and is the same as `plain`.
fn coded_line(secs: u64, record: &Record<'_>, plain: &str) -> Option<String> {
    let mut line = String::with_capacity(plain.len() + 16);
    let _ = write_styled(&mut line, Style::Codes, secs, record);
    (line != plain).then(|| line.trim_end_matches('\n').to_owned())
}

/// How a log line shows its colours.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Style {
    /// None: `§` codes are stripped.
    Plain,
    /// As terminal colours.
    Terminal,
    /// As `§` codes (for the control socket).
    Codes,
}

/// Writes one log line; `color` turns `§` codes into terminal colours (else they are stripped).
fn write_line(
    out: &mut impl fmt::Write,
    color: bool,
    secs: u64,
    record: &Record<'_>,
) -> fmt::Result {
    let style = if color { Style::Terminal } else { Style::Plain };
    write_styled(out, style, secs, record)
}

fn write_styled(
    out: &mut impl fmt::Write,
    style: Style,
    secs: u64,
    record: &Record<'_>,
) -> fmt::Result {
    let color = style == Style::Terminal;
    let (h, m, s) = ((secs / 3600) % 24, (secs / 60) % 60, secs % 60);
    let thread = std::thread::current();
    // The server names every thread it starts: one without a name is a plugin's (a JVM's), by
    // the system's name of it where there is one.
    let system;
    let name = if let Some(name) = thread.name() {
        name
    } else {
        system = hybrid_platform::thread::os_name();
        system.as_deref().unwrap_or("Plugin thread")
    };
    let (level, base) = match record.level() {
        Level::Error => ("ERROR", "\x1b[31m"),
        Level::Warn => ("WARN", "\x1b[33m"),
        Level::Info => ("INFO", ""),
        Level::Debug => ("DEBUG", DIM),
        Level::Trace => ("TRACE", DIM),
    };
    let base = if color { base } else { "" };
    if color {
        write!(
            out,
            "{DIM}[{h:02}:{m:02}:{s:02}] [{name}/{RESET}{base}{level}{DIM}]:{RESET} {base}"
        )?;
    } else {
        write!(out, "[{h:02}:{m:02}:{s:02}] [{name}/{level}]: ")?;
    }
    let mut codes = Codes {
        out: &mut *out,
        color,
        keep: style == Style::Codes,
        base,
        state: State::Text,
        styled: !base.is_empty(),
    };
    let mut safe = Sanitize {
        out: &mut codes,
        left: MAX_MESSAGE_CHARS,
        cut: 0,
        escape: None,
    };
    write!(safe, "{}", record.args())?;
    safe.finish()?;
    if safe.cut > 0 {
        let cut = safe.cut;
        write!(codes, "... ({cut} more characters)")?;
    }
    if codes.styled {
        out.write_str(RESET)?;
    }
    out.write_str("\n")
}

/// Dark grey: the time and thread of every line, DEBUG and TRACE lines.
const DIM: &str = "\x1b[90m";
const RESET: &str = "\x1b[0m";

/// Characters of a message written at most; the rest is counted instead.
const MAX_MESSAGE_CHARS: usize = 16 * 1024;

/// Neutralises what a client or plugin could smuggle into a message: control characters
/// become visible escapes (`\u{1b}`), so a message cannot move the terminal's cursor, set
/// its title or clipboard, or hide text, and a line break indents the next line, so a
/// message cannot forge a log line of its own. Bidirectional overrides are escaped as well.
/// Carriage returns are left out (Windows line ends of plugin output and stack traces), and
/// ANSI colour sequences (`ESC [ … m`) become `§` codes ([`sgr`]): colours on a colour console,
/// nothing in the log file.
struct Sanitize<'a, W> {
    out: &'a mut W,
    /// Characters still written.
    left: usize,
    /// Characters left out past the limit.
    cut: usize,
    /// An escape sequence begun (`ESC`, `[` and its parameters), held until it ends.
    escape: Option<String>,
}

/// Characters of an ANSI colour sequence at most (`ESC [ 38;2;255;255;255 m` has 19).
const MAX_ESCAPE: usize = 32;

impl<W: fmt::Write> Sanitize<'_, W> {
    /// After the message: an escape sequence left open is shown escaped.
    fn finish(&mut self) -> fmt::Result {
        match self.escape.take() {
            Some(sequence) => self.unfinished(&sequence),
            None => Ok(()),
        }
    }

    /// An escape sequence that is no colour: escaped, as every other control character.
    fn unfinished(&mut self, sequence: &str) -> fmt::Result {
        self.out.write_str("\\u{1b}")?;
        self.out.write_str(sequence.get(1..).unwrap_or_default())
    }

    /// The next character `c` of an escape sequence; whether it belongs to it.
    fn escaped(&mut self, mut sequence: String, c: char) -> Result<bool, fmt::Error> {
        let parameters = sequence.len() > 1;
        match c {
            '[' if !parameters => {}
            '0'..='9' | ';' if parameters && sequence.len() < MAX_ESCAPE => {}
            'm' if parameters => {
                sgr(self.out, sequence.get(2..).unwrap_or_default())?;
                return Ok(true);
            }
            _ => {
                self.unfinished(&sequence)?;
                return Ok(false);
            }
        }
        sequence.push(c);
        self.escape = Some(sequence);
        Ok(true)
    }
}

impl<W: fmt::Write> fmt::Write for Sanitize<'_, W> {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        let mut start = 0;
        for (i, c) in s.char_indices() {
            if self.left == 0 {
                self.out.write_str(s.get(start..i).unwrap_or_default())?;
                self.cut = self
                    .cut
                    .saturating_add(s.get(i..).unwrap_or_default().chars().count());
                return Ok(());
            }
            self.left = self.left.saturating_sub(1);
            let next = i.saturating_add(c.len_utf8());
            if let Some(sequence) = self.escape.take()
                && self.escaped(sequence, c)?
            {
                start = next;
                continue;
            }
            let unsafe_char = (c.is_control() && c != '\t')
                || matches!(c, '\u{2028}' | '\u{2029}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}');
            if !unsafe_char {
                continue;
            }
            self.out.write_str(s.get(start..i).unwrap_or_default())?;
            start = next;
            match c {
                '\n' => self.out.write_str("\n    ")?,
                // Windows line ends; alone it could only move the cursor back.
                '\r' => {}
                '\u{1b}' => self.escape = Some(c.to_string()),
                _ => write!(self.out, "\\u{{{:x}}}", u32::from(c))?,
            }
        }
        self.out.write_str(s.get(start..).unwrap_or_default())
    }
}

/// The `§` colour codes of the 16 ANSI colours (30–37, then the bright 90–97).
const ANSI_CODES: [char; 16] = [
    '0', '4', '2', '6', '1', '5', '3', '7', '8', 'c', 'a', 'e', '9', 'd', 'b', 'f',
];

/// Writes the parameters of an ANSI SGR sequence (`ESC [ parameters m`) as `§` codes: the
/// colours (16, 256 and true colour) and the formats Minecraft has (bold, italic, underlined,
/// struck through), a reset as `§r`. The rest (backgrounds, blinking, hidden text) is left out.
fn sgr(out: &mut impl fmt::Write, parameters: &str) -> fmt::Result {
    let mut reset = false;
    let mut colour = None;
    let mut formats = String::new();
    let mut values = parameters.split(';').map(|p| p.parse::<u32>().unwrap_or(0));
    while let Some(value) = values.next() {
        match value {
            0 | 39 => {
                reset = true;
                colour = None;
                formats.clear();
            }
            1 => formats.push_str("§l"),
            3 => formats.push_str("§o"),
            4 => formats.push_str("§n"),
            9 => formats.push_str("§m"),
            30..=37 | 90..=97 => {
                let index = if value >= 90 { value - 82 } else { value - 30 };
                colour = ANSI_CODES.get(index as usize).map(|c| format!("§{c}"));
            }
            38 | 48 => {
                let picked = match values.next() {
                    Some(5) => values.next().map(palette),
                    Some(2) => {
                        let mut channel = || values.next().unwrap_or(0).min(255);
                        Some(Ok((channel(), channel(), channel())))
                    }
                    _ => None,
                };
                if value == 38 {
                    colour = match picked {
                        Some(Ok((r, g, b))) => {
                            let mut hex = String::from("§x");
                            for digit in format!("{:06x}", r << 16 | g << 8 | b).chars() {
                                hex.push('§');
                                hex.push(digit);
                            }
                            Some(hex)
                        }
                        Some(Err(code)) => Some(format!("§{code}")),
                        None => colour,
                    };
                }
            }
            _ => {}
        }
    }
    if reset && colour.is_none() {
        out.write_str("§r")?;
    }
    if let Some(colour) = colour {
        out.write_str(&colour)?;
    }
    out.write_str(&formats)
}

/// A colour of the 256-colour palette: the 16 ANSI colours as their `§` code, else its RGB.
fn palette(index: u32) -> Result<(u32, u32, u32), char> {
    const LEVELS: [u32; 6] = [0, 95, 135, 175, 215, 255];
    let level = |i: u32| LEVELS.get(i as usize).copied().unwrap_or(255);
    match index {
        0..=15 => Err(ANSI_CODES.get(index as usize).copied().unwrap_or('f')),
        16..=231 => {
            let i = index - 16;
            Ok((level(i / 36), level(i / 6 % 6), level(i % 6)))
        }
        _ => {
            let grey = 8 + 10 * (index.min(255) - 232);
            Ok((grey, grey, grey))
        }
    }
}

/// `fmt::Write` over an `io::Write`.
struct IoWriter<W>(W);

impl<W: std::io::Write> fmt::Write for IoWriter<W> {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        self.0.write_all(s.as_bytes()).map_err(|_| fmt::Error)
    }
}

/// Where [`Codes`] is in a `§` code.
#[derive(Clone, Copy)]
enum State {
    Text,
    /// After `§`.
    Section,
    /// In `§x§r§r§g§g§b§b`: the digits so far, and whether a `§` came last.
    Hex {
        digits: u8,
        rgb: u32,
        section: bool,
    },
}

/// Writes a message with `§` codes as terminal colours (or without them), without buffering it.
struct Codes<'a, W> {
    out: &'a mut W,
    color: bool,
    /// Writes the codes as they are.
    keep: bool,
    /// The line's own colour, back after `§r`.
    base: &'static str,
    state: State,
    /// Whether a colour is active and the line has to reset it at its end.
    styled: bool,
}

impl<W: fmt::Write> Codes<'_, W> {
    fn ansi(&mut self, code: &str) -> fmt::Result {
        if self.color {
            self.styled = true;
            self.out.write_str(code)?;
        }
        Ok(())
    }

    fn code(&mut self, c: char) -> fmt::Result {
        match self.state {
            State::Text => self.out.write_char(c),
            State::Section => {
                self.state = State::Text;
                // Colours reset the formats, as in the game.
                let ansi = match c.to_ascii_lowercase() {
                    'x' => {
                        self.state = State::Hex {
                            digits: 0,
                            rgb: 0,
                            section: false,
                        };
                        return Ok(());
                    }
                    '0' => "\x1b[0;30m",
                    '1' => "\x1b[0;34m",
                    '2' => "\x1b[0;32m",
                    '3' => "\x1b[0;36m",
                    '4' => "\x1b[0;31m",
                    '5' => "\x1b[0;35m",
                    '6' => "\x1b[0;33m",
                    '7' => "\x1b[0;37m",
                    '8' => "\x1b[0;90m",
                    '9' => "\x1b[0;94m",
                    'a' => "\x1b[0;92m",
                    'b' => "\x1b[0;96m",
                    'c' => "\x1b[0;91m",
                    'd' => "\x1b[0;95m",
                    'e' => "\x1b[0;93m",
                    'f' => "\x1b[0;97m",
                    'k' => "",
                    'l' => "\x1b[1m",
                    'm' => "\x1b[9m",
                    'n' => "\x1b[4m",
                    'o' => "\x1b[3m",
                    'r' => {
                        self.ansi("\x1b[0m")?;
                        let base = self.base;
                        return self.ansi(base);
                    }
                    _ => {
                        self.out.write_char('§')?;
                        return self.out.write_char(c);
                    }
                };
                self.ansi(ansi)
            }
            State::Hex {
                digits,
                rgb,
                section: false,
            } => {
                if c == '§' {
                    self.state = State::Hex {
                        digits,
                        rgb,
                        section: true,
                    };
                    Ok(())
                } else {
                    self.state = State::Text;
                    self.out.write_char(c)
                }
            }
            State::Hex {
                digits,
                rgb,
                section: true,
            } => {
                let Some(digit) = c.to_digit(16) else {
                    self.state = State::Text;
                    return self.out.write_char(c);
                };
                let rgb = rgb << 4 | digit;
                let digits = digits.saturating_add(1);
                if digits < 6 {
                    self.state = State::Hex {
                        digits,
                        rgb,
                        section: false,
                    };
                    return Ok(());
                }
                self.state = State::Text;
                if self.color {
                    self.styled = true;
                    write!(
                        self.out,
                        "\x1b[0;38;2;{};{};{}m",
                        rgb >> 16,
                        (rgb >> 8) & 0xff,
                        rgb & 0xff
                    )?;
                }
                Ok(())
            }
        }
    }
}

impl<W: fmt::Write> fmt::Write for Codes<'_, W> {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        if self.keep {
            return self.out.write_str(s);
        }
        let mut rest = s;
        loop {
            if let State::Text = self.state {
                let Some((before, after)) = rest.split_once('§') else {
                    return self.out.write_str(rest);
                };
                self.out.write_str(before)?;
                rest = after;
                self.state = State::Section;
            }
            let mut chars = rest.chars();
            let Some(c) = chars.next() else {
                return Ok(());
            };
            rest = chars.as_str();
            self.code(c)?;
        }
    }
}

/// Whether log lines get colours.
fn color() -> bool {
    match std::env::var("HYBRID_COLOR").as_deref() {
        Ok("always") => {
            crate::terminal::enable_vt();
            return true;
        }
        Ok("never") => return false,
        _ => {}
    }
    let set = |name: &str| std::env::var(name).ok().filter(|v| !v.is_empty());
    if set("NO_COLOR").is_some() {
        return false;
    }
    // The common ways to ask for colours where the output is no terminal (a web panel that
    // reads a pipe, `docker logs` of a container without a terminal).
    if set("FORCE_COLOR").is_some_and(|v| v != "0" && v != "false")
        || set("CLICOLOR_FORCE").is_some_and(|v| v != "0")
    {
        crate::terminal::enable_vt();
        return true;
    }
    if set("TERM").as_deref() == Some("dumb") {
        return false;
    }
    // Pterodactyl and Pelican (Wings) give the server a terminal (`Tty` of the container) and
    // show its colours; `P_SERVER_UUID` also covers a panel setup that pipes the output.
    let console = std::io::stderr().is_terminal() || std::env::var_os("P_SERVER_UUID").is_some();
    console && crate::terminal::enable_vt()
}

/// Panics go through the logger (console and `latest.log`) with their thread, place and
/// message, and the backtrace when `RUST_BACKTRACE` asks for it. A panic while a log line is
/// written, or in the file's writer, uses the standard output of panics instead.
fn install_panic_hook() {
    let standard = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let thread = std::thread::current();
        // The file's writer cannot wait for itself.
        if IN_LOG.with(std::cell::Cell::get) || thread.name() == Some(logfile::WRITER_THREAD) {
            return standard(info);
        }
        let message = info
            .payload()
            .downcast_ref::<&str>()
            .copied()
            .or_else(|| info.payload().downcast_ref::<String>().map(String::as_str))
            .unwrap_or("Box<dyn Any>");
        let place = info
            .location()
            .map(|l| format!("{}:{}:{}", l.file(), l.line(), l.column()))
            .unwrap_or_default();
        let backtrace = std::backtrace::Backtrace::capture();
        let trace = match backtrace.status() {
            std::backtrace::BacktraceStatus::Captured => format!("\n{backtrace}"),
            _ => String::new(),
        };
        log::error!(
            "Thread '{}' panicked at {place}: {message}{trace}",
            thread.name().unwrap_or("unnamed")
        );
        log::logger().flush();
    }));
}

/// Installs the logger. The level comes from `HYBRID_LOG` (default `info`).
pub fn init() {
    let level = std::env::var("HYBRID_LOG")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(LevelFilter::Info);
    let logger = Box::leak(Box::new(ConsoleLogger {
        level,
        color: color(),
    }));
    if log::set_logger(logger).is_ok() {
        log::set_max_level(level);
        install_panic_hook();
    }
}

/// Also writes the log lines to `<dir>/logs/latest.log` from now on, after archiving the
/// previous one.
pub fn start_file(dir: &Path) {
    match logfile::start(dir) {
        Ok(file) => {
            let _ = FILE.set(file);
        }
        Err(e) => log::warn!("Cannot start the log file writer: {e}"),
    }
}

/// Leaves IP addresses out of every line from now on (`log-ips=false`).
pub fn hide_ips() {
    HIDE_IPS.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// Gives every log line from now on also to `tap` (once per process).
pub fn set_tap(tap: Tap) {
    let _ = TAP.set(tap);
}

/// Sends log lines through the console line editor from now on.
pub fn set_printer(printer: Printer) {
    *PRINTER.lock().unwrap_or_else(PoisonError::into_inner) = Some(printer);
}

/// Log lines go straight to stderr again; returns the line editor's printer.
pub fn take_printer() -> Option<Printer> {
    PRINTER
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A message through [`Codes`] in one piece and split at every character.
    fn render(message: &str, color: bool) -> String {
        let mut whole = String::new();
        let mut codes = Codes {
            out: &mut whole,
            color,
            keep: false,
            base: "",
            state: State::Text,
            styled: false,
        };
        let _ = codes.write_str(message);
        let mut split = String::new();
        let mut codes = Codes {
            out: &mut split,
            color,
            keep: false,
            base: "",
            state: State::Text,
            styled: false,
        };
        for c in message.chars() {
            let _ = codes.write_char(c);
        }
        assert_eq!(whole, split);
        whole
    }

    #[test]
    fn section_codes_become_terminal_colours() {
        assert_eq!(
            render("§2[P] §lbold§r plain §cred", true),
            "\x1b[0;32m[P] \x1b[1mbold\x1b[0m plain \x1b[0;91mred"
        );
        assert_eq!(render("§Aup §q", true), "\x1b[0;92mup §q");
    }

    #[test]
    fn hex_colours_become_true_colour() {
        assert_eq!(
            render("§x§a§b§c§d§e§fhex §x§1§2zz", true),
            "\x1b[0;38;2;171;205;239mhex zz"
        );
    }

    /// One log line at `level` with the time 01:02:03 and this test's thread name.
    fn line(level: Level, message: &str, color: bool) -> String {
        let mut out = String::new();
        let args = format_args!("{message}");
        let record = Record::builder().level(level).args(args).build();
        let _ = write_line(&mut out, color, 3723, &record);
        let thread = std::thread::current();
        out.replace(thread.name().unwrap_or("unnamed"), "T")
    }

    #[test]
    fn plain_lines_have_the_vanilla_format() {
        assert_eq!(
            line(Level::Info, "§aDone (1.000s)!§r For help", false),
            "[01:02:03] [T/INFO]: Done (1.000s)! For help\n"
        );
        assert_eq!(line(Level::Warn, "w", false), "[01:02:03] [T/WARN]: w\n");
    }

    #[test]
    fn coloured_lines_dim_the_prefix() {
        assert_eq!(
            line(Level::Info, "§aDone§r!", true),
            "\x1b[90m[01:02:03] [T/\x1b[0mINFO\x1b[90m]:\x1b[0m \x1b[0;92mDone\x1b[0m!\x1b[0m\n"
        );
        assert_eq!(
            line(Level::Warn, "w", true),
            "\x1b[90m[01:02:03] [T/\x1b[0m\x1b[33mWARN\x1b[90m]:\x1b[0m \x1b[33mw\x1b[0m\n"
        );
        assert_eq!(
            line(Level::Debug, "d", true),
            "\x1b[90m[01:02:03] [T/\x1b[0m\x1b[90mDEBUG\x1b[90m]:\x1b[0m \x1b[90md\x1b[0m\n"
        );
    }

    #[test]
    fn plugin_output_keeps_its_colours_without_control_characters() {
        let message = "\x1b[32mloaded\x1b[0m world\r\n\tat x\r\n\x1b[1;38;5;196mbad\x1b[2Kend\x1b[";
        assert_eq!(
            line(Level::Info, message, false),
            "[01:02:03] [T/INFO]: loaded world\n    \tat x\n    bad\\u{1b}[2Kend\\u{1b}[\n"
        );
        assert_eq!(
            line(Level::Info, "\x1b[32mok\x1b[0m", true),
            "\x1b[90m[01:02:03] [T/\x1b[0mINFO\x1b[90m]:\x1b[0m \x1b[0;32mok\x1b[0m\x1b[0m\n"
        );
    }

    #[test]
    fn the_control_socket_gets_colours_as_codes_only_when_there_are_any() {
        let coded = |message: &str| {
            let args = format_args!("{message}");
            let record = Record::builder().level(Level::Info).args(args).build();
            let mut plain = String::new();
            let _ = write_line(&mut plain, false, 3723, &record);
            coded_line(3723, &record, &plain)
                .map(|l| l.replace(std::thread::current().name().unwrap_or("unnamed"), "T"))
        };
        assert_eq!(coded("plain"), None);
        assert_eq!(
            coded("§aDone\x1b[31m red\x1b[0m"),
            Some("[01:02:03] [T/INFO]: §aDone§4 red§r".to_owned())
        );
    }

    #[test]
    fn codes_are_stripped_without_colours() {
        assert_eq!(
            render("§2[P] §lbold §x§a§b§c§d§e§fhex §rend", false),
            "[P] bold hex end"
        );
        assert_eq!(render("no codes", false), "no codes");
    }
}
