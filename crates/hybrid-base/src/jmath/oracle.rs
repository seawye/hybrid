//! Java's own `Math` results for the rare decisions that hinge on their last ulp (#300, see
//! [`super::UlpSensitiveSinCos`]).
//!
//! The JVM computes the intrinsic functions in a way that is not correctly rounded, so no own
//! implementation matches it everywhere. [`JavaMath`] asks a small helper JVM
//! (`HybridMath.java`) instead. The helper starts on the first question, answers over its
//! stdin/stdout and stops again after a minute without questions; answers are cached.

use hybrid_platform::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use hybrid_platform::time::{Duration, Instant};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};

use rustc_hash::FxHashMap;

/// A `java.lang.Math` function the JVM computes with an intrinsic (the others are exact here).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum JavaFn {
    Sin = 0,
    Cos = 1,
    Tan = 2,
    Tanh = 3,
    Exp = 4,
    Log = 5,
    Log10 = 6,
    /// `Math.pow(x, y)`.
    Pow = 7,
    Cbrt = 8,
}

/// Java's results of `Math` calls, where available.
pub trait MathOracle: Send + Sync + std::fmt::Debug {
    /// Java's results of `calls` (function, `x`, `y`; `y` only for [`JavaFn::Pow`]), in order,
    /// or `None` when it cannot answer.
    fn eval(&self, calls: &[(JavaFn, f64, f64)]) -> Option<Vec<f64>>;
}

/// `HybridMath.java` compiled (`javac --release 8 -g:none`).
const HELPER_CLASS: &[u8] = include_bytes!("HybridMath.class");

/// How long the helper JVM stays without questions before it stops.
const IDLE: Duration = Duration::from_secs(60);

/// Most answers kept; the cache starts over when full.
const CACHE: usize = 4096;

/// Most calls sent before their answers are read (2 KiB of answers).
const BATCH: usize = 256;

type Key = (JavaFn, u64, u64);

/// [`MathOracle`] backed by a helper JVM on the `java` binary given.
#[derive(Debug)]
pub struct JavaMath {
    java: PathBuf,
    state: Arc<Mutex<State>>,
}

#[derive(Debug, Default)]
struct State {
    helper: Option<Helper>,
    cache: FxHashMap<Key, f64>,
    last_use: Option<Instant>,
    /// Set once the helper failed: no further attempts.
    failed: bool,
}

#[derive(Debug)]
struct Helper {
    child: Child,
    stdin: ChildStdin,
    stdout: ChildStdout,
    /// The class directory, removed after the first answer (the JVM has loaded the class).
    class_dir: Option<PathBuf>,
}

impl Drop for Helper {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        if let Some(dir) = self.class_dir.take() {
            let _ = hybrid_platform::fs::remove_dir_all(dir);
        }
    }
}

impl JavaMath {
    /// An oracle on `java` (the `java` binary of a Java 8+ runtime). `None` off `x86_64`: the
    /// JVM's intrinsics differ between platforms (on `aarch64` in several percent of the
    /// arguments), and Vanilla on `x86_64` is the reference.
    pub fn new(java: &Path) -> Option<Self> {
        if !cfg!(target_arch = "x86_64") {
            return None;
        }
        Some(Self {
            java: java.to_owned(),
            state: Arc::default(),
        })
    }

