//! What a map page is given to work with: its goals, its network checks and its window title.

use cityloom_map_plugin::network::Check;
use cityloom_util_design_model::goal_terms::Goal;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tools {
    /// In `Goal::ALL`'s order.
    pub goals: Vec<Goal>,
    /// In `Check::ALL`'s order.
    pub checks: Vec<Check>,
    /// Whether the page has "Does it work?".
    pub verdicts: bool,
    /// The message of the page's window title.
    pub title: &'static str,
}

impl Tools {
    /// Every goal and check, with the verdicts: the city map page.
    pub fn all() -> Tools {
        Tools { goals: Goal::ALL.to_vec(), checks: Check::ALL.to_vec(), verdicts: true, title: "map-page-title" }
    }

    /// Only these, with no verdicts. An id that is none is left out.
    pub fn only(goals: &[&str], checks: &[&str], title: &'static str) -> Tools {
        Tools {
            goals: Goal::ALL.into_iter().filter(|g| goals.contains(&g.id())).collect(),
            checks: Check::ALL.into_iter().filter(|c| checks.contains(&c.id())).collect(),
            verdicts: false,
            title,
        }
    }

    /// `all()` less these.
    pub fn without(goals: &[&str], checks: &[&str]) -> Tools {
        let mut tools = Tools::all();
        tools.goals.retain(|g| !goals.contains(&g.id()));
        tools.checks.retain(|c| !checks.contains(&c.id()));
        tools
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_id_that_is_no_goal_or_check_is_left_out() {
        let tools = Tools::only(&["nonsense"], &["nonsense"], "t");
        assert!(tools.goals.is_empty() && tools.checks.is_empty(), "{tools:?}");
        assert!(!tools.verdicts);
        assert_eq!(tools.title, "t");
    }

    #[test]
    fn what_is_given_keeps_the_fixed_order() {
        let tools = Tools::only(&["buses", "through-traffic"], &["walking", "cycling"], "t");
        assert_eq!(tools.goals, [Goal::ThroughTraffic, Goal::Buses]);
        assert_eq!(tools.checks, [Check::Cycling, Check::Walking]);
    }

    #[test]
    fn nothing_taken_away_is_everything() {
        assert_eq!(Tools::without(&[], &[]), Tools::all());
        assert_eq!((Tools::all().goals, Tools::all().checks), (Goal::ALL.to_vec(), Check::ALL.to_vec()));
        assert!(Tools::all().verdicts);
        assert_eq!(Tools::all().title, "map-page-title");
    }

    #[test]
    fn what_is_taken_away_is_gone_and_the_rest_keeps_its_order() {
        let tools = Tools::without(&["buses"], &["transit", "cycling", "routes", "route-stops"]);
        assert_eq!(tools.goals, [Goal::ThroughTraffic, Goal::SchoolRoute]);
        assert_eq!(tools.checks, [Check::Access, Check::Crossings, Check::Lanes, Check::Walking]);
        assert!(tools.verdicts);
    }
}
