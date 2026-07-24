//! Emit a Windows-importable .reg file instead of touching the registry (cross-platform).
//! Keys/values come from recon (Phase 0). Default: registry stays clean; this is opt-in.
use std::fmt::Write as _;
use std::path::Path;

pub struct RegValue {
    pub name: String,
    pub data: String,
} // REG_SZ only (launcher writes strings)

/// Build .reg text for one key (hive+subkey) and its string values.
pub fn build_reg(hive_subkey: &str, values: &[RegValue]) -> String {
    let mut s = String::from("Windows Registry Editor Version 5.00\r\n\r\n");
    let _ = writeln!(s, "[{hive_subkey}]\r");
    for v in values {
        let _ = writeln!(s, "\"{}\"=\"{}\"\r", v.name, escape(&v.data));
    }
    s
}
fn escape(raw: &str) -> String {
    raw.replace('\\', "\\\\").replace('"', "\\\"")
}

pub fn write_reg(path: &Path, hive_subkey: &str, values: &[RegValue]) -> std::io::Result<()> {
    std::fs::write(path, build_reg(hive_subkey, values))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn builds_valid_reg_with_escaping() {
        let out = build_reg(
            "HKEY_LOCAL_MACHINE\\SOFTWARE\\MiST land\\PowerOfLawMissions",
            &[RegValue {
                name: "install".into(),
                data: "C:\\Games\\PCR".into(),
            }],
        );
        assert!(out.starts_with("Windows Registry Editor Version 5.00"));
        assert!(out.contains("[HKEY_LOCAL_MACHINE\\SOFTWARE\\MiST land\\PowerOfLawMissions]"));
        assert!(out.contains("\"install\"=\"C:\\\\Games\\\\PCR\"")); // backslashes doubled
    }
}
