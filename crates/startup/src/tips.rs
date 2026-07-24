//! locale/tips.txt loader: one tip per line; CSV-style doubled quotes ("") → ("), surrounding quotes trimmed.
pub fn parse(text: &str) -> Vec<String> {
    text.lines()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty())
        .map(unquote)
        .collect()
}
fn unquote(l: &str) -> String {
    let t = l.trim();
    if t.starts_with('"') && t.ends_with('"') && t.len() >= 2 {
        t[1..t.len() - 1].replace("\"\"", "\"")
    } else {
        t.to_string()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn strips_quotes_and_unescapes() {
        let v = parse("\"a \"\"b\"\" c\"\nplain line\n");
        assert_eq!(v[0], "a \"b\" c");
        assert_eq!(v[1], "plain line");
    }
}
