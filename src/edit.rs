//! The message composer's text editing: a string, a cursor and the keys a
//! terminal user expects (readline-style chords included). Drawing wraps the
//! text into rows with `rows` so the caret can be placed on the right one.
use starcore::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

#[derive(Default)]
pub struct Editor {
    pub text: String,
    /// Byte offset, always on a char boundary.
    pub cursor: usize,
}

pub enum Action {
    Handled,
    Send,
    Cancel,
    /// Not an editing key: let commands and focus handling see it.
    Pass,
}

impl Editor {
    pub fn clear(&mut self) {
        self.text.clear();
        self.cursor = 0;
    }
    pub fn insert(&mut self, s: &str) {
        let s = s.replace("\r\n", "\n").replace('\r', "\n");
        self.text.insert_str(self.cursor, &s);
        self.cursor += s.len();
    }
    fn prev(&self, at: usize) -> usize {
        self.text[..at].char_indices().next_back().map_or(0, |(i, _)| i)
    }
    fn next(&self, at: usize) -> usize {
        self.text[at..].chars().next().map_or(at, |c| at + c.len_utf8())
    }
    fn word_left(&self) -> usize {
        let before = &self.text[..self.cursor];
        let trimmed = before.trim_end_matches(|c: char| c.is_whitespace());
        trimmed
            .char_indices()
            .rev()
            .find(|(_, c)| c.is_whitespace())
            .map_or(0, |(i, c)| i + c.len_utf8())
    }
    fn word_right(&self) -> usize {
        let after = &self.text[self.cursor..];
        let skip = after.len() - after.trim_start_matches(|c: char| c.is_whitespace()).len();
        let rest = &after[skip..];
        let word = rest.find(char::is_whitespace).unwrap_or(rest.len());
        self.cursor + skip + word
    }
    fn line_start(&self) -> usize {
        self.text[..self.cursor].rfind('\n').map_or(0, |i| i + 1)
    }
    fn line_end(&self) -> usize {
        self.text[self.cursor..].find('\n').map_or(self.text.len(), |i| self.cursor + i)
    }
    fn delete(&mut self, from: usize, to: usize) {
        let (a, b) = (from.min(to), from.max(to));
        self.text.replace_range(a..b, "");
        self.cursor = a;
    }
    /// Move to the same column on the previous or next line.
    fn vertical(&mut self, down: bool) -> bool {
        let start = self.line_start();
        let column = self.text[start..self.cursor].chars().count();
        let target = if down {
            let end = self.line_end();
            if end >= self.text.len() {
                return false;
            }
            end + 1
        } else {
            if start == 0 {
                return false;
            }
            self.text[..start - 1].rfind('\n').map_or(0, |i| i + 1)
        };
        let line_end = self.text[target..].find('\n').map_or(self.text.len(), |i| target + i);
        self.cursor = self.text[target..line_end]
            .char_indices()
            .nth(column)
            .map_or(line_end, |(i, _)| target + i);
        true
    }

    pub fn key(&mut self, key: KeyEvent) -> Action {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let alt = key.modifiers.contains(KeyModifiers::ALT);
        let shift = key.modifiers.contains(KeyModifiers::SHIFT);
        match key.code {
            KeyCode::Enter if alt || shift => self.insert("\n"),
            KeyCode::Char('j') if ctrl => self.insert("\n"),
            KeyCode::Enter => return Action::Send,
            KeyCode::Esc => return Action::Cancel,
            KeyCode::Backspace if ctrl || alt => self.delete(self.word_left(), self.cursor),
            KeyCode::Char('w') if ctrl => self.delete(self.word_left(), self.cursor),
            KeyCode::Char('h') if ctrl => self.delete(self.prev(self.cursor), self.cursor),
            KeyCode::Backspace => self.delete(self.prev(self.cursor), self.cursor),
            KeyCode::Delete if ctrl || alt => self.delete(self.cursor, self.word_right()),
            KeyCode::Char('d') if alt => self.delete(self.cursor, self.word_right()),
            KeyCode::Delete => self.delete(self.cursor, self.next(self.cursor)),
            KeyCode::Char('d') if ctrl => self.delete(self.cursor, self.next(self.cursor)),
            KeyCode::Left if ctrl || alt => self.cursor = self.word_left(),
            KeyCode::Char('b') if alt => self.cursor = self.word_left(),
            KeyCode::Right if ctrl || alt => self.cursor = self.word_right(),
            KeyCode::Char('f') if alt => self.cursor = self.word_right(),
            KeyCode::Left => self.cursor = self.prev(self.cursor),
            KeyCode::Char('b') if ctrl => self.cursor = self.prev(self.cursor),
            KeyCode::Right => self.cursor = self.next(self.cursor),
            KeyCode::Char('f') if ctrl => self.cursor = self.next(self.cursor),
            KeyCode::Home => self.cursor = self.line_start(),
            KeyCode::Char('a') if ctrl => self.cursor = self.line_start(),
            KeyCode::End => self.cursor = self.line_end(),
            KeyCode::Char('e') if ctrl => self.cursor = self.line_end(),
            KeyCode::Char('u') if ctrl => self.delete(self.line_start(), self.cursor),
            KeyCode::Char('k') if ctrl => self.delete(self.cursor, self.line_end()),
            KeyCode::Up | KeyCode::Down if !ctrl && !alt => {
                if !self.vertical(key.code == KeyCode::Down) {
                    return Action::Pass;
                }
            }
            KeyCode::Char(c) if !ctrl && !alt => {
                let mut buf = [0; 4];
                self.insert(c.encode_utf8(&mut buf));
            }
            _ => return Action::Pass,
        }
        Action::Handled
    }
}

