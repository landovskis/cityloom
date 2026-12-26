//! Whether the importer still makes the same street networks: `save` keeps what it makes of some OpenStreetMap files,
//! and `check` imports them again, with the importer as it is then, and says what differs.

mod diff;
mod keys;
mod snapshot;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, Subcommand};

use crate::diff::{Difference, Kind, Report};

#[derive(Parser)]
#[command(name = "network_parity", about = "Compares what the importer makes of OpenStreetMap data with what it made before")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Keep what the importer makes now of OSM files (XML or PBF), and folders of them, in a new folder.
    Save {
        folder: PathBuf,
        #[arg(required = true)]
        inputs: Vec<PathBuf>,
    },
    /// Import the files of a kept folder again and say what differs; fails when anything does.
    Check {
        folder: PathBuf,
        /// How far apart two positions, lengths or widths may be and still be the same, in metres.
        #[arg(long, default_value_t = 0.01)]
        tolerance_m: f64,
        /// How many differences of each kind to show for each file.
        #[arg(long, default_value_t = 3)]
        show: usize,
    },
}

/// `command` with each of its paths read from `caller`, the folder `bazel run` was typed in: the program itself runs in a
/// folder of Bazel's.
fn from_caller(mut command: Command, caller: Option<&Path>) -> Command {
    let Some(caller) = caller else { return command };
    let join = |path: &mut PathBuf| *path = caller.join(&*path);
    match &mut command {
        Command::Save { folder, inputs } => std::iter::once(folder).chain(inputs).for_each(join),
        Command::Check { folder, tolerance_m: _, show: _ } => join(folder),
    }
    command
}

/// What was found of one file, in words: a line for it, then how many places differ in each way, with the first `show`.
fn words(name: &str, found: &Result<Report, String>, show: usize) -> String {
    let Report { differences, farthest_m } = match found {
        Ok(report) => report,
        Err(why) => return format!("FAILED   {name}: {why}\n"),
    };
    let farthest_mm = farthest_m * 1000.0;
    if differences.is_empty() {
        return format!("same     {name} (nothing moved by more than {farthest_mm:.1} mm)\n");
    }
    let mut text = format!("DIFFERS  {name} ({} differences, the farthest move {farthest_mm:.1} mm)\n", differences.len());
    let mut by_kind: BTreeMap<Kind, Vec<&Difference>> = BTreeMap::new();
    for difference in differences {
        by_kind.entry(difference.kind).or_default().push(difference);
    }
    for (kind, found) in by_kind {
        text += &format!("  {kind:?}: {}\n", found.len());
        for Difference { place, detail, .. } in found.iter().take(show) {
            text += &format!("    {place}: {detail}\n");
        }
        if found.len() > show {
            text += &format!("    … and {} more\n", found.len() - show);
        }
    }
    text
}

/// Runs a command; whether all is the same, or the error that stopped it.
fn run(command: Command) -> Result<bool, String> {
    match command {
        Command::Save { folder, inputs } => {
            let saved = snapshot::save(&folder, &inputs)?;
            println!("{}\n{} files kept in {}", saved.join("\n"), saved.len(), folder.display());
            Ok(true)
        }
        Command::Check { folder, tolerance_m, show } => {
            let (mut same, mut all) = (0, 0);
            for (name, found) in snapshot::check(&folder, tolerance_m)? {
                print!("{}", words(&name, &found, show));
                same += usize::from(found.is_ok_and(|r| r.differences.is_empty()));
                all += 1;
            }
            println!("{same} of {all} files are the same");
            Ok(same == all)
        }
    }
}

fn main() -> ExitCode {
    let caller = std::env::var_os("BUILD_WORKING_DIRECTORY").map(PathBuf::from);
    match run(from_caller(Cli::parse().command, caller.as_deref())) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn difference(kind: Kind, place: &str) -> Difference {
        Difference { kind, place: place.into(), detail: "was a, is b".into() }
    }

    #[test]
    fn a_file_with_no_difference_is_one_line_with_the_farthest_move() {
        let same = Report { differences: vec![], farthest_m: 0.0042 };
        assert_eq!(words("plateau.osm", &Ok(same), 3), "same     plateau.osm (nothing moved by more than 4.2 mm)\n");
    }

    #[test]
    fn differences_are_counted_by_kind_and_only_the_first_are_shown() {
        let differences = vec![difference(Kind::Lanes, "road w1"), difference(Kind::KeyLost, "w9"), difference(Kind::Lanes, "road w2")];
        let text = words("plateau.osm", &Ok(Report { differences, farthest_m: 1.5 }), 1);
        assert_eq!(
            text,
            "DIFFERS  plateau.osm (3 differences, the farthest move 1500.0 mm)\n  Lanes: 2\n    road w1: was a, is b\n    … and 1 more\n  KeyLost: 1\n    w9: was a, is b\n"
        );
    }

    #[test]
    fn a_file_that_could_not_be_checked_says_why() {
        assert_eq!(words("bad.osm", &Err("it cannot be imported: no".into()), 3), "FAILED   bad.osm: it cannot be imported: no\n");
    }

    #[test]
    fn a_relative_path_is_read_from_where_the_command_was_typed() {
        let caller = Some(Path::new("/w/sub"));
        let save = Command::Save { folder: "snapshot".into(), inputs: vec!["a.osm".into(), "/abs/b.osm".into()] };
        let Command::Save { folder, inputs } = from_caller(save, caller) else { panic!("not save") };
        assert_eq!((folder, inputs), ("/w/sub/snapshot".into(), vec!["/w/sub/a.osm".into(), "/abs/b.osm".into()]));
        let check = Command::Check { folder: "snapshot".into(), tolerance_m: 0.01, show: 1 };
        let Command::Check { folder, .. } = from_caller(check, caller) else { panic!("not check") };
        assert_eq!(folder, PathBuf::from("/w/sub/snapshot"));
    }

    #[test]
    fn a_check_passes_only_when_every_file_is_the_same() {
        let dir = tempfile::tempdir().unwrap();
        let folder = dir.path().join("snapshot");
        let input = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/importer/crossing.osm");
        let check = || run(Command::Check { folder: folder.clone(), tolerance_m: 0.01, show: 1 });
        assert_eq!(run(Command::Save { folder: folder.clone(), inputs: vec![input] }), Ok(true));
        assert_eq!(check(), Ok(true));
        std::fs::write(folder.join("crossing.osm.json"), r#"{"left_hand":false,"junctions":[],"roads":[]}"#).unwrap();
        assert_eq!(check(), Ok(false));
        std::fs::write(folder.join("crossing.osm.json"), "{").unwrap();
        assert_eq!(check(), Ok(false), "a file that cannot be checked is no pass");
    }
}
