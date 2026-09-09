//! Hand-rolled synchronous rotating file writer (`../DESIGN.md`'s "no
//! `tracing-appender`" decision). A [`RotatingWriter`] is a cheap
//! `Arc`-backed handle: every clone shares the same underlying file state,
//! so it can be handed to `tracing_subscriber::fmt::Layer::with_writer`
//! directly (it implements [`MakeWriter`]).
//!
//! Failure handling (advisor-required, non-negotiable): any I/O error —
//! full disk, permission denied, path unavailable — is swallowed silently
//! and permanently disables further writes on this writer for the rest of
//! the process's life. No retry, no panic, no propagated `io::Error` into
//! the caller (`io::Write::write` always reports success even when the
//! write was actually dropped, matching the "logging must never take down
//! the dashboard" requirement).

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use tracing_subscriber::fmt::MakeWriter;

struct WriterState {
    file: Option<File>,
    size: u64,
}

struct Inner {
    path: PathBuf,
    max_bytes: u64,
    /// Total files on disk including the live one — e.g. 3 means
    /// `agentgrid.log`, `agentgrid.log.1`, `agentgrid.log.2`.
    max_files: usize,
    disabled: AtomicBool,
    state: Mutex<WriterState>,
}

/// A synchronous, size-capped, rotating file sink. See the module doc for
/// the failure-handling contract.
#[derive(Clone)]
pub struct RotatingWriter {
    inner: Arc<Inner>,
}

impl RotatingWriter {
    /// Opens (or creates) `path` for appending. Never fails outwardly: an
    /// open failure disables the writer from the start rather than
    /// propagating an error the caller would have to handle specially.
    pub fn new(path: PathBuf, max_bytes: u64, max_files: usize) -> Self {
        assert!(max_files >= 1, "a rotating writer needs at least one file");
        let writer = Self {
            inner: Arc::new(Inner {
                path,
                max_bytes,
                max_files,
                disabled: AtomicBool::new(false),
                state: Mutex::new(WriterState {
                    file: None,
                    size: 0,
                }),
            }),
        };
        writer.open_or_disable();
        writer
    }

    /// `true` once this writer has hit an I/O error and stopped writing.
    pub fn is_disabled(&self) -> bool {
        self.inner.disabled.load(Ordering::Relaxed)
    }

    fn open_or_disable(&self) {
        match Self::open_append(&self.inner.path) {
            Ok((file, size)) => {
                let mut state = self.lock_state();
                state.file = Some(file);
                state.size = size;
            }
            Err(_) => self.disable(),
        }
    }

    fn open_append(path: &Path) -> io::Result<(File, u64)> {
        let file = OpenOptions::new().create(true).append(true).open(path)?;
        let size = file.metadata()?.len();
        Ok((file, size))
    }

    fn lock_state(&self) -> std::sync::MutexGuard<'_, WriterState> {
        match self.inner.state.lock() {
            Ok(guard) => guard,
            // A prior panic while holding this lock cannot happen (no logic
            // here can panic besides an allocation failure), but recovering
            // rather than propagating keeps a poisoned lock from taking the
            // whole dashboard down over a logging internal.
            Err(poisoned) => poisoned.into_inner(),
        }
    }

    fn disable(&self) {
        self.inner.disabled.store(true, Ordering::Relaxed);
        let mut state = self.lock_state();
        state.file = None;
    }

    fn numbered_path(&self, n: usize) -> PathBuf {
        if n == 0 {
            self.inner.path.clone()
        } else {
            let mut name = self.inner.path.clone().into_os_string();
            name.push(format!(".{n}"));
            PathBuf::from(name)
        }
    }

    /// Rolls `path` -> `.1` -> `.2` -> ... , dropping whatever was in the
    /// oldest slot, then leaves `path` free for a fresh file. Best-effort:
    /// a failed rename/remove here still falls through to opening a fresh
    /// base file, since a lost rotation is far less harmful than losing all
    /// future logging over one filesystem hiccup.
    fn rotate_locked(&self, state: &mut WriterState) -> io::Result<()> {
        state.file = None;
        if self.inner.max_files > 1 {
            let oldest = self.numbered_path(self.inner.max_files - 1);
            let _ = fs::remove_file(&oldest);
            for n in (1..self.inner.max_files - 1).rev() {
                let from = self.numbered_path(n);
                let to = self.numbered_path(n + 1);
                let _ = fs::rename(&from, &to);
            }
            let _ = fs::rename(&self.inner.path, self.numbered_path(1));
        } else {
            let _ = fs::remove_file(&self.inner.path);
        }
        let (file, size) = Self::open_append(&self.inner.path)?;
        state.file = Some(file);
        state.size = size;
        Ok(())
    }

    fn write_locked(&self, state: &mut WriterState, buf: &[u8]) -> io::Result<()> {
        if state.file.is_none() {
            let (file, size) = Self::open_append(&self.inner.path)?;
            state.file = Some(file);
            state.size = size;
        }
        let needed = buf.len() as u64 + 1; // + the newline this writer adds
        if state.size > 0 && state.size + needed > self.inner.max_bytes {
            self.rotate_locked(state)?;
        }
        let file = state.file.as_mut().expect("file opened above");
        file.write_all(buf)?;
        file.write_all(b"\n")?;
        file.flush()?;
        state.size += needed;
        Ok(())
    }

    /// Writes one record. Never returns an error to the caller (see module
    /// doc): a failure disables the writer permanently instead.
    fn write_record(&self, buf: &[u8]) {
        if self.is_disabled() {
            return;
        }
        let mut state = self.lock_state();
        if let Err(_err) = self.write_locked(&mut state, buf) {
            drop(state);
            self.disable();
        }
    }
}

impl Write for RotatingWriter {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        // Sync write on the caller's own task (`../DESIGN.md`'s accepted
        // tradeoff): Tier A volume makes this noise, but under Tier B raw
        // capture with a slow/contended disk this can measurably stall the
        // event-processing task that produced this line. Accepted
        // deliberately — a channel to a dedicated writer task would
        // reintroduce the "buffered lines lost on abnormal exit" failure
        // mode this synchronous design exists to avoid.
        self.write_record(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        // write_record already flushes after every write; nothing buffered
        // here to flush independently.
        Ok(())
    }
}

impl<'a> MakeWriter<'a> for RotatingWriter {
    type Writer = RotatingWriter;

    fn make_writer(&'a self) -> Self::Writer {
        self.clone()
    }
}

#[cfg(test)]
#[path = "writer_tests.rs"]
mod tests;
