//! A team's projects, found in Linear when a pass starts, so `treadle.toml` names the team and not each project's id.

use std::path::Path;

use crate::config::{self, Config, ProjectConfig};
use crate::linear::{LINEAR_URL, LinearClient};
use crate::source::{SecretString, SourceError};

/// Where a team's projects come from: Linear, or a stand-in in a test.
pub trait ProjectLister {
    /// The id and name of every project of the team.
    fn team_projects(&self, team: &str) -> Result<Vec<(String, String)>, SourceError>;
}

impl ProjectLister for LinearClient {
    fn team_projects(&self, team: &str) -> Result<Vec<(String, String)>, SourceError> {
        LinearClient::team_projects(self, team)
    }
}

/// Adds the projects of every `[[teams]]` to `cfg.projects`. A project already listed under `[[projects]]` keeps its own
/// entry. A name in `paused_projects` that matches no project of its team is refused: a typo must not leave a project
/// running that was meant to be paused.
pub fn resolve(mut cfg: Config, lister: &dyn ProjectLister) -> Result<Config, String> {
    let mut problems = Vec::new();
    for team in cfg.teams.clone() {
        let found = lister.team_projects(&team.name).map_err(|e| format!("the projects of team {} cannot be read: {e}", team.name))?;
        for wanted in &team.paused_projects {
            if !found.iter().any(|(_, name)| name.eq_ignore_ascii_case(wanted)) {
                problems.push(format!("teams {}: paused project {wanted} is not a project of that team", team.name));
            }
        }
        for (id, name) in found {
            if cfg.projects.iter().any(|p| p.linear_project_id == id) {
                continue;
            }
            let paused = team.paused_projects.iter().any(|p| p.eq_ignore_ascii_case(&name));
            cfg.projects.push(ProjectConfig { name, linear_project_id: id, team: team.name.clone(), paused });
        }
    }
    if problems.is_empty() { Ok(cfg) } else { Err(problems.join("\n")) }
}

/// `config::load`, then the teams' projects from the real Linear. With no `[[teams]]` nothing is asked of Linear.
pub fn load_resolved(root: &Path, treadle_toml: &Path) -> Result<Config, String> {
    let cfg = config::load(root, treadle_toml).map_err(|problems| problems.join("\n"))?;
    if cfg.teams.is_empty() {
        return Ok(cfg);
    }
    let token = SecretString::from_file(&cfg.linear_token_file).map_err(|e| e.to_string())?;
    resolve(cfg, &LinearClient::new(LINEAR_URL.to_string(), token))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::TeamConfig;
    use crate::testutil::config;

    struct Fake(Result<Vec<(String, String)>, String>);

    impl ProjectLister for Fake {
        fn team_projects(&self, _team: &str) -> Result<Vec<(String, String)>, SourceError> {
            self.0.clone().map_err(SourceError::Transport)
        }
    }

    fn found(list: &[(&str, &str)]) -> Fake {
        Fake(Ok(list.iter().map(|(i, n)| (i.to_string(), n.to_string())).collect()))
    }

    fn with_team(paused: &[&str]) -> Config {
        let mut cfg = config(vec![]);
        cfg.teams = vec![TeamConfig { name: "Cityloom".into(), paused_projects: paused.iter().map(|s| s.to_string()).collect(), repo: None }];
        cfg
    }

    #[test]
    fn every_project_of_the_team_runs_unless_named_paused() {
        let cfg = resolve(with_team(&["docs"]), &found(&[("p1", "CityLoom"), ("p2", "Docs")])).unwrap();
        let got: Vec<_> = cfg.projects.iter().map(|p| (p.linear_project_id.as_str(), p.name.as_str(), p.team.as_str(), p.paused)).collect();
        assert_eq!(got, [("p1", "CityLoom", "Cityloom", false), ("p2", "Docs", "Cityloom", true)], "a paused name matches in any case");
    }

    #[test]
    fn a_project_listed_by_hand_keeps_its_own_entry() {
        let mut cfg = with_team(&[]);
        cfg.projects = vec![crate::testutil::project("p1", true)];
        let cfg = resolve(cfg, &found(&[("p1", "CityLoom"), ("p2", "Other")])).unwrap();
        assert_eq!(cfg.projects.len(), 2);
        assert!(cfg.projects[0].paused && cfg.projects[0].name == "name-p1", "the hand-written entry is untouched");
    }

    #[test]
    fn a_paused_name_that_matches_nothing_is_refused() {
        let err = resolve(with_team(&["Dcos"]), &found(&[("p2", "Docs")])).unwrap_err();
        assert!(err.contains("paused project Dcos is not a project of that team"), "{err}");
    }

    #[test]
    fn a_linear_failure_stops_the_pass_instead_of_using_an_old_list() {
        let err = resolve(with_team(&[]), &Fake(Err("down".into()))).unwrap_err();
        assert!(err.contains("projects of team Cityloom cannot be read") && err.contains("down"), "{err}");
    }
}
