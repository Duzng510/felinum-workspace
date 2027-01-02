//! The environment a child is born with, which is never the environment the sidecar was started with.
//!
//! A handoff card lists variable *names* and the values stay on this side of the bridge, so the card can
//! say a child needs `XDG_CONFIG_HOME` without any wire ever carrying a credential. This module is where
//! that promise is kept: names are looked up, everything unlisted is dropped, and nothing the product
//! owns for itself rides along.

use std::collections::{BTreeSet, HashMap};
use std::process::Command;

/// The product's own namespace. A variable under it is a switch or a path this sidecar set for itself,
/// and a child that reads one changes how the sidecar behaves without being asked to: `FELINUM_AGENT_BIN`
/// names a binary, `FELINUM_ACCEPT_GOLDENS` arms a rewrite. The prefix is stripped after the allowlist is
/// applied rather than instead of it, so listing a name is not a way to reach it.
pub const HOST_PREFIX: &str = "FELINUM_";

/// What a child will receive, resolved and frozen. Held as pairs because a child's environment is a list
/// to the kernel, and a name the parent does not carry has to stay absent rather than become empty.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct EnvPlan {
    vars: Vec<(String, String)>,
}

impl EnvPlan {
    /// Resolve `allowlist` against `parent`. A name the parent does not carry is absent from the plan,
    /// because an empty value is an answer and absence is not, and a name under the product's own prefix
    /// never rides however it was listed. Order is the sorted name, so two callers holding the same set of
    /// names build a byte-identical plan and an environment change shows up as a diff.
    pub fn resolve<N, I>(allowlist: I, parent: impl IntoIterator<Item = (String, String)>) -> Self
    where
        N: AsRef<str>,
        I: IntoIterator<Item = N>,
    {
        let wanted: BTreeSet<String> = allowlist
            .into_iter()
            .map(|name| name.as_ref().to_string())
            .filter(|name| !name.starts_with(HOST_PREFIX))
            .collect();
        let values: HashMap<String, String> = parent
            .into_iter()
            .filter(|(name, _)| !name.starts_with(HOST_PREFIX))
            .collect();
        let vars = wanted
            .into_iter()
            .filter_map(|name| values.get(&name).map(|value| (name, value.clone())))
            .collect();
        Self { vars }
    }

    /// The names that survived resolution. A test and a log line both ask this, and neither should have to
    /// re-derive it from the values.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.vars.iter().map(|(name, _)| name.as_str())
    }

    pub fn get(&self, name: &str) -> Option<&str> {
        self.vars
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    /// Start the child from nothing and add only the plan. Clearing first is the point: an allowlist
    /// applied on top of an inherited environment is a filter, and a filter leaks whatever its author did
    /// not think to name.
    pub fn apply(&self, command: &mut Command) {
        command
            .env_clear()
            .envs(self.vars.iter().map(|(name, value)| (name, value)));
    }
}

#[cfg(test)]
mod tests {
    use super::{EnvPlan, HOST_PREFIX};

    fn parent() -> Vec<(String, String)> {
        [
            ("PATH", "/usr/bin"),
            ("LANG", "en_US.UTF-8"),
            ("HOME", "/set-by-the-operator"),
            ("SECRET_TOKEN", "a value that must not ride"),
            (HOST_PREFIX, "a bare prefix used as a name"),
            (
                &format!("{HOST_PREFIX}AGENT_BIN"),
                "/next/to/the/executable",
            ),
        ]
        .into_iter()
        .map(|(name, value)| (name.to_string(), value.to_string()))
        .collect()
    }

    fn listed(plan: &EnvPlan) -> Vec<String> {
        plan.names().map(str::to_string).collect()
    }

    #[test]
    fn only_listed_names_survive() {
        let plan = EnvPlan::resolve(["PATH", "LANG"], parent());
        assert_eq!(listed(&plan), ["LANG", "PATH"]);
        assert_eq!(
            plan.get("HOME"),
            None,
            "unlisted means the child never sees it"
        );
        assert_eq!(plan.get("SECRET_TOKEN"), None);
    }

    #[test]
    fn the_product_namespace_stays_home_even_when_a_card_lists_it() {
        let plan = EnvPlan::resolve(
            ["PATH", &format!("{HOST_PREFIX}AGENT_BIN"), HOST_PREFIX],
            parent(),
        );
        for name in listed(&plan) {
            assert!(
                !name.starts_with(HOST_PREFIX),
                "{name} reached a child environment"
            );
        }
        assert_eq!(listed(&plan), ["PATH"]);
    }

    #[test]
    fn a_name_the_parent_lacks_stays_absent_rather_than_empty() {
        let plan = EnvPlan::resolve(["PATH", "TERM"], parent());
        assert_eq!(plan.get("TERM"), None);
        assert_eq!(
            plan.get("PATH"),
            Some("/usr/bin"),
            "one missing neighbour must not shorten the plan"
        );
    }

    #[test]
    fn a_duplicated_name_is_one_entry_not_two() {
        let once = EnvPlan::resolve(["LANG", "PATH"], parent());
        let twice = EnvPlan::resolve(["LANG", "LANG", "PATH"], parent());
        assert_eq!(once, twice);
    }
}
