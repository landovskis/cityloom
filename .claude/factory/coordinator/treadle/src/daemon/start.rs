//! Starting the daemon: its lock, and which loops it runs.

use std::path::{Path, PathBuf};

use treadle_core::wake::LoopKind;

use crate::config::{self, Config};
use crate::lock::{self, PassLock};

/// The loops the daemon runs, and the ones it leaves alone with the reason.
#[derive(Debug, PartialEq, Eq)]
pub struct Eligibility {
    pub run: Vec<LoopKind>,
    pub skipped: Vec<(LoopKind, String)>,
}

/// Which loops the daemon runs. A dry run runs all four; a live daemon runs those whose owner is `"treadle"` and whose
/// section allows it. An owners file that cannot be read is an error (fail closed), never "no loops".
pub fn eligible_loops(root: &Path, cfg: &Config, dry_run: bool) -> Result<Eligibility, String> {
    let mut out = Eligibility { run: Vec::new(), skipped: Vec::new() };
    for kind in [LoopKind::Deploy, LoopKind::Merge, LoopKind::Implement, LoopKind::Intake] {
        if dry_run {
            out.run.push(kind);
            continue;
        }
        let owner = config::owner(root, kind.name())?;
        if owner != "treadle" {
            out.skipped.push((kind, format!("owner is {owner}")));
            continue;
        }
        match section_allows(kind, cfg) {
            Ok(()) => out.run.push(kind),
            Err(reason) => out.skipped.push((kind, reason)),
        }
    }
    Ok(out)
}

/// Whether the loop's configuration section lets it run; the reason when it does not.
fn section_allows(kind: LoopKind, cfg: &Config) -> Result<(), String> {
    let invalid = |name: &str, problems: &[String]| format!("[{name}] is invalid: {}", problems.join("; "));
    match kind {
        LoopKind::Deploy => Ok(()),
        LoopKind::Merge => cfg.merge().map(|_| ()).map_err(|p| invalid("merge", p)),
        LoopKind::Intake => cfg.intake().map(|_| ()).map_err(|p| invalid("intake", p)),
        LoopKind::Implement => match cfg.implement() {
            Ok(i) if i.enabled => Ok(()),
            Ok(_) => Err("[implement] enabled = false".to_string()),
            Err(p) => Err(invalid("implement", p)),
        },
    }
}

/// The lock file of a loop's pass, beside the database.
pub fn loop_lock_path(kind: LoopKind, db_path: &Path) -> PathBuf {
    match kind {
        LoopKind::Deploy => lock::deploy_lock_path(db_path),
        LoopKind::Merge => crate::loops::merge_lock_path(db_path),
        LoopKind::Intake => crate::lock_path(db_path),
        LoopKind::Implement => lock::implement_lock_path(db_path),
    }
}

/// The loops whose pass lock another process holds right now (each lock is tried once and released at once).
pub fn warn_held_locks(db_path: &Path, loops: &[LoopKind]) -> Result<Vec<LoopKind>, String> {
    let mut held = Vec::new();
    for &kind in loops {
        if lock::try_lock(&loop_lock_path(kind, db_path))?.is_none() {
            held.push(kind);
        }
    }
    Ok(held)
}

