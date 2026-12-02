// Copyright 2026 Zyvor AI Labs · https://zyvor.dev
// SPDX-License-Identifier: LicenseRef-Zyvor-Production-2.0

//! Small in-house line editor for the interactive shells.
//!
//! Replaces the former `rustyline` dependency (which pulled in the BSL-1.0
//! `clipboard-win` and `error-code` crates on Windows). Covers what GuestKit
//! uses: a prompt, single-line editing, history (up/down, load/save), Tab
//! completion through a [`Completer`], Ctrl-C and Ctrl-D, and a plain-stdin
//! fallback when stdin or stdout is not a terminal.
//!
//! The editing logic ([`LineBuffer`], [`History`], [`common_prefix`]) is pure
//! and unit tested. Terminal I/O uses `crossterm`. Limitation: a line longer
//! than the terminal width is not redrawn across wrapped rows.

use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use crossterm::terminal;
use std::io::{self, BufRead, IsTerminal, Write};
use std::path::Path;
use unicode_width::UnicodeWidthChar;

const MAX_HISTORY: usize = 1000;

/// A completion candidate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pair {
    pub display: String,
    pub replacement: String,
}

/// Errors returned by [`Editor::readline`] and history I/O.
#[derive(Debug)]
pub enum ReadlineError {
    /// Ctrl-C was pressed.
    Interrupted,
    /// Ctrl-D on an empty line, or end of input.
    Eof,
    Io(io::Error),
}

impl std::fmt::Display for ReadlineError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Interrupted => write!(f, "interrupted"),
            Self::Eof => write!(f, "end of input"),
            Self::Io(e) => write!(f, "{}", e),
        }
    }
}

impl std::error::Error for ReadlineError {}

impl From<io::Error> for ReadlineError {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}

pub type Result<T> = std::result::Result<T, ReadlineError>;

/// Tab-completion hook. `pos` is a byte offset into `line`; return the byte
/// offset where the replaced word starts and the candidates.
pub trait Completer {
    fn complete(&self, line: &str, pos: usize) -> Result<(usize, Vec<Pair>)>;
}

// ---------------------------------------------------------------------------
// Editing buffer
// ---------------------------------------------------------------------------

/// Single-line edit buffer; the cursor is a char index.
#[derive(Debug, Default, Clone)]
pub struct LineBuffer {
    chars: Vec<char>,
    pos: usize,
}

impl LineBuffer {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set(&mut self, s: &str) {
        self.chars = s.chars().collect();
        self.pos = self.chars.len();
    }

    pub fn text(&self) -> String {
        self.chars.iter().collect()
    }

    pub fn is_empty(&self) -> bool {
        self.chars.is_empty()
    }

    /// Cursor as a char index.
    pub fn pos(&self) -> usize {
        self.pos
    }

    /// Cursor as a byte offset into [`text`](Self::text).
    pub fn byte_pos(&self) -> usize {
        self.chars[..self.pos].iter().map(|c| c.len_utf8()).sum()
    }

    pub fn insert(&mut self, c: char) {
        self.chars.insert(self.pos, c);
        self.pos += 1;
    }

    pub fn backspace(&mut self) {
        if self.pos > 0 {
            self.pos -= 1;
            self.chars.remove(self.pos);
        }
    }

    pub fn delete(&mut self) {
        if self.pos < self.chars.len() {
            self.chars.remove(self.pos);
        }
    }

    pub fn left(&mut self) {
        self.pos = self.pos.saturating_sub(1);
    }

    pub fn right(&mut self) {
        if self.pos < self.chars.len() {
            self.pos += 1;
        }
    }

    pub fn home(&mut self) {
        self.pos = 0;
    }

    pub fn end(&mut self) {
        self.pos = self.chars.len();
    }

    fn word_start_before(&self) -> usize {
        let mut i = self.pos;
        while i > 0 && self.chars[i - 1].is_whitespace() {
            i -= 1;
        }
        while i > 0 && !self.chars[i - 1].is_whitespace() {
            i -= 1;
        }
        i
    }

    fn word_end_after(&self) -> usize {
        let mut i = self.pos;
        while i < self.chars.len() && self.chars[i].is_whitespace() {
            i += 1;
        }
        while i < self.chars.len() && !self.chars[i].is_whitespace() {
            i += 1;
        }
        i
    }

    pub fn word_left(&mut self) {
        self.pos = self.word_start_before();
    }

    pub fn word_right(&mut self) {
        self.pos = self.word_end_after();
    }

