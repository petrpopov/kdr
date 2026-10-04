// crates/mll_core/src/printf.rs
//! `mll::io::printf` / `vprintf` — C-`printf`-style formatting into a `String`. Covers the
//! specifiers used engine-wide.
//!
//! Float rounding follows Rust (half-to-even); the original MSVCR110 rounds half-away on exact ties
//! (deliberate divergence).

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
            // Copy the literal run as a string slice, not byte-by-byte: `%` is ASCII (a char
            // boundary), so `start..i` is valid UTF-8, while `b[i] as char` would mojibake
            // multi-byte sequences (e.g. Cyrillic).
            let start = i;
            while i < b.len() && b[i] != b'%' {
                i += 1;
            }
            out.push_str(&fmt[start..i]);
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
            // C: a negative `*` width means left-justify with abs(width).
            let w = take_int(args, &mut ai);
            if w < 0 {
                minus = true;
                width = w.unsigned_abs() as usize;
            } else {
                width = w as usize;
            }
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
                // C: a negative `.*` precision is treated as if the precision were omitted.
                let p = take_int(args, &mut ai);
                prec = if p < 0 { None } else { Some(p as usize) };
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
        // Decode the specifier as a full Unicode scalar, not `b[i] as char`: `i` is on a char
        // boundary here, and a multi-byte specifier (a stray `%` before Cyrillic) must not be
        // Latin-1-mangled when the unknown-specifier arm echoes it back.
        let conv = fmt[i..]
            .chars()
            .next()
            .expect("i < fmt.len(): checked just above");
        i += conv.len_utf8();
        let body = format_one(conv, args, &mut ai, plus, space, alt, prec);
        // The `0` flag is ignored when a precision is given ONLY for integer conversions
        // (C99 §7.19.6.1). For floats (`f F e E g G`) the `0` flag still applies with precision.
        let is_int_conv = matches!(conv, 'd' | 'i' | 'u' | 'x' | 'X' | 'o');
        let zero_pad = zero && !minus && (!is_int_conv || prec.is_none());
        out.push_str(&pad(body, width, minus, zero_pad, conv));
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

/// Apply a C integer precision to a bare digit string (no sign/prefix).
///
/// C99 §7.19.6.1: for `d i o u x X`, precision is the *minimum* number of digits — shorter results
/// are zero-padded on the left. Converting a zero value with precision `0` yields *no* digits.
fn apply_int_prec(digits: String, prec: Option<usize>) -> String {
    match prec {
        Some(0) if digits == "0" => String::new(),
        Some(p) if digits.len() < p => format!("{}{}", "0".repeat(p - digits.len()), digits),
        _ => digits,
    }
}

/// Флаги и точность одной спецификации `%…`.
#[derive(Clone, Copy)]
struct Spec {
    plus: bool,
    space: bool,
    alt: bool,
    prec: Option<usize>,
}

