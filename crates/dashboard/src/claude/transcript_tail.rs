//! Reading forward over an append-only file and detecting that it was
//! rewritten out from under us — `tasks/2026-09-16-session-metadata/
//! design.md`'s "Placement" section, mechanism (a).
//!
//! This is a question about bytes, not about Claude, JSON, or sessions:
//! [`TranscriptTailer`] knows nothing about transcript lines' content, only
//! that a file grows by having lines appended to it, and that the file at a
//! given path can be replaced by a different one underneath an open lease on
//! its previous content. Keeping this separate from [`super::transcript_decode`]
//! is what makes rewrite recovery testable against arbitrary bytes, with no
//! session or JSON fixture required (see `transcript_tail_tests.rs`).
//!
//! Compaction was a live open question when this module was designed
//! (design.md's "Verified facts": "unverified — `/compact` could not be
//! driven in the spike"). Since verified against a real twice-compacted
//! transcript: compaction *appends* — it writes an `isCompactSummary` line
//! (`type: "user"`, which `transcript_decode` already ignores) and
//! continues the same file; a 2631-line, twice-compacted transcript still
//! carried all 108 pre-compaction assistant messages, and no `message.id`
//! spanned a compaction boundary. So this module's rewrite detection
//! (inode change or size regression) is not compaction's own recovery path
//! — it exists for other causes (an external process replacing or
//! truncating the file) and defends against those, not against anything
//! compaction has been observed to do.
//!
//! CONTRACT: TranscriptTailer (design.md "Placement", rule 3's "idempotent
//! by construction" claim, acceptance criterion 4)
//!
//! GUARANTEES:
//!   - `poll()` returns every complete (newline-terminated) line appended
//!     since the last successful `poll()`, in order.
//!   - A rewrite — the file's inode changed, or its length is now shorter
//!     than what was already read — is detected before reading, and `poll()`
//!     reports it (`PollResult::rewritten`) instead of silently splicing old
//!     and new content together. On a detected rewrite, the returned lines
//!     are the *entire current file from byte zero*, not a delta — the
//!     caller must discard any fold state built from the previous instance
//!     of this file before applying them.
//!   - Bytes that don't yet end in a newline are buffered internally and
//!     completed (or resynced away) on a later `poll()`, never returned as a
//!     partial line.
//!
//! EXPECTS:
//!   - Nothing about the file's content; it is read as opaque bytes.
//!
//! FAILURE BEHAVIOR:
//!   - Any I/O error (including "file does not exist yet" — a real race:
//!     `SubagentStart`'s hook can fire before Claude has created the child's
//!     transcript file on disk) is returned to the caller, which treats it
//!     as "nothing new this poll" (see `transcript_state.rs`). This module
//!     itself neither retries nor swallows the error — that policy belongs
//!     to the caller, which has the context to log or ignore it.
//!
//! DOES NOT:
//!   - Parse a line's content, know what a "message" or "session" is, or
//!     retain more than one pending partial line's worth of bytes.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::os::unix::fs::MetadataExt;
use std::path::PathBuf;

/// What one [`TranscriptTailer::poll`] call found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PollResult {
    /// `true` when a rewrite (inode change or size regression) was detected
    /// this call. `lines` is then the whole current file, not a delta — see
    /// the module CONTRACT.
    pub(crate) rewritten: bool,
    pub(crate) lines: Vec<String>,
}

/// Tracks one file's read position and identity across polls. One instance
/// per transcript file the Claude adapter is watching (a top-level session's
/// own transcript, or one subagent's).
#[derive(Debug)]
pub(crate) struct TranscriptTailer {
    path: PathBuf,
    offset: u64,
    inode: Option<u64>,
    /// Bytes read past the last complete newline, carried to the next poll.
    /// Never contains a `\n`: draining stops at (and consumes) every `\n`
    /// found.
    pending: Vec<u8>,
}

impl TranscriptTailer {
    pub(crate) fn new(path: PathBuf) -> Self {
        Self {
            path,
            offset: 0,
            inode: None,
            pending: Vec::new(),
        }
    }

    /// Reads forward from the last offset, resyncing from byte zero first if
    /// the file was rewritten underneath us. See the module CONTRACT.
    pub(crate) fn poll(&mut self) -> io::Result<PollResult> {
        let mut file = File::open(&self.path)?;
        let metadata = file.metadata()?;
        let current_inode = metadata.ino();
        let current_len = metadata.len();

        let rewritten = match self.inode {
            Some(previous_inode) => current_inode != previous_inode || current_len < self.offset,
            None => false,
        };
        if rewritten {
            self.offset = 0;
            self.pending.clear();
        }
        self.inode = Some(current_inode);

        file.seek(SeekFrom::Start(self.offset))?;
        let mut buf = Vec::new();
        file.read_to_end(&mut buf)?;
        self.offset += buf.len() as u64;
        self.pending.extend_from_slice(&buf);

        let mut lines = Vec::new();
        while let Some(newline_at) = self.pending.iter().position(|&byte| byte == b'\n') {
            let line_bytes: Vec<u8> = self.pending.drain(..=newline_at).collect();
            // Drop the trailing newline itself; splitting on a single-byte
            // ASCII delimiter never lands mid-multi-byte-UTF-8-character, so
            // this can't corrupt a code point the way a fixed-size byte
            // chunk boundary could.
            lines.push(String::from_utf8_lossy(&line_bytes[..line_bytes.len() - 1]).into_owned());
        }

        Ok(PollResult { rewritten, lines })
    }
}

#[cfg(test)]
#[path = "transcript_tail_tests.rs"]
mod tests;
