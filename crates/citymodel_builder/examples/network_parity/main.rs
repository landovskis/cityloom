//! Whether the importer still makes the same street networks: `save` keeps what it makes of some OpenStreetMap files,
//! and `check` imports them again, with the importer as it is then, and says what differs.

mod diff;
mod graph;
mod keys;
mod lanes;
mod snapshot;

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::process::ExitCode;

use citymodel_builder::importer::{graph_differences, lane_differences};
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
    /// Read the lanes of every way of OSM files by our own rules and by osm2streets', and say where they differ; fails
    /// when any does.
    Lanes {
        #[arg(required = true)]
        inputs: Vec<PathBuf>,
        /// How many groups of ways that differ alike to show for each file.
        #[arg(long, default_value_t = 20)]
        show: usize,
        /// How many ways of each group to name.
        #[arg(long, default_value_t = 3)]
        ids: usize,
    },
    /// Make the street graph of OSM files our own way and osm2streets' way, and say where they differ after each step;
    /// fails when any does.
    Graph {
        #[arg(required = true)]
        inputs: Vec<PathBuf>,
        /// How many differences of each kind to show for each step of each file.
        #[arg(long, default_value_t = 3)]
        show: usize,
        /// How many groups of roads joined on one side only to show for each file, by the tags that differ.
        #[arg(long, default_value_t = 20)]
        groups: usize,
    },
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
        Command::Lanes { inputs, show, ids } => {
            let mut same = true;
            for (name, file) in snapshot::osm_files(&inputs)? {
                match snapshot::read(&file).and_then(|osm| snapshot::guarded(|| lane_differences(&osm))) {
                    Ok(check) => {
                        println!("{name}: {} of {} ways differ{}", check.differences.len(), check.ways, lanes::undecided(&check.undecided, ids));
                        print!("{}", lanes::words(&check.differences, show, ids));
                        same &= check.differences.is_empty();
                    }
                    Err(why) => {
                        println!("{name}: FAILED: {why}");
                        same = false;
                    }
                }
            }
            Ok(same)
        }
        Command::Graph { inputs, show, groups } => {
            let mut same = true;
            for (name, file) in snapshot::osm_files(&inputs)? {
                match snapshot::read(&file).and_then(|osm| snapshot::guarded(|| graph_differences(&osm))) {
                    Ok(check) => {
                        println!("{name}: {} differences in a graph of {} roads", check.differences.len(), check.roads);
                        print!("{}{}", graph::words(&check.differences, show), graph::join_words(&check.joins, groups));
                        same &= check.differences.is_empty();
                    }
                    Err(why) => {
                        println!("{name}: FAILED: {why}");
                        same = false;
                    }
                }
            }
            Ok(same)
        }
    }
}

fn main() -> ExitCode {
    match run(Cli::parse().command) {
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
    fn a_file_that_cannot_be_read_is_no_pass() {
        let dir = tempfile::tempdir().unwrap();
        let bad = dir.path().join("bad.osm");
        std::fs::write(&bad, "no map").unwrap();
        assert_eq!(run(Command::Lanes { inputs: vec![bad.clone()], show: 1, ids: 1 }), Ok(false));
        assert_eq!(run(Command::Graph { inputs: vec![bad], show: 1, groups: 1 }), Ok(false));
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
