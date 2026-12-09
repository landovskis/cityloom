//! Network policy of a sandbox and the `sbx create` argument vector (RULING 8, in the task report).
//!
//! What `sbx` can do: rules are global or scoped to one sandbox; a deny beats an allow; the global policy is the
//! user's (here `default-deny-all`, but it may be allow-all or balanced). There is no per-sandbox default mode, so
//! "only these hosts" cannot be built from a sandbox-scoped deny of everything plus allows. The construction is:
//!
//! * `Network::None`: a sandbox-scoped deny of `**` (at creation with `--deny-network`, or added by `set_network`),
//!   which beats every allow, the sandbox's own provider rules included; the allow rules that Treadle added are
//!   removed; the result is checked with `sbx policy check`, and a host still allowed is an error.
//! * `Network::Registries(hosts)`: sandbox-scoped allow rules for the hosts. Only sound while the global default
//!   denies, so `set_network` first checks that an unlisted canary host is denied for the sandbox and refuses
//!   otherwise.
//! * `Network::Provider`: whatever a station sandbox has (the provider's own kit rules); no extra flag.

use super::{CommandRunner, ExecOutput, QUICK_TIMEOUT, SandboxError, SandboxSpec, Sbx, failure};

/// What a sandbox may reach.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Network {
    /// Nothing (a sandbox-scoped deny of every host).
    None,
    #[allow(dead_code)] // built by the code flow's fetch step (a later task of phase 2f)
    /// Exactly these package-registry hosts (`host` or `host:port`), for the fetch step.
    Registries(Vec<String>),
    /// The model provider only, as the station sandboxes have it.
    #[default]
    Provider,
}

/// A host nothing allows: a Registries sandbox must be denied it, and a None sandbox a registry.
const CANARY_UNLISTED: &str = "treadle-canary.invalid";
const CANARY_REGISTRY: &str = "registry.npmjs.org";
const ALL_HOSTS: &str = "**";

/// A host pattern `sbx policy allow network` takes, without anything that widens it or splits the argument.
fn valid_host(host: &str) -> bool {
    !host.is_empty()
        && !host.starts_with(['-', '*', '.'])
        && host.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | ':'))
        && host.contains('.')
}

/// A path `sbx create` takes as `HOST:TARGET:ro`: absolute, and without the `:` that separates the parts.
fn valid_mount_path(path: &str) -> bool {
    path.starts_with('/') && !path.contains([':', '\n', '\0']) && !path.split('/').any(|part| part == "..")
}

/// The `sbx create` argument vector. A spec with the default network and no mounts gives exactly the vector the
/// station sandboxes always had.
pub(super) fn create_args(spec: &SandboxSpec) -> Result<Vec<String>, SandboxError> {
    let mut args: Vec<String> = ["create", "claude"].iter().map(|s| s.to_string()).collect();
    args.push(spec.source_repo.to_string_lossy().into_owned());
    for (host, inside) in &spec.read_only_mounts {
        let host = host.to_string_lossy();
        if !valid_mount_path(&host) || !valid_mount_path(inside) {
            return Err(SandboxError::Failed(format!("a read-only mount needs absolute paths without ':' or '..': {host} -> {inside}")));
        }
        args.push(format!("{host}:{inside}:ro"));
    }
    let tail = ["--clone", "--name", &spec.name, "--skills", "off", "--static-mcp", "none", "--cpus", &spec.cpus.to_string(), "--memory", &spec.memory];
    args.extend(tail.iter().map(|s| s.to_string()));
    if spec.network == Network::None {
        args.extend(["--deny-network".to_string(), ALL_HOSTS.to_string()]);
    }
    args.push("--no-progress".into());
    Ok(args)
}

/// What the check of one host in one sandbox says.
fn allowed(output: &ExecOutput) -> Result<bool, SandboxError> {
    if output.status != 0 {
        return Err(SandboxError::Failed(failure("policy check", output)));
    }
    let answer: serde_json::Value = serde_json::from_str(&output.stdout).map_err(|e| SandboxError::Failed(format!("sbx policy check gave no answer: {e}")))?;
    answer["allowed"].as_bool().ok_or_else(|| SandboxError::Failed("sbx policy check did not say allowed or not".into()))
}

