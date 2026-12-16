use crate::runner::python_runner::RunnerMessage;
use std::io::Read;
use std::sync::mpsc::Sender;

pub(super) fn stream_pipe(mut pipe: impl Read, tx: &Sender<RunnerMessage>) {
    let mut buf = [0u8; 4096];
    let mut carry = Vec::with_capacity(4);

    while let Ok(n) = pipe.read(&mut buf) {
        if n == 0 {
            break;
        }
        carry.extend_from_slice(&buf[..n]);
        match std::str::from_utf8(&carry) {
            Ok(valid) => {
                let _ = tx.send(RunnerMessage::Stdout(valid.to_owned()));
                carry.clear();
            }
            Err(err) => {
                let valid_up_to = err.valid_up_to();
                if valid_up_to > 0 {
                    let valid = std::str::from_utf8(&carry[..valid_up_to]).unwrap();
                    let _ = tx.send(RunnerMessage::Stdout(valid.to_owned()));
                }
                // `error_len() == None` indicates an incomplete multi-byte UTF-8 sequence split at the chunk end.
                if let Some(error_len) = err.error_len() {
                    let _ = tx.send(RunnerMessage::Stdout("\u{FFFD}".to_owned()));
                    carry.drain(..valid_up_to + error_len);
                } else {
                    carry.drain(..valid_up_to);
                }
            }
        }
    }

    if !carry.is_empty() {
        let _ = tx.send(RunnerMessage::Stdout(
            String::from_utf8_lossy(&carry).into_owned(),
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io;
    use std::sync::mpsc;

    struct ByteByByteReader<'a> {
        data: &'a [u8],
        pos: usize,
    }

    impl Read for ByteByByteReader<'_> {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            if self.pos >= self.data.len() || buf.is_empty() {
                return Ok(0);
            }
            buf[0] = self.data[self.pos];
            self.pos += 1;
            Ok(1)
        }
    }

    #[test]
    fn preserves_multibyte_utf8_split_across_reads() {
        let text = "Hello 🚀 Привет 世界!";
        let reader = ByteByByteReader {
            data: text.as_bytes(),
            pos: 0,
        };
        let (tx, rx) = mpsc::channel();

        stream_pipe(reader, &tx);
        drop(tx);

        let collected: String = rx
            .into_iter()
            .filter_map(|msg| match msg {
                RunnerMessage::Stdout(s) => Some(s),
                RunnerMessage::Result(_) => None,
            })
            .collect();

        assert_eq!(collected, text);
    }

    #[test]
    fn replaces_invalid_utf8_without_dropping_surrounding_output() {
        let mut raw = b"ok-".to_vec();
        raw.push(0xff);
        raw.extend_from_slice(b"-after");
        let (tx, rx) = mpsc::channel();

        stream_pipe(raw.as_slice(), &tx);
        drop(tx);

        let collected: String = rx
            .into_iter()
            .filter_map(|msg| match msg {
                RunnerMessage::Stdout(s) => Some(s),
                RunnerMessage::Result(_) => None,
            })
            .collect();

        assert_eq!(collected, "ok-\u{FFFD}-after");
    }
}
