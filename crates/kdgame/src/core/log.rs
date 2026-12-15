//! Метка времени строк лога: секунды с запуска процесса.
//!
//! Владелец присылает лог целиком, а по строкам без времени не отличить зависание от паузы
//! игрока. Метку ставит макрос `eprintln!` крейта (`lib.rs`), который перекрывает стандартный:
//! тысячи мест вывода остаются как были.

use std::fmt;
use std::io::{self, Write};
use std::sync::OnceLock;
use std::time::Instant;

static START: OnceLock<Instant> = OnceLock::new();

/// Секунды реального времени с первого вызова (его делает `run` при старте).
#[must_use]
pub fn seconds_since_start() -> f64 {
    START.get_or_init(Instant::now).elapsed().as_secs_f64()
}

/// Метка строки лога: `[  123.45]`; широкие значения просто растут.
#[must_use]
pub fn stamp() -> String {
    format!("[{:>8.2}]", seconds_since_start())
}

fn render_line(mut line: String, message: Option<fmt::Arguments<'_>>) -> String {
    if let Some(message) = message {
        line.push(' ');
        fmt::Write::write_fmt(&mut line, message)
            .expect("a formatting trait implementation returned an error");
    }
    line.push('\n');
    line
}

fn write_line<W: Write>(
    sink: impl FnOnce() -> W,
    stamp: String,
    message: Option<fmt::Arguments<'_>>,
) -> io::Result<()> {
    let line = render_line(stamp, message);
    sink().write_all(line.as_bytes())
}

/// Один префикс времени на вызов: многострочные аргументы сохраняются как есть.
pub fn emit(stamp: String, message: Option<fmt::Arguments<'_>>) {
    #[cfg(not(test))]
    write_line(|| io::stderr().lock(), stamp, message)
        .unwrap_or_else(|error| panic!("failed printing to stderr: {error}"));

    // В unit-тестах оставляем штатный перехват eprint libtest.
    #[cfg(test)]
    std::eprint!("{}", render_line(stamp, message));
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[derive(Default)]
    struct Sink {
        bytes: Vec<u8>,
        calls: usize,
        max: Option<usize>,
    }

    impl Write for Sink {
        fn write(&mut self, data: &[u8]) -> io::Result<usize> {
            self.calls += 1;
            let n = self.max.map_or(data.len(), |max| data.len().min(max));
            self.bytes.extend_from_slice(&data[..n]);
            Ok(n)
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn one_write_for_multiargument_log_line() {
        let mut out = Sink::default();
        let symbol = char::from_u32(0x410).unwrap();
        let value = std::hint::black_box(123);
        write_line(
            || &mut out,
            "[    3.75]".to_owned(),
            Some(format_args!("{symbol} = {value}")),
        )
        .unwrap();
        assert_eq!(out.bytes, "[    3.75] А = 123\n".as_bytes());
        assert_eq!(out.calls, 1, "formatting sent multiple writes to the sink");
    }

    #[test]
    fn short_writes_preserve_the_whole_line() {
        let mut sink = Sink {
            max: Some(2),
            ..Sink::default()
        };
        write_line(|| &mut sink, "[0]".to_owned(), Some(format_args!("А\nБ"))).unwrap();
        write_line(|| &mut sink, "[1]".to_owned(), None).unwrap();
        assert_eq!(sink.bytes, "[0] А\nБ\n[1]\n".as_bytes());
    }

    #[test]
    fn nested_output_formats_before_outer_sink_acquisition() {
        struct Nested<'a>(&'a RefCell<Vec<u8>>);
        impl fmt::Display for Nested<'_> {
            fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
                self.0.borrow_mut().extend_from_slice(b"nested\n");
                out.write_str("message")
            }
        }

        struct Guard<'a>(std::cell::RefMut<'a, Vec<u8>>);
        impl Write for Guard<'_> {
            fn write(&mut self, data: &[u8]) -> io::Result<usize> {
                self.0.write(data)
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }

        let bytes = RefCell::new(Vec::new());
        write_line(
            || Guard(bytes.borrow_mut()),
            "[0]".to_owned(),
            Some(format_args!("{}", Nested(&bytes))),
        )
        .unwrap();
        assert_eq!(bytes.into_inner(), b"nested\n[0] message\n");
    }
}