impl<R: CommandRunner> Sbx<R> {
    fn ok(&self, args: &[&str]) -> Result<ExecOutput, SandboxError> {
        let output = self.sbx(args, QUICK_TIMEOUT)?;
        if output.status == 0 { Ok(output) } else { Err(SandboxError::Failed(failure(args[0], &output))) }
    }

    fn host_allowed(&self, name: &str, host: &str) -> Result<bool, SandboxError> {
        allowed(&self.sbx(&["policy", "check", "network", "--json", "--sandbox", name, host], QUICK_TIMEOUT)?)
    }

    /// The sandbox-scoped network rules that apply to `name`.
    fn scoped_rules(&self, name: &str) -> Result<Vec<serde_json::Value>, SandboxError> {
        let output = self.ok(&["policy", "ls", name, "--json", "--type", "network"])?;
        let listing: serde_json::Value =
            serde_json::from_str(&output.stdout).map_err(|e| SandboxError::Failed(format!("sbx policy ls gave no listing: {e}")))?;
        let scope = format!("sandbox:{name}");
        let rules = listing["rules"].as_array().ok_or_else(|| SandboxError::Failed("sbx policy ls gave no rules".into()))?;
        Ok(rules.iter().filter(|r| r["scope"] == scope.as_str() && r["resource_type"] == "network").cloned().collect())
    }

