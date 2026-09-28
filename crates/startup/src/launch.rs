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

/// The game ROOT a launch resolves from: the parent of the Launcher/ folder (where profile.lsf
/// lives). StartUp.exe itself sits in the root, and its `ShellExecuteA(NULL,"open", path,
/// params, dir@+16, …)` [ДИЗ StartUp.json 0x1A670] therefore resolves both the target exe
/// ("options.exe"/"kdgame.exe" — root files) and the empty profile workdir from the root, not
/// from the skin folder. A dir without a usable parent stays in place.
pub fn game_root(launcher_dir: &Path) -> PathBuf {
    match launcher_dir.parent() {
        Some(p) if !p.as_os_str().is_empty() => p.to_path_buf(),
        _ => launcher_dir.to_path_buf(),
    }
}

/// Decide what an Exec means without performing it (testable). `base_dir` = the game ROOT
/// (see [`game_root`]); `aliases` maps original exe names (e.g. "kdgame.exe") to our binaries.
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

    /// Shipped layout in miniature: StartUp.exe / Options.exe / kdgame.exe sit in the game ROOT,
    /// profile.lsf in Launcher/ [ДАН: раскладка /Volumes/T7/Games/ParadiseCrackedRemaster].
    /// `tag` keeps each test's dir distinct: cargo runs tests in one process (same pid), and a
    /// shared dir let one test's cleanup delete another's fixture mid-run.
    fn shipped_layout(tag: &str) -> std::path::PathBuf {
        let root = std::env::temp_dir().join(format!("kdr_launch_{tag}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let launcher = root.join("Launcher");
        std::fs::create_dir_all(&launcher).unwrap();
        std::fs::write(launcher.join("profile.lsf"), b"").unwrap();
        root
    }

    #[test]
    fn game_root_is_parent_of_launcher_dir() {
        assert_eq!(
            game_root(Path::new("/game/Launcher")),
            PathBuf::from("/game")
        );
        // Launcher/ mounted at the FS root: the root IS its parent.
        assert_eq!(game_root(Path::new("/Launcher")), PathBuf::from("/"));
        // No parent component to speak of: stay in place rather than inventing "".
        assert_eq!(game_root(Path::new("Launcher")), PathBuf::from("Launcher"));
    }

    /// Original resolves both the target and the empty workdir from the game ROOT
    /// (ShellExecuteA from a StartUp.exe that lives in the root) [ДИЗ StartUp.json 0x1A670],
    /// not from the Launcher/ folder profile.lsf lives in. The profile spells the exe
    /// lowercase ("options.exe") and Windows opens it case-insensitively [ДАН profile.lsf].
    #[test]
    fn exes_resolve_from_game_root_not_launcher_dir() {
        let root = shipped_layout("rootresolve");
        let launcher = root.join("Launcher");
        std::fs::write(root.join("options.exe"), b"stub").unwrap();
        let e = Exec {
            path: "options.exe".into(),
            ..Default::default()
        };
        match resolve(&e, &game_root(&launcher), &HashMap::new()) {
            Resolved::Spawn {
                program, workdir, ..
            } => {
                assert_eq!(program, root.join("options.exe"));
                assert!(
                    program.exists(),
                    "{} exists at game root",
                    program.display()
                );
                assert_eq!(workdir, root, "empty profile workdir ⇒ game root");
            }
            other => panic!("{other:?}"),
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    /// The alias target (kdgame.exe → kdr) is NOT silently substituted when the binary is
    /// absent: resolve keeps the honest path, a missing file stays a visible launch error.
    #[test]
    fn alias_target_is_not_substituted_when_missing() {
        let root = shipped_layout("alias");
        let e = Exec {
            path: "kdgame.exe".into(),
            ..Default::default()
        };
        match resolve(&e, &game_root(&root.join("Launcher")), &aliases()) {
            Resolved::Spawn { program, .. } => {
                assert_eq!(program, root.join("kdr"));
                assert!(!program.exists(), "fixture never provides kdr");
            }
            other => panic!("{other:?}"),
        }
        let _ = std::fs::remove_dir_all(&root);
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