/// Takes the daemon lock; `Ok(None)` means another daemon holds it.
pub fn take_daemon_lock(db_path: &Path) -> Result<Option<PassLock>, String> {
    lock::try_lock(&lock::daemon_lock_path(db_path))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil;
    use std::fs;

    const ALL: [LoopKind; 4] = [LoopKind::Deploy, LoopKind::Merge, LoopKind::Implement, LoopKind::Intake];

    fn root_with_owners(body: &str) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join(".claude/factory")).unwrap();
        fs::write(dir.path().join(".claude/factory/owners.json"), body).unwrap();
        dir
    }

    fn all_treadle() -> tempfile::TempDir {
        root_with_owners(r#"{"deploy":"treadle","merge":"treadle","intake":"treadle","implement":"treadle"}"#)
    }

    fn implement(enabled: bool) -> config::ImplementConfig {
        config::ImplementConfig {
            enabled,
            scratch_dir: "s".into(),
            logs_dir: "l".into(),
            tools_dir: "t".into(),
            heavy_limit: 5,
            gate_docs_timeout_min: 30,
            gate_tests_timeout_min: 60,
            max_import_bytes: 1 << 20,
            sonar: None,
            gate_sandbox: None,
        }
    }

    fn cfg_all_sections(implement_enabled: bool) -> Config {
        let mut cfg = testutil::config(vec![]);
        cfg.intake = Ok(config::IntakeConfig { enabled: true, tools_dir: "t".into() });
        cfg.merge = Ok(config::MergeConfig { enabled: true, integration_dir: "i".into(), test_timeout_minutes: 180 });
        cfg.implement = Ok(implement(implement_enabled));
        cfg
    }

    #[test]
    fn a_skill_owned_loop_is_not_eligible() {
        let root = root_with_owners(r#"{"deploy":"treadle","merge":"skill","intake":"treadle","implement":"treadle"}"#);
        let got = eligible_loops(root.path(), &cfg_all_sections(true), false).unwrap();
        assert_eq!(got.run, vec![LoopKind::Deploy, LoopKind::Implement, LoopKind::Intake]);
        assert_eq!(got.skipped, vec![(LoopKind::Merge, "owner is skill".to_string())]);
    }

    #[test]
    fn dry_run_makes_every_loop_eligible() {
        let root = root_with_owners(r#"{"deploy":"skill","merge":"skill","intake":"skill","implement":"skill"}"#);
        let got = eligible_loops(root.path(), &testutil::config(vec![]), true).unwrap();
        assert_eq!(got.run, ALL.to_vec());
        assert!(got.skipped.is_empty());
    }

    #[test]
    fn a_disabled_implement_section_is_not_eligible() {
        let got = eligible_loops(all_treadle().path(), &cfg_all_sections(false), false).unwrap();
        assert_eq!(got.run, vec![LoopKind::Deploy, LoopKind::Merge, LoopKind::Intake]);
        assert_eq!(got.skipped, vec![(LoopKind::Implement, "[implement] enabled = false".to_string())]);
    }

    #[test]
    fn an_invalid_section_is_skipped_with_its_problem() {
        let mut cfg = cfg_all_sections(true);
        cfg.merge = Err(vec!["bad key".to_string()]);
        let got = eligible_loops(all_treadle().path(), &cfg, false).unwrap();
        assert_eq!(got.skipped, vec![(LoopKind::Merge, "[merge] is invalid: bad key".to_string())]);
    }

    #[test]
    fn an_invalid_owners_file_is_an_error_not_an_empty_list() {
        let root = root_with_owners("not json");
        assert!(eligible_loops(root.path(), &cfg_all_sections(true), false).unwrap_err().contains("not valid JSON"));
        let missing = tempfile::tempdir().unwrap();
        assert!(eligible_loops(missing.path(), &cfg_all_sections(true), false).is_err());
    }

    #[test]
    fn a_second_daemon_lock_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("treadle.db");
        let first = take_daemon_lock(&db).unwrap();
        assert!(first.is_some());
        assert!(take_daemon_lock(&db).unwrap().is_none());
        drop(first);
        assert!(lock::is_free_soon(&lock::daemon_lock_path(&db)));
    }

    #[test]
    fn held_loop_lock_is_reported_by_name() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("treadle.db");
        let held = lock::try_lock(&loop_lock_path(LoopKind::Merge, &db)).unwrap().unwrap();
        assert_eq!(warn_held_locks(&db, &ALL).unwrap(), vec![LoopKind::Merge]);
        drop(held);
        assert!(lock::is_free_soon(&loop_lock_path(LoopKind::Merge, &db)));
        assert!(warn_held_locks(&db, &ALL).unwrap().is_empty());
    }

    #[test]
    fn daemon_lock_path_is_beside_the_database() {
        assert_eq!(lock::daemon_lock_path(Path::new("/var/x/treadle.db")), PathBuf::from("/var/x/daemon.lock"));
        assert_eq!(loop_lock_path(LoopKind::Intake, Path::new("/v/db")), PathBuf::from("/v/intake.lock"));
        assert_eq!(loop_lock_path(LoopKind::Merge, Path::new("/v/db")), PathBuf::from("/v/merge.lock"));
        assert_eq!(loop_lock_path(LoopKind::Implement, Path::new("/v/db")), PathBuf::from("/v/implement.lock"));
        assert_eq!(loop_lock_path(LoopKind::Deploy, Path::new("/v/db")), PathBuf::from("/v/deploy.lock"));
    }
}
