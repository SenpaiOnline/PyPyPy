pub(crate) const MAX_OUTPUT_LINES: usize = 10_000;
const HIGH_WATER_LINES: usize = 11_000;
const MAX_OUTPUT_BYTES: usize = 2 * 1024 * 1024;
const HIGH_WATER_BYTES: usize = MAX_OUTPUT_BYTES + 256 * 1024;
const TRUNCATION_NOTICE: &str = "[... older output truncated ...]\n";

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum AppendOutcome {
    NoChange,
    Appended,
    Compacted,
}

#[derive(Debug)]
pub(crate) struct OutputBuffer {
    text: String,
    body_newlines: usize,
    truncated: bool,
    max_lines: usize,
    high_water_lines: usize,
    max_bytes: usize,
    high_water_bytes: usize,
}

impl Default for OutputBuffer {
    fn default() -> Self {
        Self::new()
    }
}

impl OutputBuffer {
    pub(crate) fn new() -> Self {
        Self::with_limits(
            MAX_OUTPUT_LINES,
            HIGH_WATER_LINES,
            MAX_OUTPUT_BYTES,
            HIGH_WATER_BYTES,
        )
    }

    fn with_limits(
        max_lines: usize,
        high_water_lines: usize,
        max_bytes: usize,
        high_water_bytes: usize,
    ) -> Self {
        Self {
            text: String::new(),
            body_newlines: 0,
            truncated: false,
            max_lines,
            high_water_lines,
            max_bytes,
            high_water_bytes,
        }
    }

    pub(crate) fn push(&mut self, chunk: &str) -> AppendOutcome {
        if chunk.is_empty() {
            return AppendOutcome::NoChange;
        }

        if chunk.len() > self.max_bytes {
            let start = tail_start_offset(chunk, self.max_lines, self.max_bytes);
            let tail = &chunk[start..];
            self.text.clear();
            self.text.reserve(TRUNCATION_NOTICE.len() + tail.len());
            self.text.push_str(TRUNCATION_NOTICE);
            self.text.push_str(tail);
            self.body_newlines = count_newlines(tail);
            self.truncated = true;
            return AppendOutcome::Compacted;
        }

        self.text.push_str(chunk);
        self.body_newlines += count_newlines(chunk);

        let body_offset = if self.truncated {
            TRUNCATION_NOTICE.len()
        } else {
            0
        };
        let body = &self.text[body_offset..];
        let body_len = body.len();
        let body_lines = if body.is_empty() {
            0
        } else if body.ends_with('\n') {
            self.body_newlines
        } else {
            self.body_newlines + 1
        };

        // Hysteresis slack avoids rebuilding cosmic-text's full 10k-line layout on every 25ms tick.
        if body_lines <= self.high_water_lines && body_len <= self.high_water_bytes {
            return AppendOutcome::Appended;
        }

        let rel_start = tail_start_offset(body, self.max_lines, self.max_bytes);
        let cut_end = body_offset + rel_start;
        self.text.replace_range(0..cut_end, TRUNCATION_NOTICE);
        self.truncated = true;
        self.body_newlines = count_newlines(&self.text[TRUNCATION_NOTICE.len()..]);
        AppendOutcome::Compacted
    }

    pub(crate) fn clear(&mut self) {
        self.text.clear();
        self.body_newlines = 0;
        self.truncated = false;
    }

    pub(crate) fn as_str(&self) -> &str {
        &self.text
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.text.is_empty()
    }

    pub(crate) fn is_truncated(&self) -> bool {
        self.truncated
    }
}

fn count_newlines(s: &str) -> usize {
    s.bytes().filter(|&b| b == b'\n').count()
}

fn tail_start_offset(body: &str, keep_lines: usize, keep_bytes: usize) -> usize {
    if keep_lines == 0 || keep_bytes == 0 {
        return body.len();
    }
    let min_byte_start = if body.len() > keep_bytes {
        body.ceil_char_boundary(body.len() - keep_bytes)
    } else {
        0
    };
    let window = &body[min_byte_start..];
    let scan = window.strip_suffix('\n').unwrap_or(window);
    let line_rel = scan
        .rmatch_indices('\n')
        .nth(keep_lines - 1)
        .map_or(0, |(idx, _)| idx + 1);
    min_byte_start + line_rel
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn appends_incrementally_until_high_water_then_compacts_to_max_lines() {
        let mut buf = OutputBuffer::with_limits(3, 4, 4096, 8192);

        assert_eq!(buf.push(""), AppendOutcome::NoChange);
        assert_eq!(buf.push("0\n1\n2\n"), AppendOutcome::Appended);
        assert!(!buf.is_truncated());
        assert_eq!(buf.as_str(), "0\n1\n2\n");

        assert_eq!(buf.push("3\n"), AppendOutcome::Appended);
        assert!(!buf.is_truncated());

        assert_eq!(buf.push("4\n"), AppendOutcome::Compacted);
        assert!(buf.is_truncated());
        assert_eq!(buf.as_str(), "[... older output truncated ...]\n2\n3\n4\n");

        assert_eq!(buf.push("5\n"), AppendOutcome::Appended);
        assert_eq!(buf.push("6\n"), AppendOutcome::Compacted);
        assert_eq!(buf.as_str(), "[... older output truncated ...]\n4\n5\n6\n");

        buf.clear();
        assert!(buf.is_empty());
        assert!(!buf.is_truncated());
    }

    #[test]
    fn enforces_byte_cap_on_newline_free_multibyte_utf8_streams() {
        let mut buf = OutputBuffer::with_limits(100, 120, 16, 20);
        let chunk = "🦀🐍🚀🎉🔥⚡✨🌟";
        assert!(chunk.len() > 20);

        let outcome = buf.push(chunk);
        assert_eq!(outcome, AppendOutcome::Compacted);
        assert!(buf.is_truncated());

        let kept = buf.as_str().strip_prefix(TRUNCATION_NOTICE).unwrap();
        assert!(kept.len() <= 16);
        assert_eq!(kept, "🔥⚡✨🌟");
    }

    #[test]
    fn default_buffer_caps_stream_past_ten_thousand_lines() {
        let mut buf = OutputBuffer::default();
        for i in 0..12_500 {
            buf.push(&format!("line-{i}\n"));
        }

        assert!(buf.is_truncated());
        let body = buf.as_str().strip_prefix(TRUNCATION_NOTICE).unwrap();
        let lines: Vec<&str> = body.lines().collect();
        assert!(lines.len() >= MAX_OUTPUT_LINES && lines.len() <= HIGH_WATER_LINES);
        assert_eq!(lines.last().copied(), Some("line-12499"));
    }
}