    /// Ctrl-W: delete the word before the cursor.
    pub fn delete_word_back(&mut self) {
        let start = self.word_start_before();
        self.chars.drain(start..self.pos);
        self.pos = start;
    }

    /// Ctrl-K: delete from the cursor to the end.
    pub fn kill_to_end(&mut self) {
        self.chars.truncate(self.pos);
    }

    /// Ctrl-U: delete from the start to the cursor.
    pub fn kill_to_start(&mut self) {
        self.chars.drain(..self.pos);
        self.pos = 0;
    }

    /// Ctrl-T: swap the characters around the cursor.
    pub fn transpose(&mut self) {
        let len = self.chars.len();
        if len < 2 || self.pos == 0 {
            return;
        }
        if self.pos == len {
            self.chars.swap(len - 2, len - 1);
        } else {
            self.chars.swap(self.pos - 1, self.pos);
            self.pos += 1;
        }
    }

    /// Replace the text from byte offset `start_byte` up to the cursor with
    /// `replacement`, leaving the cursor after it (used by completion).
    pub fn replace_from(&mut self, start_byte: usize, replacement: &str) {
        let mut b = 0;
        let mut start = self.chars.len();
        for (i, c) in self.chars.iter().enumerate() {
            if b >= start_byte {
                start = i;
                break;
            }
            b += c.len_utf8();
        }
        let start = start.min(self.pos);
        let tail: Vec<char> = self.chars.split_off(self.pos);
        self.chars.truncate(start);
        self.chars.extend(replacement.chars());
        self.pos = self.chars.len();
        self.chars.extend(tail);
    }
}

// ---------------------------------------------------------------------------
// History
// ---------------------------------------------------------------------------

/// Command history with an up/down browsing cursor.
#[derive(Debug, Default)]
pub struct History {
    entries: Vec<String>,
    /// Index while browsing; `None` when editing a fresh line.
    cursor: Option<usize>,
    /// The in-progress line saved when browsing starts.
    draft: String,
}

impl History {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn entries(&self) -> &[String] {
        &self.entries
    }

    /// Adds an entry; empty lines and immediate repeats are skipped.
    /// Returns whether it was added.
    pub fn add(&mut self, line: &str) -> bool {
        self.reset();
        if line.trim().is_empty() || self.entries.last().map(String::as_str) == Some(line) {
            return false;
        }
        self.entries.push(line.to_string());
        if self.entries.len() > MAX_HISTORY {
            let excess = self.entries.len() - MAX_HISTORY;
            self.entries.drain(..excess);
        }
        true
    }

    /// Stop browsing (called when a new line starts).
    pub fn reset(&mut self) {
        self.cursor = None;
        self.draft.clear();
    }

    /// Up arrow: older entry, given the current line text.
    pub fn prev(&mut self, current: &str) -> Option<&str> {
        let idx = match self.cursor {
            None => {
                if self.entries.is_empty() {
                    return None;
                }
                self.draft = current.to_string();
                self.entries.len() - 1
            }
            Some(0) => return None,
            Some(i) => i - 1,
        };
        self.cursor = Some(idx);
        Some(&self.entries[idx])
    }

    /// Down arrow: newer entry, or the saved draft past the newest.
    pub fn newer(&mut self) -> Option<&str> {
        let i = self.cursor?;
        if i + 1 < self.entries.len() {
            self.cursor = Some(i + 1);
            Some(&self.entries[i + 1])
        } else {
            self.cursor = None;
            Some(&self.draft)
        }
    }

    pub fn load(&mut self, path: &Path) -> io::Result<()> {
        let content = std::fs::read_to_string(path)?;
        for line in content.lines() {
            // tolerate the "#V2" header written by rustyline history files
            if line == "#V2" {
                continue;
            }
            self.add(line);
        }
        Ok(())
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        let mut out = String::new();
        for e in &self.entries {
            out.push_str(e);
            out.push('\n');
        }
        std::fs::write(path, out)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
        }
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// Longest common prefix of the candidates' replacements.
pub fn common_prefix(cands: &[Pair]) -> String {
    let Some(first) = cands.first() else {
        return String::new();
    };
    let mut prefix: Vec<char> = first.replacement.chars().collect();
    for c in &cands[1..] {
        let n = prefix
            .iter()
            .zip(c.replacement.chars())
            .take_while(|(a, b)| **a == *b)
            .count();
        prefix.truncate(n);
    }
    prefix.into_iter().collect()
}

// ---------------------------------------------------------------------------
// Editor
// ---------------------------------------------------------------------------

/// Line editor with history and optional completion.
#[derive(Default)]
pub struct Editor {
    history: History,
    completer: Option<Box<dyn Completer>>,
}

/// Restores cooked mode on drop, including on early return or panic.
struct RawGuard;

impl RawGuard {
    fn new() -> io::Result<Self> {
        terminal::enable_raw_mode()?;
        Ok(Self)
    }
}

impl Drop for RawGuard {
    fn drop(&mut self) {
        let _ = terminal::disable_raw_mode();
    }
}

enum Step {
    Continue,
    Done,
    Interrupt,
    Eof,
}

impl Editor {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set_completer<C: Completer + 'static>(&mut self, c: C) {
        self.completer = Some(Box::new(c));
    }