    pub(super) fn apply_network(&self, name: &str, network: &Network) -> Result<(), SandboxError> {
        match network {
            Network::Provider => Err(SandboxError::Failed("a sandbox's network can be set to none or to registries, not back to the provider".into())),
            Network::Registries(hosts) => {
                if hosts.is_empty() || !hosts.iter().all(|h| valid_host(h)) {
                    return Err(SandboxError::Failed("the registry hosts must be exact or wildcard host names".into()));
                }
                // Without a deny-by-default global policy the allow rules would not be "only these hosts".
                if self.host_allowed(name, CANARY_UNLISTED)? {
                    return Err(SandboxError::Failed("the global network policy does not deny by default: no registries-only sandbox".into()));
                }
                self.ok(&["policy", "allow", "network", "--sandbox", name, &hosts.join(",")]).map(|_| ())
            }
            Network::None => {
                let rules = self.scoped_rules(name)?;
                let denied_all = rules.iter().any(|r| r["decision"] == "deny" && r["resources"].as_array().is_some_and(|l| l.iter().any(|h| h == ALL_HOSTS)));
                // The deny first: from that moment nothing is reachable, whatever else fails.
                if !denied_all {
                    self.ok(&["policy", "deny", "network", "--sandbox", name, ALL_HOSTS, "--protocol", "tcp,udp"])?;
                }
                // Then the allow rules Treadle added (editable); the kit's own provider rules are not editable.
                for rule in rules.iter().filter(|r| r["decision"] == "allow" && r["editable"] == true) {
                    let id = rule["id"].as_str().ok_or_else(|| SandboxError::Failed("a policy rule has no id".into()))?;
                    self.ok(&["policy", "rm", "network", "--sandbox", name, "--id", id])?;
                }
                if self.host_allowed(name, CANARY_REGISTRY)? {
                    return Err(SandboxError::Failed("the sandbox can still reach a registry after set_network none".into()));
                }
                Ok(())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sandbox::Sandbox;
    use std::cell::RefCell;
    use std::collections::VecDeque;
    use std::time::Duration;

    struct Fake {
        calls: RefCell<Vec<Vec<String>>>,
        answers: RefCell<VecDeque<Result<ExecOutput, SandboxError>>>,
    }
    impl Fake {
        fn new(answers: Vec<Result<ExecOutput, SandboxError>>) -> Fake {
            Fake { calls: RefCell::default(), answers: RefCell::new(answers.into()) }
        }
        fn argv(&self) -> Vec<String> {
            self.calls.borrow().iter().map(|c| c.join(" ")).collect()
        }
    }
    impl CommandRunner for &Fake {
        fn run(&self, program: &str, args: &[String], _: Option<&str>, _: Duration) -> Result<ExecOutput, SandboxError> {
            assert_eq!(program, "sbx");
            self.calls.borrow_mut().push(args.to_vec());
            self.answers.borrow_mut().pop_front().expect("an unexpected extra call")
        }
    }
    fn out(status: i32, stdout: &str) -> Result<ExecOutput, SandboxError> {
        Ok(ExecOutput { status, stdout: stdout.into(), stderr: String::new() })
    }
    fn spec(network: Network) -> SandboxSpec {
        SandboxSpec { name: "g1".into(), source_repo: "/src/repo".into(), cpus: 2, memory: "4g".into(), network, read_only_mounts: vec![] }
    }
    const DENIED: &str = r#"{"allowed": false, "target": "x:443"}"#;
    const ALLOWED: &str = r#"{"allowed": true, "target": "x:443"}"#;
    /// `sbx policy ls g1 --json`: the kit's own rule (not editable) and a rule Treadle added.
    const RULES: &str = r#"{"rules": [
      {"id": "kit1", "scope": "sandbox:g1", "resource_type": "network", "decision": "allow", "editable": false, "resources": ["api.anthropic.com:443"]},
      {"id": "mine1", "scope": "sandbox:g1", "resource_type": "network", "decision": "allow", "editable": true, "resources": ["registry.npmjs.org"]},
      {"id": "global", "scope": "global", "resource_type": "network", "decision": "deny", "editable": false, "resources": ["**"]}]}"#;

    #[test]
    fn create_with_no_network_builds_the_deny_all_arguments() {
        let args = create_args(&spec(Network::None)).unwrap();
        let text = args.join(" ");
        assert!(text.contains("--deny-network **"), "{text}");
        assert!(!text.contains("--allow-network") && !text.contains("--publish"));
        assert_eq!(args.last().unwrap(), "--no-progress");
        let mounted = SandboxSpec { read_only_mounts: vec![("/opt/main".into(), "/opt/treadle/main".into())], ..spec(Network::None) };
        assert_eq!(create_args(&mounted).unwrap()[3], "/opt/main:/opt/treadle/main:ro");
        for bad in [("rel", "/in"), ("/h:x", "/in"), ("/h", "/in:rw"), ("/h", "/in/../x")] {
            let bad = SandboxSpec { read_only_mounts: vec![(bad.0.into(), bad.1.into())], ..spec(Network::None) };
            assert!(create_args(&bad).is_err());
        }
    }

    #[test]
    fn existing_station_sandboxes_are_unchanged() {
        let expected: Vec<String> = "create claude /src/repo --clone --name g1 --skills off --static-mcp none --cpus 2 --memory 4g --no-progress"
            .split(' ')
            .map(String::from)
            .collect();
        assert_eq!(create_args(&spec(Network::Provider)).unwrap(), expected);
        assert_eq!(Network::default(), Network::Provider);
        // And a registries sandbox is created the same way: its allow rules come from set_network.
        assert_eq!(create_args(&spec(Network::Registries(vec!["registry.npmjs.org".into()]))).unwrap(), expected);
    }

    #[test]
    fn registries_are_allowed_only_while_fetching() {
        let fake = Fake::new(vec![out(0, DENIED), out(0, "")]);
        let sbx = Sbx::new(&fake);
        sbx.set_network("g1", &Network::Registries(vec!["registry.npmjs.org".into(), "crates.io:443".into()])).unwrap();
        assert_eq!(
            fake.argv(),
            ["policy check network --json --sandbox g1 treadle-canary.invalid", "policy allow network --sandbox g1 registry.npmjs.org,crates.io:443"]
        );
        // A global policy that allows the canary is not deny-by-default: refused, and nothing is allowed.
        let fake = Fake::new(vec![out(0, ALLOWED)]);
        assert!(matches!(Sbx::new(&fake).set_network("g1", &Network::Registries(vec!["crates.io".into()])), Err(SandboxError::Failed(_))));
        assert_eq!(fake.calls.borrow().len(), 1);
        // Hosts that widen the rule or split the argument are refused before any call.
        for bad in ["**", "*.io", "a b.com", "-x.com", "a,b.com", "", "localhost"] {
            let fake = Fake::new(vec![]);
            assert!(Sbx::new(&fake).set_network("g1", &Network::Registries(vec![bad.into()])).is_err(), "{bad}");
        }
        assert!(Sbx::new(&Fake::new(vec![])).set_network("g1", &Network::Registries(vec![])).is_err());
    }

    #[test]
    fn set_network_none_removes_the_rules() {
        let fake = Fake::new(vec![out(0, RULES), out(0, ""), out(0, ""), out(0, DENIED)]);
        Sbx::new(&fake).set_network("g1", &Network::None).unwrap();
        assert_eq!(
            fake.argv(),
            [
                "policy ls g1 --json --type network",
                "policy deny network --sandbox g1 ** --protocol tcp,udp",
                "policy rm network --sandbox g1 --id mine1",
                "policy check network --json --sandbox g1 registry.npmjs.org"
            ]
        );
        // The kit's rule (not editable) and the global one are never removed.
        assert!(!fake.argv().iter().any(|a| a.contains("kit1") || a.contains("global")));
    }

    #[test]
    fn a_failed_set_network_fails_closed() {
        // The deny cannot be added: an error, so the caller must not run branch code.
        let fake = Fake::new(vec![out(0, RULES), out(1, "")]);
        assert!(matches!(Sbx::new(&fake).set_network("g1", &Network::None), Err(SandboxError::Failed(_))));
        // A rule that cannot be removed.
        let fake = Fake::new(vec![out(0, RULES), out(0, ""), out(1, "")]);
        assert!(Sbx::new(&fake).set_network("g1", &Network::None).is_err());
        // A registry that is still reachable afterwards.
        let fake = Fake::new(vec![out(0, RULES), out(0, ""), out(0, ""), out(0, ALLOWED)]);
        assert!(Sbx::new(&fake).set_network("g1", &Network::None).is_err());
        // An unreadable listing or check, and a timeout.
        assert!(Sbx::new(&Fake::new(vec![out(0, "not json")])).set_network("g1", &Network::None).is_err());
        assert!(Sbx::new(&Fake::new(vec![out(0, RULES), out(0, ""), out(0, ""), out(0, "{}")])).set_network("g1", &Network::None).is_err());
        assert_eq!(Sbx::new(&Fake::new(vec![Err(SandboxError::TimedOut)])).set_network("g1", &Network::None), Err(SandboxError::TimedOut));
        // The provider is not a state a running sandbox can be put back into.
        assert!(Sbx::new(&Fake::new(vec![])).set_network("g1", &Network::Provider).is_err());
    }

    #[test]
    fn a_none_sandbox_already_denied_is_not_denied_twice() {
        let rules = r#"{"rules": [{"id": "d", "scope": "sandbox:g1", "resource_type": "network", "decision": "deny", "editable": true, "resources": ["**"]}]}"#;
        let fake = Fake::new(vec![out(0, rules), out(0, DENIED)]);
        Sbx::new(&fake).set_network("g1", &Network::None).unwrap();
        assert_eq!(fake.calls.borrow().len(), 2);
    }

    #[test]
    fn provision_sh_has_valid_bash_syntax() {
        let script = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("sandbox/provision.sh");
        let out = std::process::Command::new("bash").arg("-n").arg(&script).output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        let text = std::fs::read_to_string(&script).unwrap();
        assert!(text.contains("set -euo pipefail"));
        assert!(text.lines().last().unwrap().starts_with("echo \"DATABASE_URL="));
    }

    #[test]
    fn provision_sh_takes_only_a_role_and_checks_it_first() {
        let script = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("sandbox/provision.sh");
        for args in [vec![], vec!["other"], vec!["gate", "extra"], vec![""], vec!["gate;id"]] {
            let out = std::process::Command::new("bash").arg(&script).args(&args).output().unwrap();
            assert_eq!(out.status.code(), Some(64), "{args:?}: {}", String::from_utf8_lossy(&out.stderr));
            assert!(out.stdout.is_empty(), "no output on stdout for a refused argument");
        }
        // The check precedes everything with a side effect.
        let text = std::fs::read_to_string(&script).unwrap();
        let check = text.find("gate | app) ;;").unwrap();
        for effect in ["apt-get", "cargo install", "mkdir", "ln -s", "pg_ctl", "npx"] {
            assert!(text.find(effect).unwrap() > check, "{effect} before the role check");
        }
    }
}
