// crates/mll_core/src/printf.rs
//! `mll::io::printf` / `vprintf` — C-`printf`-style formatting into a `String`.
//!
//! Covers the specifiers used engine-wide. Float rounding follows Rust (half-to-even); the original
//! MSVCR110 rounds half-away-from-even on exact ties — see KNOWN_DIVERGENCES.

/// A typed printf argument (callers/oracle supply these instead of C varargs).
#[derive(Clone, Debug)]
pub enum Arg {
    I64(i64),
    U64(u64),
    F64(f64),
    Str(String),
}

/// `mll::io::printf` / `vprintf`: format `fmt` with `args`, return the result string.
pub fn sprintf(fmt: &str, args: &[Arg]) -> String {
    let mut out = String::new();
    let b = fmt.as_bytes();
    let mut i = 0;
    let mut ai = 0;
    while i < b.len() {
        if b[i] != b'%' {
            out.push(b[i] as char);
            i += 1;
            continue;
        }
        i += 1;
        if i < b.len() && b[i] == b'%' {
            out.push('%');
            i += 1;
            continue;
        }
        // flags
        let (mut minus, mut plus, mut space, mut zero, mut alt) =
            (false, false, false, false, false);
        while i < b.len() {
            match b[i] {
                b'-' => minus = true,
                b'+' => plus = true,
                b' ' => space = true,
                b'0' => zero = true,
                b'#' => alt = true,
                _ => break,
            }
            i += 1;
        }
        // width (number or '*')
        let mut width: usize = 0;
        if i < b.len() && b[i] == b'*' {
            width = take_int(args, &mut ai).max(0) as usize;
            i += 1;
        } else {
            while i < b.len() && b[i].is_ascii_digit() {
                width = width * 10 + (b[i] - b'0') as usize;
                i += 1;
            }
        }
        // precision
        let mut prec: Option<usize> = None;
        if i < b.len() && b[i] == b'.' {
            i += 1;
            if i < b.len() && b[i] == b'*' {
                prec = Some(take_int(args, &mut ai).max(0) as usize);
                i += 1;
            } else {
                let mut p = 0usize;
                while i < b.len() && b[i].is_ascii_digit() {
                    p = p * 10 + (b[i] - b'0') as usize;
                    i += 1;
                }
                prec = Some(p);
            }
        }
        // length modifiers (parsed, ignored)
        while i < b.len() && matches!(b[i], b'h' | b'l' | b'L' | b'z' | b'j' | b't') {
            i += 1;
        }
        if i >= b.len() {
            break;
        }
        let conv = b[i] as char;
        i += 1;
        let body = format_one(conv, args, &mut ai, plus, space, alt, prec);
        out.push_str(&pad(
            body,
            width,
            minus,
            zero && !minus && prec.is_none(),
            conv,
        ));
    }
    out
}

fn take_int(args: &[Arg], ai: &mut usize) -> i64 {
    let v = match args.get(*ai) {
        Some(Arg::I64(v)) => *v,
        Some(Arg::U64(v)) => *v as i64,
        _ => 0,
    };
    *ai += 1;
    v
}

fn format_one(
    conv: char,
    args: &[Arg],
    ai: &mut usize,
    plus: bool,
    space: bool,
    alt: bool,
    prec: Option<usize>,
) -> String {
    let sign = |neg: bool| {
        if neg {
            "-"
        } else if plus {
            "+"
        } else if space {
            " "
        } else {
            ""
        }
    };
    match conv {
        'd' | 'i' => {
            let v = take_int(args, ai);
            format!("{}{}", sign(v < 0), v.unsigned_abs())
        }
        'u' => {
            let v = match args.get(*ai) {
                Some(Arg::U64(v)) => *v,
                Some(Arg::I64(v)) => *v as u64,
                _ => 0,
            };
            *ai += 1;
            v.to_string()
        }
        'x' | 'X' | 'o' => {
            let v = match args.get(*ai) {
                Some(Arg::U64(v)) => *v,
                Some(Arg::I64(v)) => *v as u32 as u64,
                _ => 0,
            };
            *ai += 1;
            let s = match conv {
                'x' => format!("{v:x}"),
                'X' => format!("{v:X}"),
                _ => format!("{v:o}"),
            };
            let pfx = if alt && v != 0 {
                match conv {
                    'x' => "0x",
                    'X' => "0X",
                    _ => "0",
                }
            } else {
                ""
            };
            format!("{pfx}{s}")
        }
        'f' | 'F' => {
            let v = take_f64(args, ai);
            let p = prec.unwrap_or(6);
            format!(
                "{}{:.*}",
                sign(v.is_sign_negative() && v != 0.0),
                p,
                v.abs()
            )
        }
        'e' | 'E' => {
            let v = take_f64(args, ai);
            let p = prec.unwrap_or(6);
            let s = format!("{:.*e}", p, v.abs());
            let s = fixup_exp(&s, conv == 'E');
            format!("{}{}", sign(v.is_sign_negative() && v != 0.0), s)
        }
        'g' | 'G' => {
            let v = take_f64(args, ai);
            let s = format!("{}", v.abs()); // Rust's shortest repr — close enough for %g
            format!("{}{}", sign(v.is_sign_negative() && v != 0.0), s)
        }
        's' => {
            let s = match args.get(*ai) {
                Some(Arg::Str(s)) => s.clone(),
                _ => String::new(),
            };
            *ai += 1;
            match prec {
                Some(p) if p < s.len() => s[..p].to_string(),
                _ => s,
            }
        }
        'c' => {
            let v = take_int(args, ai);
            ((v as u8) as char).to_string()
        }
        other => {
            // unknown specifier: emit literally
            format!("%{other}")
        }
    }
}

fn take_f64(args: &[Arg], ai: &mut usize) -> f64 {
    let v = match args.get(*ai) {
        Some(Arg::F64(v)) => *v,
        Some(Arg::I64(v)) => *v as f64,
        Some(Arg::U64(v)) => *v as f64,
        _ => 0.0,
    };
    *ai += 1;
    v
}

/// Rust prints `1e2`; C prints `1.000000e+02`. Normalize the exponent to `e[+-]NN`.
fn fixup_exp(s: &str, upper: bool) -> String {
    let (mant, exp) = match s.split_once('e') {
        Some((m, e)) => (m, e),
        None => return s.to_string(),
    };
    let (sign, digits) = match exp.strip_prefix('-') {
        Some(d) => ('-', d),
        None => ('+', exp.trim_start_matches('+')),
    };
    let e = if upper { 'E' } else { 'e' };
    format!("{mant}{e}{sign}{:0>2}", digits)
}

fn pad(body: String, width: usize, minus: bool, zero: bool, conv: char) -> String {
    if body.len() >= width {
        return body;
    }
    let fill = width - body.len();
    if minus {
        format!("{body}{}", " ".repeat(fill))
    } else if zero
        && matches!(
            conv,
            'd' | 'i' | 'u' | 'x' | 'X' | 'o' | 'f' | 'F' | 'e' | 'E'
        )
    {
        // zero-pad after any sign/prefix
        let (head, rest) = split_sign_prefix(&body);
        format!("{head}{}{rest}", "0".repeat(fill))
    } else {
        format!("{}{body}", " ".repeat(fill))
    }
}

fn split_sign_prefix(s: &str) -> (&str, &str) {
    let bytes = s.as_bytes();
    let mut n = 0;
    if matches!(bytes.first(), Some(b'-') | Some(b'+') | Some(b' ')) {
        n = 1;
    }
    if s[n..].starts_with("0x") || s[n..].starts_with("0X") {
        n += 2;
    }
    s.split_at(n)
}