    pub fn history(&self) -> &[String] {
        self.history.entries()
    }

    pub fn add_history_entry(&mut self, line: &str) -> bool {
        self.history.add(line)
    }

    pub fn load_history(&mut self, path: &Path) -> Result<()> {
        Ok(self.history.load(path)?)
    }

    pub fn save_history(&self, path: &Path) -> Result<()> {
        Ok(self.history.save(path)?)
    }

    /// Read one line. Editing mode needs stdin and stdout to be terminals;
    /// otherwise the prompt is printed and a plain line is read from stdin.
    pub fn readline(&mut self, prompt: &str) -> Result<String> {
        if !(io::stdin().is_terminal() && io::stdout().is_terminal()) {
            return Self::readline_plain(prompt);
        }
        self.readline_tty(prompt)
    }

    fn readline_plain(prompt: &str) -> Result<String> {
        let mut out = io::stdout();
        write!(out, "{}", prompt)?;
        out.flush()?;
        let mut line = String::new();
        if io::stdin().lock().read_line(&mut line)? == 0 {
            return Err(ReadlineError::Eof);
        }
        while line.ends_with('\n') || line.ends_with('\r') {
            line.pop();
        }
        Ok(line)
    }

    fn readline_tty(&mut self, prompt: &str) -> Result<String> {
        let mut buf = LineBuffer::new();
        self.history.reset();
        let _guard = RawGuard::new()?;
        let mut out = io::stdout();
        redraw(&mut out, prompt, &buf)?;

        loop {
            let Event::Key(key) = event::read()? else {
                continue;
            };
            if key.kind == KeyEventKind::Release {
                continue;
            }
            let step = self.handle_key(key, &mut buf, &mut out)?;
            if !matches!(step, Step::Continue) {
                write!(out, "\r\n")?;
                out.flush()?;
                return match step {
                    Step::Done => Ok(buf.text()),
                    Step::Interrupt => Err(ReadlineError::Interrupted),
                    _ => Err(ReadlineError::Eof),
                };
            }
            redraw(&mut out, prompt, &buf)?;
        }
    }

    fn handle_key(
        &mut self,
        key: KeyEvent,
        buf: &mut LineBuffer,
        out: &mut impl Write,
    ) -> Result<Step> {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let alt = key.modifiers.contains(KeyModifiers::ALT);
        match key.code {
            KeyCode::Enter => return Ok(Step::Done),
            KeyCode::Char('c') if ctrl => return Ok(Step::Interrupt),
            KeyCode::Char('d') if ctrl => {
                if buf.is_empty() {
                    return Ok(Step::Eof);
                }
                buf.delete();
            }
            KeyCode::Char('j') | KeyCode::Char('m') if ctrl => return Ok(Step::Done),
            KeyCode::Char('a') if ctrl => buf.home(),
            KeyCode::Char('e') if ctrl => buf.end(),
            KeyCode::Char('b') if ctrl => buf.left(),
            KeyCode::Char('f') if ctrl => buf.right(),
            KeyCode::Char('k') if ctrl => buf.kill_to_end(),
            KeyCode::Char('u') if ctrl => buf.kill_to_start(),
            KeyCode::Char('w') if ctrl => buf.delete_word_back(),
            KeyCode::Char('t') if ctrl => buf.transpose(),
            KeyCode::Char('p') if ctrl => self.history_prev(buf),
            KeyCode::Char('n') if ctrl => self.history_next(buf),
            KeyCode::Char('l') if ctrl => write!(out, "\x1b[2J\x1b[1;1H")?,
            KeyCode::Char('b') if alt => buf.word_left(),
            KeyCode::Char('f') if alt => buf.word_right(),
            KeyCode::Char(c) if !ctrl && !alt => buf.insert(c),
            KeyCode::Backspace => buf.backspace(),
            KeyCode::Delete => buf.delete(),
            KeyCode::Left if ctrl || alt => buf.word_left(),
            KeyCode::Right if ctrl || alt => buf.word_right(),
            KeyCode::Left => buf.left(),
            KeyCode::Right => buf.right(),
            KeyCode::Home => buf.home(),
            KeyCode::End => buf.end(),
            KeyCode::Up => self.history_prev(buf),
            KeyCode::Down => self.history_next(buf),
            KeyCode::Tab => self.complete(buf, out)?,
            _ => {}
        }
        Ok(Step::Continue)
    }