/// Wrap text into rows of at most `max` chars, preferring spaces. Each row is
/// a byte range of `text`; a row's trailing space stays on it, and newlines
/// sit between rows.
pub fn rows(text: &str, max: usize) -> Vec<(usize, usize)> {
    let max = max.max(4);
    let mut out = vec![];
    let mut base = 0;
    for line in text.split('\n') {
        let mut start = 0;
        loop {
            let rest = &line[start..];
            let Some((cut, _)) = rest.char_indices().nth(max) else {
                out.push((base + start, base + line.len()));
                break;
            };
            let end = rest[..cut]
                .rfind(' ')
                .filter(|&i| i > 0)
                .map_or(cut, |i| i + 1);
            out.push((base + start, base + start + end));
            start += end;
        }
        base += line.len() + 1;
    }
    out
}

/// The text wrapped into rows that `fits` accepts, breaking after spaces
/// where it can. A row's trailing space is not measured.
pub fn rows_fit(text: &str, fits: impl Fn(&str) -> bool) -> Vec<(usize, usize)> {
    let mut out = vec![];
    let mut base = 0;
    for line in text.split('\n') {
        let mut start = 0;
        loop {
            let rest = &line[start..];
            if fits(rest.trim_end_matches(' ')) {
                out.push((base + start, base + line.len()));
                break;
            }
            // The longest prefix that fits, by binary search; at least one char.
            let bounds: Vec<usize> = rest.char_indices().map(|(i, _)| i).skip(1).chain([rest.len()]).collect();
            let (mut lo, mut hi) = (0, bounds.len() - 1);
            while lo < hi {
                let mid = (lo + hi).div_ceil(2);
                if fits(rest[..bounds[mid]].trim_end_matches(' ')) {
                    lo = mid;
                } else {
                    hi = mid - 1;
                }
            }
            let cut = bounds[lo];
            let end = if rest[cut..].starts_with(' ') {
                cut + 1
            } else {
                rest[..cut].rfind(' ').filter(|&i| i > 0).map_or(cut, |i| i + 1)
            };
            out.push((base + start, base + start + end));
            start += end;
        }
        base += line.len() + 1;
    }
    out
}

/// The row holding the cursor and the cursor's byte offset within it.
pub fn caret(rows: &[(usize, usize)], text: &str, cursor: usize) -> (usize, usize) {
    for (i, &(start, end)) in rows.iter().enumerate() {
        let last_of_line = rows.get(i + 1).is_none_or(|&(next, _)| next != end) || end == text.len();
        if cursor >= start && (cursor < end || (cursor == end && last_of_line)) {
            return (i, cursor - start);
        }
    }
    let last = rows.len().saturating_sub(1);
    (last, cursor.saturating_sub(rows.get(last).map_or(0, |r| r.0)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use starcore::crossterm::event::KeyEvent;

    fn press(e: &mut Editor, code: KeyCode, m: KeyModifiers) {
        e.key(KeyEvent::new(code, m));
    }

    #[test]
    fn edits_and_moves() {
        let mut e = Editor::default();
        for c in "héllo world".chars() {
            press(&mut e, KeyCode::Char(c), KeyModifiers::NONE);
        }
        press(&mut e, KeyCode::Backspace, KeyModifiers::CONTROL);
        assert_eq!(e.text, "héllo ");
        press(&mut e, KeyCode::Left, KeyModifiers::NONE);
        press(&mut e, KeyCode::Left, KeyModifiers::NONE);
        press(&mut e, KeyCode::Backspace, KeyModifiers::NONE);
        assert_eq!(e.text, "hélo ");
        press(&mut e, KeyCode::Enter, KeyModifiers::ALT);
        press(&mut e, KeyCode::Char('x'), KeyModifiers::NONE);
        assert_eq!(e.text, "hél\nxo ");
        press(&mut e, KeyCode::Up, KeyModifiers::NONE);
        assert_eq!(e.cursor, 1);
        press(&mut e, KeyCode::Char('e'), KeyModifiers::CONTROL);
        assert_eq!(e.cursor, "hél".len());
    }

    #[test]
    fn wraps_by_measure() {
        let fits = |t: &str| t.chars().count() <= 8;
        assert_eq!(rows_fit("hello world again", fits), vec![(0, 6), (6, 12), (12, 17)]);
        assert_eq!(rows_fit("abcdefghijkl", fits), vec![(0, 8), (8, 12)]);
        assert_eq!(rows_fit("a\nb", fits), vec![(0, 1), (2, 3)]);
        assert_eq!(rows_fit("", fits), vec![(0, 0)]);
    }

    #[test]
    fn wraps_and_finds_caret() {
        let text = "one two three\nfour";
        let r = rows(text, 8);
        let parts: Vec<_> = r.iter().map(|&(a, b)| &text[a..b]).collect();
        assert_eq!(parts, ["one two ", "three", "four"]);
        assert_eq!(caret(&r, text, 8), (1, 0));
        assert_eq!(caret(&r, text, 13), (1, 5));
        assert_eq!(caret(&r, text, text.len()), (2, 4));
        assert_eq!(caret(&rows("", 8), "", 0), (0, 0));
    }
}
