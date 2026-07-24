//! Resolve a hotspot action to a cross-platform side effect: open a URL or spawn a process.
use crate::lsf::model::{ActionFlags, Exec};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Debug, PartialEq)]
pub enum Resolved {
    Url(String),
    Spawn {
        program: PathBuf,
        workdir: PathBuf,
        args: Vec<String>,
    },
    Nothing,
}

/// Decide what an Exec means without performing it (testable). `base_dir` = game folder;
/// `aliases` maps original exe names (e.g. "kdgame.exe") to our binaries.
pub fn resolve(exec: &Exec, base_dir: &Path, aliases: &HashMap<String, String>) -> Resolved {
    if exec.path.starts_with("http://") || exec.path.starts_with("https://") {
        return Resolved::Url(exec.path.clone());
    }
    if exec.path.is_empty() {
        return Resolved::Nothing;
    }
    let prog_name = aliases
        .get(&exec.path)
        .cloned()
        .unwrap_or_else(|| exec.path.clone());
    let program = base_dir.join(prog_name);
    let workdir = if exec.workdir.is_empty() {
        base_dir.to_path_buf()
    } else {
        base_dir.join(&exec.workdir)
    };
    let args = exec
        .arguments
        .split_whitespace()
        .map(String::from)
        .collect();
    Resolved::Spawn {
        program,
        workdir,
        args,
    }
}

/// Perform a resolved action. URLs via the `open` crate; processes via std::process (detached).
pub fn perform(r: &Resolved) -> std::io::Result<()> {
    match r {
        Resolved::Url(u) => {
            let _ = open::that(u);
            Ok(())
        }
        Resolved::Spawn {
            program,
            workdir,
            args,
        } => std::process::Command::new(program)
            .current_dir(workdir)
            .args(args)
            .spawn()
            .map(|_| ()),
        Resolved::Nothing => Ok(()),
    }
}

/// Whether the launcher should close after this action (`close` or `close|execute`).
pub fn should_close(a: &ActionFlags) -> bool {
    a.close
}

#[cfg(test)]
mod tests {
    use super::*;
    fn aliases() -> HashMap<String, String> {
        HashMap::from([("kdgame.exe".into(), "kdr".into())])
    }
    #[test]
    fn url_stays_url() {
        let e = Exec {
            path: "http://www.catswhoplay.com".into(),
            ..Default::default()
        };
        assert_eq!(
            resolve(&e, Path::new("/game"), &aliases()),
            Resolved::Url("http://www.catswhoplay.com".into())
        );
    }
    #[test]
    fn exe_maps_through_alias_and_base() {
        let e = Exec {
            path: "kdgame.exe".into(),
            ..Default::default()
        };
        match resolve(&e, Path::new("/game"), &aliases()) {
            Resolved::Spawn {
                program, workdir, ..
            } => {
                assert_eq!(program, Path::new("/game/kdr"));
                assert_eq!(workdir, Path::new("/game"));
            }
            other => panic!("{other:?}"),
        }
    }
    #[test]
    fn empty_path_is_nothing() {
        assert_eq!(
            resolve(&Exec::default(), Path::new("/g"), &HashMap::new()),
            Resolved::Nothing
        );
    }
    #[test]
    fn close_flags() {
        assert!(should_close(&ActionFlags {
            execute: true,
            close: true
        }));
        assert!(!should_close(&ActionFlags {
            execute: true,
            close: false
        }));
    }
}