    fn history_prev(&mut self, buf: &mut LineBuffer) {
        if let Some(s) = self.history.prev(&buf.text()) {
            let s = s.to_string();
            buf.set(&s);
        }
    }

    fn history_next(&mut self, buf: &mut LineBuffer) {
        if let Some(s) = self.history.newer() {
            let s = s.to_string();
            buf.set(&s);
        }
    }

    fn complete(&mut self, buf: &mut LineBuffer, out: &mut impl Write) -> Result<()> {
        let Some(completer) = &self.completer else {
            return Ok(());
        };
        let text = buf.text();
        let Ok((start, cands)) = completer.complete(&text, buf.byte_pos()) else {
            return Ok(());
        };
        match cands.len() {
            0 => {}
            1 => buf.replace_from(start, &cands[0].replacement),
            _ => {
                let prefix = common_prefix(&cands);
                let typed_len = buf.byte_pos().saturating_sub(start);
                if prefix.len() > typed_len {
                    buf.replace_from(start, &prefix);
                } else {
                    write!(out, "\r\n")?;
                    for c in &cands {
                        write!(out, "{}  ", c.display)?;
                    }
                    write!(out, "\r\n")?;
                }
            }
        }
        Ok(())
    }
}

/// Redraw the prompt and buffer on the current row and place the cursor.
fn redraw(out: &mut impl Write, prompt: &str, buf: &LineBuffer) -> io::Result<()> {
    let tail_width: usize = buf.chars[buf.pos..]
        .iter()
        .map(|c| c.width().unwrap_or(0))
        .sum();
    write!(out, "\r{}{}\x1b[K", prompt, buf.text())?;
    if tail_width > 0 {
        write!(out, "\x1b[{}D", tail_width)?;
    }
    out.flush()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn buf(s: &str) -> LineBuffer {
        let mut b = LineBuffer::new();
        b.set(s);
        b
    }

    #[test]
    fn insert_and_cursor_moves() {
        let mut b = LineBuffer::new();
        for c in "helo".chars() {
            b.insert(c);
        }
        b.left();
        b.insert('l');
        assert_eq!(b.text(), "hello");
        assert_eq!(b.pos(), 4);
        b.home();
        assert_eq!(b.pos(), 0);
        b.left();
        assert_eq!(b.pos(), 0);
        b.end();
        b.right();
        assert_eq!(b.pos(), 5);
    }

    #[test]
    fn backspace_and_delete() {
        let mut b = buf("abc");
        b.backspace();
        assert_eq!(b.text(), "ab");
        b.home();
        b.backspace();
        assert_eq!(b.text(), "ab");
        b.delete();
        assert_eq!(b.text(), "b");
        b.end();
        b.delete();
        assert_eq!(b.text(), "b");
    }

    #[test]
    fn kill_commands() {
        let mut b = buf("one two three");
        b.delete_word_back();
        assert_eq!(b.text(), "one two ");
        b.delete_word_back();
        assert_eq!(b.text(), "one ");
        b.home();
        b.right();
        b.kill_to_end();
        assert_eq!(b.text(), "o");
        let mut b = buf("abcdef");
        b.left();
        b.left();
        b.kill_to_start();
        assert_eq!(b.text(), "ef");
        assert_eq!(b.pos(), 0);
    }

    #[test]
    fn word_motion() {
        let mut b = buf("ls  -la /etc");
        b.word_left();
        assert_eq!(b.pos(), 8);
        b.word_left();
        assert_eq!(b.pos(), 4);
        b.word_right();
        assert_eq!(b.pos(), 7);
        b.home();
        b.word_right();
        assert_eq!(b.pos(), 2);
    }

    #[test]
    fn transpose() {
        let mut b = buf("ab");
        b.transpose();
        assert_eq!(b.text(), "ba");
        let mut b = buf("abc");
        b.home();
        b.right();
        b.transpose();
        assert_eq!(b.text(), "bac");
        assert_eq!(b.pos(), 2);
    }

    #[test]
    fn multibyte_positions() {
        let mut b = buf("é日x");
        assert_eq!(b.byte_pos(), 6);
        b.left();
        assert_eq!(b.byte_pos(), 5);
        b.left();
        assert_eq!(b.byte_pos(), 2);
        b.backspace();
        assert_eq!(b.text(), "日x");
    }

    #[test]
    fn replace_from_for_completion() {
        let mut b = buf("cat /et");
        b.replace_from(4, "/etc/");
        assert_eq!(b.text(), "cat /etc/");
        assert_eq!(b.pos(), 9);
        // text after the cursor is preserved
        let mut b = buf("ls pa tail");
        b.home();
        for _ in 0..5 {
            b.right();
        }
        b.replace_from(3, "packages");
        assert_eq!(b.text(), "ls packages tail");
        assert_eq!(b.pos(), 11);
        // multibyte prefix
        let mut b = buf("é pa");
        b.replace_from(3, "packages");
        assert_eq!(b.text(), "é packages");
    }

    #[test]
    fn history_browse_and_draft() {
        let mut h = History::new();
        assert!(h.add("one"));
        assert!(h.add("two"));
        assert_eq!(h.prev("dra"), Some("two"));
        assert_eq!(h.prev("x"), Some("one"));
        assert_eq!(h.prev("x"), None);
        assert_eq!(h.newer(), Some("two"));
        assert_eq!(h.newer(), Some("dra"));
        assert_eq!(h.newer(), None);
    }

    #[test]
    fn history_empty_and_dups() {
        let mut h = History::new();
        assert_eq!(h.prev("x"), None);
        assert!(!h.add("  "));
        assert!(h.add("a"));
        assert!(!h.add("a"));
        assert!(h.add("b"));
        assert!(h.add("a"));
        assert_eq!(h.entries(), ["a", "b", "a"]);
    }

    #[test]
    fn history_cap() {
        let mut h = History::new();
        for i in 0..MAX_HISTORY + 5 {
            h.add(&format!("cmd{}", i));
        }
        assert_eq!(h.entries().len(), MAX_HISTORY);
        assert_eq!(h.entries()[0], "cmd5");
    }

    #[test]
    fn history_roundtrip_and_v2_header() {
        let dir = std::env::temp_dir().join(format!("gk-readline-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("h");
        let mut h = History::new();
        h.add("ls /");
        h.add("cat /etc/os-release");
        h.save(&p).unwrap();
        let mut h2 = History::new();
        h2.load(&p).unwrap();
        assert_eq!(h2.entries(), h.entries());
        std::fs::write(&p, "#V2\nfoo\nbar\n").unwrap();
        let mut h3 = History::new();
        h3.load(&p).unwrap();
        assert_eq!(h3.entries(), ["foo", "bar"]);
        assert!(History::new().load(&dir.join("missing")).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn pair(s: &str) -> Pair {
        Pair {
            display: s.into(),
            replacement: s.into(),
        }
    }

    #[test]
    fn common_prefix_cases() {
        assert_eq!(common_prefix(&[]), "");
        assert_eq!(common_prefix(&[pair("mount")]), "mount");
        assert_eq!(common_prefix(&[pair("mount"), pair("mounts")]), "mount");
        assert_eq!(common_prefix(&[pair("ls"), pair("cat")]), "");
    }

    #[test]
    fn redraw_output() {
        let mut out = Vec::new();
        let mut b = buf("abc");
        b.left();
        redraw(&mut out, "> ", &b).unwrap();
        assert_eq!(String::from_utf8(out).unwrap(), "\r> abc\x1b[K\x1b[1D");
    }

    struct Fixed;
    impl Completer for Fixed {
        fn complete(&self, _l: &str, _p: usize) -> Result<(usize, Vec<Pair>)> {
            Ok((0, vec![pair("mount"), pair("mounts")]))
        }
    }

    #[test]
    fn tab_extends_to_common_prefix_then_lists() {
        let mut ed = Editor::new();
        ed.set_completer(Fixed);
        let mut b = buf("mo");
        let mut out = Vec::new();
        ed.complete(&mut b, &mut out).unwrap();
        assert_eq!(b.text(), "mount");
        assert!(out.is_empty());
        ed.complete(&mut b, &mut out).unwrap();
        let s = String::from_utf8(out).unwrap();
        assert!(s.contains("mount") && s.contains("mounts"));
    }
}