    /// The `java` binary of `$HYBRID_JAVA_HOME`, `$JAVA_HOME` or the `PATH`, if any.
    pub fn find_java() -> Option<PathBuf> {
        let exe = format!("java{}", std::env::consts::EXE_SUFFIX);
        let homes = ["HYBRID_JAVA_HOME", "JAVA_HOME"]
            .into_iter()
            .filter_map(hybrid_platform::env::var_os)
            .map(|home| PathBuf::from(home).join("bin"));
        let path: Vec<PathBuf> = hybrid_platform::env::var_os("PATH")
            .map(|p| hybrid_platform::env::split_paths(&p).collect())
            .unwrap_or_default();
        homes
            .chain(path)
            .map(|dir| dir.join(&exe))
            .find(|java| java.is_file())
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Starts the helper and the watcher that stops it when idle.
    fn start(&self) -> std::io::Result<Helper> {
        let class_dir = private_dir()?;
        let spawned =
            hybrid_platform::fs::write(class_dir.join("HybridMath.class"), HELPER_CLASS)
                .and_then(|()| {
                    Command::new(&self.java)
                        .args([
                            "-Xint",
                            "-XX:+UseSerialGC",
                            "-Xmx4m",
                            "-Xss256k",
                            "-XX:-UsePerfData",
                            "-cp",
                        ])
                        .arg(&class_dir)
                        .arg("HybridMath")
                        .stdin(Stdio::piped())
                        .stdout(Stdio::piped())
                        .stderr(Stdio::null())
                        .spawn()
                });
        let mut child = match spawned {
            Ok(child) => child,
            Err(e) => {
                let _ = hybrid_platform::fs::remove_dir_all(&class_dir);
                return Err(e);
            }
        };
        let (Some(stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
            return Err(std::io::Error::other("helper without pipes"));
        };
        let state = Arc::downgrade(&self.state);
        hybrid_platform::thread::named("java-math-idle".to_owned())
            .spawn(move || stop_when_idle(&state))?;
        Ok(Helper {
            child,
            stdin,
            stdout,
            class_dir: Some(class_dir),
        })
    }

    fn ask(&self, state: &mut State, calls: &[Key]) -> std::io::Result<Vec<f64>> {
        if state.helper.is_none() {
            state.helper = Some(self.start()?);
        }
        let Some(helper) = state.helper.as_mut() else {
            return Err(std::io::Error::other("no helper"));
        };
        let mut results = Vec::with_capacity(calls.len());
        // In parts whose answers fit any pipe buffer: the helper never blocks on its output
        // while this side still writes.
        for part in calls.chunks(BATCH) {
            let mut request = Vec::with_capacity(part.len() * 17);
            for &(function, x, y) in part {
                request.push(function as u8);
                request.extend_from_slice(&x.to_be_bytes());
                request.extend_from_slice(&y.to_be_bytes());
            }
            helper.stdin.write_all(&request)?;
            helper.stdin.flush()?;
            let mut answer = vec![0; part.len() * 8];
            helper.stdout.read_exact(&mut answer)?;
            results.extend(
                answer
                    .as_chunks::<8>()
                    .0
                    .iter()
                    .map(|b| f64::from_be_bytes(*b)),
            );
        }
        if let Some(dir) = helper.class_dir.take() {
            let _ = hybrid_platform::fs::remove_dir_all(dir);
        }
        Ok(results)
    }
}

impl MathOracle for JavaMath {
    fn eval(&self, calls: &[(JavaFn, f64, f64)]) -> Option<Vec<f64>> {
        let keys: Vec<Key> = calls
            .iter()
            .map(|&(f, x, y)| (f, x.to_bits(), y.to_bits()))
            .collect();
        let mut state = self.lock();
        if let Some(cached) = keys
            .iter()
            .map(|k| state.cache.get(k).copied())
            .collect::<Option<Vec<f64>>>()
        {
            return Some(cached);
        }
        if state.failed {
            return None;
        }
        state.last_use = Some(hybrid_platform::time::now());
        match self.ask(&mut state, &keys) {
            Ok(answers) => {
                if state.cache.len() + keys.len() > CACHE {
                    state.cache.clear();
                }
                state
                    .cache
                    .extend(keys.into_iter().zip(answers.iter().copied()));
                Some(answers)
            }
            Err(e) => {
                state.helper = None;
                state.failed = true;
                log::warn!(
                    "Java's Math functions are not available ({} failed: {e}); a few blocks \
                     may differ from Vanilla",
                    self.java.display()
                );
                None
            }
        }
    }
}

/// Stops the helper once it had no question for [`IDLE`]; ends with it.
fn stop_when_idle(state: &Weak<Mutex<State>>) {
    loop {
        hybrid_platform::thread::sleep(IDLE / 4);
        let Some(state) = state.upgrade() else {
            return;
        };
        let mut state = state.lock().unwrap_or_else(PoisonError::into_inner);
        if state.helper.is_none() {
            return;
        }
        if state.last_use.is_none_or(|t| t.elapsed() >= IDLE) {
            state.helper = None;
            return;
        }
    }
}

/// A new directory only this process uses, for the helper's class file.
fn private_dir() -> std::io::Result<PathBuf> {
    let nanos = hybrid_platform::time::wall()
        .duration_since(hybrid_platform::time::UNIX_EPOCH)
        .map_or(0, |d| d.subsec_nanos());
    let dir = hybrid_platform::env::temp_dir().join(format!(
        "hybrid-math-{}-{nanos:09}",
        hybrid_platform::process::id()
    ));
    // `create_dir` fails when the path exists: nobody else's class is ever loaded.
    hybrid_platform::fs::create_dir(&dir)?;
    Ok(dir)
}
