/// Longest unterminated text held back so a secret split across reads is
/// still seen whole.
const LINE_CAP: usize = 8192;
const MASK: &str = "***";

/// Redacts secrets from streamed text, including across read boundaries.
///
/// Complete lines are released as soon as they are redacted. Text without a
/// newline is released only once it exceeds [`LINE_CAP`], keeping the last
/// `longest secret - 1` bytes back.
pub struct Redactor {
    secrets: Vec<String>,
    hold: usize,
    buffer: String,
}

impl Redactor {
    pub fn new(secrets: &[String]) -> Self {
        let mut secrets: Vec<String> = secrets.iter().filter(|s| !s.is_empty()).cloned().collect();
        secrets.sort_by_key(|s| std::cmp::Reverse(s.len()));
        let hold = secrets.first().map_or(0, |s| s.len().saturating_sub(1));
        Self {
            secrets,
            hold,
            buffer: String::new(),
        }
    }

    /// Masks every secret in `text` in one call, for short non-streamed text.
    pub fn redact(secrets: &[String], text: &str) -> String {
        Self::new(secrets).mask(text)
    }

    fn mask(&self, text: &str) -> String {
        self.secrets.iter().fold(text.to_string(), |text, secret| {
            text.replace(secret.as_str(), MASK)
        })
    }

    /// Adds decoded text and returns what is now safe to emit.
    pub fn push(&mut self, text: &str) -> Option<String> {
        self.buffer.push_str(text);
        self.buffer = self.mask(&self.buffer);
        let mut cut = self.buffer.rfind('\n').map_or(0, |index| index + 1);
        if cut == 0 && self.buffer.len() > LINE_CAP {
            cut = self.buffer.len().saturating_sub(self.hold);
            while !self.buffer.is_char_boundary(cut) {
                cut -= 1;
            }
        }
        if cut == 0 {
            return None;
        }
        let rest = self.buffer.split_off(cut);
        Some(std::mem::replace(&mut self.buffer, rest))
    }

    /// Releases whatever remains when the stream ends.
    pub fn finish(&mut self) -> Option<String> {
        let pending = std::mem::take(&mut self.buffer);
        let rest = self.mask(&pending);
        (!rest.is_empty()).then_some(rest)
    }
}