impl Spec {
    fn sign(self, neg: bool) -> &'static str {
        if neg {
            "-"
        } else if self.plus {
            "+"
        } else if self.space {
            " "
        } else {
            ""
        }
    }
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
    let spec = Spec {
        plus,
        space,
        alt,
        prec,
    };
    match conv {
        'd' | 'i' => fmt_signed(args, ai, spec),
        'u' => fmt_unsigned(args, ai, spec),
        'x' | 'X' | 'o' => fmt_hex_oct(conv, args, ai, spec),
        'f' | 'F' => {
            let v = take_f64(args, ai);
            let p = spec.prec.unwrap_or(6);
            format!(
                "{}{:.*}",
                spec.sign(v.is_sign_negative() && v != 0.0),
                p,
                v.abs()
            )
        }
        'e' | 'E' => {
            let v = take_f64(args, ai);
            let p = spec.prec.unwrap_or(6);
            let s = format!("{:.*e}", p, v.abs());
            let s = fixup_exp(&s, conv == 'E');
            format!("{}{}", spec.sign(v.is_sign_negative() && v != 0.0), s)
        }
        'g' | 'G' => fmt_general(conv, args, ai, spec),
        's' => fmt_str(args, ai, spec),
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

fn fmt_signed(args: &[Arg], ai: &mut usize, spec: Spec) -> String {
    let v = take_int(args, ai);
    let digits = apply_int_prec(v.unsigned_abs().to_string(), spec.prec);
    format!("{}{}", spec.sign(v < 0), digits)
}

fn fmt_unsigned(args: &[Arg], ai: &mut usize, spec: Spec) -> String {
    let v = match args.get(*ai) {
        Some(Arg::U64(v)) => *v,
        Some(Arg::I64(v)) => *v as u64,
        _ => 0,
    };
    *ai += 1;
    apply_int_prec(v.to_string(), spec.prec)
}

fn fmt_hex_oct(conv: char, args: &[Arg], ai: &mut usize, spec: Spec) -> String {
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
    let s = apply_int_prec(s, spec.prec);
    let pfx = if spec.alt && v != 0 {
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

fn fmt_general(conv: char, args: &[Arg], ai: &mut usize, spec: Spec) -> String {
    // C99 %g/%G с семантикой MSVCR110 (снято с ОРИГИНАЛЬНОГО mll_core.dll под wine,
    // oracle/harness/direct_call): P — точность (по умолчанию 6; 0 берётся как 1), X —
    // порядок значения, ОКРУГЛЁННОГО до P значащих цифр; при P > X >= -4 — стиль %f с
    // точностью P-1-X, иначе %e с P-1; без `#` хвостовые нули дроби (затем голая '.')
    // убираются; округление может поднять порядок (999999.9 → `1e+006` у оригинала).
    // ОТСТУПЛЕНИЕ: порт печатает экспоненту минимум в 2 цифры, оригинал — в 3
    // (`1.23457e+006`).
    let v = take_f64(args, ai);
    let a = v.abs();
    if !a.is_finite() {
        // Not reachable from engine format strings and not golden-covered; match the
        // other float arms' fallback (Rust's `inf`/`NaN` repr) instead of panicking in
        // the exponent parse below.
        return format!("{}{}", spec.sign(v.is_sign_negative() && v != 0.0), a);
    }
    let p: i64 = match spec.prec {
        None => 6,
        Some(0) => 1,
        Some(p) => p as i64,
    };
    // Scientific with P significant digits (p-1 fraction digits). This single rounding both
    // yields X (exponent AFTER rounding to P digits — the decision C makes) and is reused
    // verbatim as the e-style body.
    let sci = format!("{:.*e}", (p - 1) as usize, a);
    let x: i32 = sci[sci.find('e').expect("e-notation") + 1..]
        .parse()
        .expect("exponent digits");
    let x = x as i64;
    let raw = if p > x && x >= -4 {
        format!("{:.*}", (p - 1 - x) as usize, a)
    } else {
        fixup_exp(&sci, conv == 'G')
    };
    format!(
        "{}{}",
        spec.sign(v.is_sign_negative() && v != 0.0),
        strip_g_zeros(&raw, spec.alt)
    )
}

fn fmt_str(args: &[Arg], ai: &mut usize, spec: Spec) -> String {
    let s = match args.get(*ai) {
        Some(Arg::Str(s)) => s.clone(),
        _ => String::new(),
    };
    *ai += 1;
    match spec.prec {
        // Precision truncates to at most `p` BYTES (C counts bytes), but we must never slice
        // through a UTF-8 char: back off to the largest char-boundary offset ≤ p so a
        // multi-byte (e.g. Cyrillic) string can't crash the formatter.
        Some(p) if p < s.len() => {
            let mut end = p;
            while end > 0 && !s.is_char_boundary(end) {
                end -= 1;
            }
            s[..end].to_string()
        }
        _ => s,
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

/// `%g`/`%G` tail: remove trailing fractional zeros and then a bare trailing '.', unless `#`
/// (C99: `#` keeps them so the decimal point is always visible). Only the mantissa is touched —
/// an exponent suffix (`e+06`) is preserved verbatim.
fn strip_g_zeros(s: &str, alt: bool) -> String {
    if alt {
        return s.to_string();
    }
    let end = s.find(['e', 'E']).unwrap_or(s.len());
    let (head, tail) = s.split_at(end);
    if !head.contains('.') {
        return s.to_string();
    }
    let stripped = head.trim_end_matches('0');
    let head = stripped.strip_suffix('.').unwrap_or(stripped);
    format!("{head}{tail}")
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
            'd' | 'i' | 'u' | 'x' | 'X' | 'o' | 'f' | 'F' | 'e' | 'E' | 'g' | 'G'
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
