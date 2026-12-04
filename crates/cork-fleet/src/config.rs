//! The fleet on one machine, `workers.toml` (HANDOFF 16.2): which pools run
//! here, on which model, how many, and over which channels. A team (24) is
//! the same thing with a name, built for one project: its pools' selects
//! are read inside the project, and it works in the project's folder.

use crate::catalog::{Catalog, Model, check_name, check_usage, is_json, tier_keywords};
use cork_core::channel::ChannelSelector;
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const DEFAULT_MAX_WORKERS: usize = 16;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawFleetFile {
    fleet: RawFleet,
    #[serde(default)]
    pool: BTreeMap<String, RawPool>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawFleet {
    name: String,
    models: String,
    max_workers: Option<usize>,
    metrics_port: Option<u16>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawPool {
    model: String,
    select: Option<RawSelect>,
    count: Option<usize>,
    min: Option<usize>,
    max: Option<usize>,
    lease: Option<String>,
    max_runtime: Option<String>,
    command: Option<Vec<String>>,
    usage: Option<String>,
    skill: Option<String>,
    keywords: Option<Vec<String>>,
    #[serde(default)]
    env: BTreeMap<String, String>,
    cwd: Option<String>,
    from: Option<String>,
    #[serde(default)]
    exclusive: bool,
    autoscale: Option<RawAutoscale>,
}

/// `select = "work/"` or `select = ["work/*/tests", "ci/**"]` (HANDOFF 19.6).
#[derive(Deserialize)]
#[serde(untagged)]
enum RawSelect {
    One(String),
    Many(Vec<String>),
}

/// The channel only the lead pool may take (HANDOFF 17.1, 19.6).
pub const LEAD_CHANNEL: &str = "features";

/// `[team.<name>]` (HANDOFF 24.3): a named set of pools, the same pools a
/// fleet file has.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawTeam {
    max_workers: Option<usize>,
    metrics_port: Option<u16>,
    #[serde(default)]
    pool: BTreeMap<String, RawPool>,
}

/// A team pool's `select` when it names none (24.3).
pub const DEFAULT_TEAM_SELECT: &str = "work/";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawAutoscale {
    target_ready_per_worker: f64,
    idle_after: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Autoscale {
    pub target_ready_per_worker: f64,
    pub idle_after: Duration,
}

/// One pool, resolved against the catalog.
#[derive(Debug, Clone, PartialEq)]
pub struct Pool {
    pub name: String,
    pub model: Model,
    pub select: ChannelSelector,
    pub count: usize,
    pub min: usize,
    pub max: usize,
    pub lease: Option<Duration>,
    pub max_runtime: Option<Duration>,
    /// The command to run, `{model}` and `{pool}` filled in.
    pub command: Vec<String>,
    /// The usage parser for the command's output: the pool's, else the
    /// model's (21.5).
    pub usage: Option<String>,
    /// The built-in skill its agents get as `$CORK_SKILL` (22): the pool's
    /// `skill =`, else `lead` for the pool on `features/`, else `worker`.
    pub skill: String,
    /// What this pool covers: its (maybe narrowed) keywords and its tiers.
    pub covers: BTreeSet<String>,
    pub env: BTreeMap<String, String>,
    pub cwd: Option<PathBuf>,
    /// Whose tasks to take: `None` for the fleet's person, `*` for anyone.
    pub from: Option<String>,
    pub exclusive: bool,
    pub autoscale: Option<Autoscale>,
}

impl Pool {
    /// What a running worker of this pool looks like; a change means
    /// `reload` must drain the old workers and start new ones (16.5).
    pub fn worker_shape(
        &self,
    ) -> (
        String,
        &[String],
        &BTreeMap<String, String>,
        &Option<PathBuf>,
    ) {
        (self.model.name.clone(), &self.command, &self.env, &self.cwd)
    }

    pub fn same_workers(&self, other: &Pool) -> bool {
        self.worker_shape() == other.worker_shape()
            && self.usage == other.usage
            && self.skill == other.skill
            && self.lease == other.lease
            && self.max_runtime == other.max_runtime
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Fleet {
    /// The fleet's name; for a team, its project's name (24.10).
    pub name: String,
    /// The team this fleet was built from, if it is a team (24).
    pub team: Option<String>,
    pub max_workers: usize,
    /// Serve the supervisor's `/metrics` on this loopback port (18.4).
    pub metrics_port: Option<u16>,
    pub pools: BTreeMap<String, Pool>,
    pub catalog: Catalog,
    pub models_path: PathBuf,
    pub config_path: PathBuf,
}

impl Fleet {
    /// Read `workers.toml` (or `.json`) and the catalog it names, and check
    /// both. Unknown keywords, models and names are refused (16.6).
    pub fn load(path: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path)
            .map_err(|e| format!("could not read {}: {e}", path.display()))?;
        let raw: RawFleetFile = if is_json(path) {
            serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?
        } else {
            toml::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?
        };
        let dir = path.parent().unwrap_or(Path::new("."));
        let models_path = dir.join(&raw.fleet.models);
        let catalog = Catalog::load(&models_path)?;
        Self::build(raw, catalog, dir, models_path, path.to_path_buf())
            .map_err(|e| format!("{}: {e}", path.display()))
    }

    /// Pools whose command still reads a skill from a file, the way configs
    /// written before 22 did (`cork-skill.md`, `skills/cork-lead/SKILL.md`).
    /// Such a copy goes stale when `cork` is upgraded, so `workers up` warns.
    pub fn old_skill_files(&self) -> Vec<String> {
        self.pools
            .values()
            .filter(|p| {
                p.command
                    .iter()
                    .any(|a| a.contains("cork-skill.md") || a.contains("skills/cork-lead/SKILL.md"))
            })
            .map(|p| {
                format!(
                    "pool `{}` reads its skill from a file, which goes stale when cork is \
                     upgraded. Replace that path with \"$CORK_SKILL\" (it holds the pool's \
                     `{}` skill), or rerun `cork init --force`. See `cork skill`.",
                    p.name, p.skill
                )
            })
            .collect()
    }

    /// Build the team `team` for `project` from its `[team.<name>]` table
    /// (24.3). Its pools' selects are read inside the project: `work/` is
    /// `<project>/work/`. `source` is the file the team came from.
    pub fn team(
        project: &str,
        team: &str,
        table: toml::Table,
        catalog: Catalog,
        source: &Path,
        models_path: PathBuf,
    ) -> Result<Self, String> {
        check_name("team", team)?;
        let raw: RawTeam = toml::Value::Table(table)
            .try_into()
            .map_err(|e| format!("team `{team}` in {}: {e}", source.display()))?;
        let raw = RawFleetFile {
            fleet: RawFleet {
                name: project.to_string(),
                models: String::new(),
                max_workers: raw.max_workers,
                metrics_port: raw.metrics_port,
            },
            pool: raw.pool,
        };
        let dir = source.parent().unwrap_or(Path::new("."));
        let mut f = Self::build_in(
            raw,
            catalog,
            dir,
            models_path,
            source.to_path_buf(),
            Some(project),
        )
        .map_err(|e| format!("team `{team}` in {}: {e}", source.display()))?;
        f.team = Some(team.to_string());
        Ok(f)
    }

    /// Build from strings, for tests: `models` is TOML.
    pub fn parse(workers_toml: &str, models_toml: &str) -> Result<Self, String> {
        let raw: RawFleetFile = toml::from_str(workers_toml).map_err(|e| e.to_string())?;
        let catalog = Catalog::parse_toml(models_toml)?;
        Self::build(
            raw,
            catalog,
            Path::new("."),
            PathBuf::from("models.toml"),
            PathBuf::from("workers.toml"),
        )
    }

    fn build(
        raw: RawFleetFile,
        catalog: Catalog,
        dir: &Path,
        models_path: PathBuf,
        config_path: PathBuf,
    ) -> Result<Self, String> {
        Self::build_in(raw, catalog, dir, models_path, config_path, None)
    }

    fn build_in(
        raw: RawFleetFile,
        catalog: Catalog,
        dir: &Path,
        models_path: PathBuf,
        config_path: PathBuf,
        project: Option<&str>,
    ) -> Result<Self, String> {
        check_name(
            if project.is_some() {
                "project"
            } else {
                "fleet"
            },
            &raw.fleet.name,
        )?;
        let max_workers = raw.fleet.max_workers.unwrap_or(DEFAULT_MAX_WORKERS);
        if max_workers == 0 {
            return Err(if project.is_some() {
                "max_workers must be at least 1"
            } else {
                "fleet.max_workers must be at least 1"
            }
            .into());
        }
        let mut pools = BTreeMap::new();
        let mut total = 0;
        for (name, p) in raw.pool {
            check_name("pool", &name)?;
            let pool = build_pool(&name, p, &catalog, dir, max_workers, project)?;
            total += pool.count;
            pools.insert(name, pool);
        }
        if total > max_workers {
            return Err(format!(
                "pool counts add up to {total}, over {}max_workers {max_workers}",
                if project.is_some() { "" } else { "fleet." }
            ));
        }
        Ok(Self {
            name: raw.fleet.name,
            team: None,
            max_workers,
            metrics_port: raw.fleet.metrics_port,
            pools,
            catalog,
            models_path,
            config_path,
        })
    }
}

fn build_pool(
    name: &str,
    p: RawPool,
    catalog: &Catalog,
    dir: &Path,
    max_workers: usize,
    project: Option<&str>,
) -> Result<Pool, String> {
    let model = catalog
        .models
        .get(&p.model)
        .ok_or_else(|| format!("pool `{name}`: no model `{}` in the catalog", p.model))?
        .clone();
    if project.is_some() && p.cwd.is_some() {
        return Err(format!(
            "pool `{name}`: a team's pools always work in the team's folder; drop `cwd`"
        ));
    }
    let parts = match (&p.select, project) {
        (Some(RawSelect::One(s)), _) => vec![s.clone()],
        (Some(RawSelect::Many(v)), _) => v.clone(),
        (None, Some(_)) => vec![DEFAULT_TEAM_SELECT.to_string()],
        (None, None) => return Err(format!("pool `{name}`: missing field `select`")),
    };
    let select = ChannelSelector::parse_all(&parts)
        .map_err(|e| format!("pool `{name}`: select: {}", e.message))?;
    // A team reads its selects inside its project (24.3): `work/` is
    // `<project>/work/`, so it can never name another project's channels.
    let select = match project {
        None => select,
        Some(pr) => {
            let inside: Vec<String> = parts
                .iter()
                .map(|s| {
                    let s = s.trim();
                    match s.strip_prefix('!') {
                        Some(rest) => format!("!{pr}/{}", rest.trim_start_matches('/')),
                        None => format!("{pr}/{}", s.trim_start_matches('/')),
                    }
                })
                .collect();
            ChannelSelector::parse_all(&inside)
                .map_err(|e| format!("pool `{name}`: select: {}", e.message))?
        }
    };
    // The lead stays alone on features, every project's included (19.6,
    // 23.6): only a pool that names `features/`, `*/features/` or
    // `<project>/features/` may match them. Any other pool must keep clear
    // of them or exclude them. A team's pool is told in its own words,
    // inside its project (24.3).
    let lead = select.includes().iter().any(|p| p.is_lead());
    if !lead && let Some(exclude) = select.reaches_lead() {
        let inside = |s: &str| match project {
            Some(pr) => s.replace(&format!("{pr}/"), ""),
            None => s.to_string(),
        };
        let exclude = inside(&exclude);
        let channel = exclude.trim_start_matches('!');
        let shown = match project {
            Some(_) => parts.join(","),
            None => select.to_string(),
        };
        return Err(format!(
            "pool `{name}`: select `{shown}` can match {channel}, which only the lead pool takes; \
             add \"{exclude}\" to its select, or name \"{channel}\" to make it the lead pool"
        ));
    }
    let count = p.count.unwrap_or(1);
    let min = p.min.unwrap_or(0);
    let max = p.max.unwrap_or(max_workers.max(count));
    if min > max || count < min || count > max {
        return Err(format!(
            "pool `{name}`: needs min <= count <= max, got {min} <= {count} <= {max}"
        ));
    }
    let keywords: BTreeSet<String> = match &p.keywords {
        None => model.keywords.clone(),
        Some(list) => {
            let mut out = BTreeSet::new();
            for w in list {
                let k = catalog
                    .resolve(w)
                    .map_err(|e| format!("pool `{name}`: {e}"))?;
                if !model.keywords.contains(&k) {
                    return Err(format!(
                        "pool `{name}`: keywords may only narrow model `{}`, which lacks `{k}`",
                        model.name
                    ));
                }
                out.insert(k);
            }
            out
        }
    };
    let mut covers = keywords;
    covers.extend(tier_keywords(model.tier));
    let command: Vec<String> = p
        .command
        .clone()
        .unwrap_or_else(|| model.command.clone())
        .into_iter()
        .map(|a| a.replace("{model}", &model.name).replace("{pool}", name))
        .collect();
    if command.is_empty() || command[0].is_empty() {
        return Err(format!("pool `{name}`: empty command"));
    }
    check_usage(&format!("pool `{name}`"), &p.usage)?;
    let usage = p.usage.clone().or_else(|| model.usage.clone());
    let skill = match &p.skill {
        Some(s) if cork_core::skills::get(s).is_none() => {
            return Err(format!(
                "pool `{name}`: no skill `{s}`; Cork has {}",
                cork_core::skills::names()
            ));
        }
        Some(s) => s.clone(),
        None if lead => cork_core::skills::LEAD.to_string(),
        None => cork_core::skills::WORKER.to_string(),
    };
    let dur = |what: &str, s: &Option<String>| -> Result<Option<Duration>, String> {
        s.as_deref()
            .map(|s| parse_duration(s).map_err(|e| format!("pool `{name}`: {what}: {e}")))
            .transpose()
    };
    let autoscale = match p.autoscale {
        None => None,
        Some(a) => {
            if !(a.target_ready_per_worker.is_finite() && a.target_ready_per_worker > 0.0) {
                return Err(format!(
                    "pool `{name}`: autoscale.target_ready_per_worker must be > 0"
                ));
            }
            Some(Autoscale {
                target_ready_per_worker: a.target_ready_per_worker,
                idle_after: parse_duration(&a.idle_after)
                    .map_err(|e| format!("pool `{name}`: autoscale.idle_after: {e}"))?,
            })
        }
    };
    if let Some(f) = &p.from
        && f != "*"
    {
        cork_core::actor::validate_name("from", f).map_err(|e| e.message)?;
    }
    Ok(Pool {
        name: name.to_string(),
        select,
        count,
        min,
        max,
        lease: dur("lease", &p.lease)?,
        max_runtime: dur("max_runtime", &p.max_runtime)?,
        command,
        usage,
        skill,
        covers,
        env: p.env,
        cwd: p.cwd.map(|c| dir.join(c)),
        from: p.from,
        exclusive: p.exclusive,
        autoscale,
        model,
    })
}

/// `500ms`, `30s`, `5m`, `2h`; a bare number is seconds.
pub fn parse_duration(s: &str) -> Result<Duration, String> {
    let s = s.trim();
    let split = s
        .find(|c: char| !c.is_ascii_digit() && c != '.')
        .unwrap_or(s.len());
    let (n, unit) = s.split_at(split);
    let bad = || format!("bad duration `{s}`: use 500ms, 30s, 5m or 2h");
    let n: f64 = n.parse().map_err(|_| bad())?;
    let ms = match unit {
        "ms" => n,
        "" | "s" => n * 1_000.0,
        "m" => n * 60_000.0,
        "h" => n * 3_600_000.0,
        _ => return Err(bad()),
    };
    Ok(Duration::from_millis(ms as u64))
}

#[cfg(test)]
pub(crate) const EXAMPLE_WORKERS: &str = r#"
[fleet]
name = "dev"
models = "models.toml"
max_workers = 12

[pool.strong]
model = "opus"
select = "work/"
count = 2
min = 0
max = 6
lease = "10m"
max_runtime = "2h"

[pool.fast]
model = "haiku"
select = "work/"
count = 5
max = 10

[pool.review]
model = "reviewer"
select = "work/"
count = 1
"#;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::EXAMPLE;

    #[test]
    fn parses_the_spec_example() {
        let f = Fleet::parse(EXAMPLE_WORKERS, EXAMPLE).unwrap();
        assert_eq!(f.name, "dev");
        assert_eq!(f.pools.len(), 3);
        let s = &f.pools["strong"];
        assert_eq!(s.max, 6);
        assert_eq!(s.lease, Some(Duration::from_secs(600)));
        assert!(s.covers.contains("tier-3") && s.covers.contains("rust"));
        assert_eq!(f.pools["review"].max, 12, "max defaults to the fleet cap");
    }

    #[test]
    fn fills_model_and_pool_into_the_command() {
        let w = r#"
[fleet]
name = "dev"
models = "m"
[pool.lead]
model = "opus"
select = "features/"
command = ["claude", "--model", "{model}", "--pool={pool}"]
"#;
        let f = Fleet::parse(w, EXAMPLE).unwrap();
        assert_eq!(
            f.pools["lead"].command,
            vec!["claude", "--model", "opus", "--pool=lead"]
        );
    }

    #[test]
    fn old_skill_paths_are_named() {
        let w = r#"
[fleet]
name = "dev"
models = "m"
[pool.lead]
model = "opus"
select = "features/"
command = ["claude", "-p", "Follow skills/cork-lead/SKILL.md."]
[pool.fast]
model = "haiku"
select = "work/"
"#;
        let f = Fleet::parse(w, EXAMPLE).unwrap();
        let warn = f.old_skill_files();
        assert_eq!(warn.len(), 1);
        assert!(warn[0].contains("pool `lead`") && warn[0].contains("$CORK_SKILL"));
    }

    #[test]
    fn each_pool_declares_its_skill() {
        let w = r#"
[fleet]
name = "dev"
models = "m"
[pool.lead]
model = "opus"
select = "features/"
[pool.fast]
model = "haiku"
select = ["**", "!features/", "!*/features/"]
[pool.review]
model = "reviewer"
select = "work/"
skill = "lead"
"#;
        let f = Fleet::parse(w, EXAMPLE).unwrap();
        assert_eq!(f.pools["lead"].skill, "lead", "features/ defaults to lead");
        assert_eq!(f.pools["fast"].skill, "worker", "everything else to worker");
        assert_eq!(f.pools["review"].skill, "lead", "a pool may say so itself");
        let bad = w.replace("skill = \"lead\"", "skill = \"leader\"");
        let e = Fleet::parse(&bad, EXAMPLE).unwrap_err();
        assert!(
            e.contains("no skill `leader`") && e.contains("worker, lead, client"),
            "{e}"
        );
    }

    #[test]
    fn usage_comes_from_the_pool_else_the_model() {
        let m =
            "[model.a]\ncommand = [\"x\"]\nusage = \"claude-json\"\n[model.b]\ncommand = [\"y\"]\n";
        let w = |extra: &str| {
            format!(
                "[fleet]\nname = \"dev\"\nmodels = \"m\"\n[pool.p]\nmodel = \"a\"\nselect = \"work/\"\ncommand = [\"z\"]\n[pool.q]\nmodel = \"b\"\nselect = \"work/\"\n{extra}"
            )
        };
        let f = Fleet::parse(&w(""), m).unwrap();
        // A pool that overrides the command keeps its model's usage.
        assert_eq!(f.pools["p"].usage.as_deref(), Some("claude-json"));
        assert_eq!(f.pools["q"].usage, None);
        let g = Fleet::parse(&w("usage = \"claude-json\"\n"), m).unwrap();
        assert_eq!(g.pools["q"].usage.as_deref(), Some("claude-json"));
        // A change of usage replaces the workers on reload.
        assert!(!f.pools["q"].same_workers(&g.pools["q"]));
        let e = Fleet::parse(&w("usage = \"nope\"\n"), m).unwrap_err();
        assert!(e.contains("pool `q`: unknown usage parser `nope`"), "{e}");
        let e = Catalog::parse_toml("[model.a]\ncommand = [\"x\"]\nusage = \"nope\"").unwrap_err();
        assert!(e.contains("model `a`: unknown usage parser"), "{e}");
    }

    #[test]
    fn narrowing_keywords() {
        let w = r#"
[fleet]
name = "dev"
models = "m"
[pool.r]
model = "opus"
select = "work/"
keywords = ["rust"]
"#;
        let f = Fleet::parse(w, EXAMPLE).unwrap();
        let c: Vec<_> = f.pools["r"].covers.iter().cloned().collect();
        assert_eq!(c, vec!["rust", "tier-1", "tier-2", "tier-3"]);
    }

    #[test]
    fn refuses_bad_fleets() {
        let head = "[fleet]\nname = \"dev\"\nmodels = \"m\"\nmax_workers = 4\n";
        let bad = [
            (
                "[pool.a]\nmodel = \"gpt\"\nselect = \"w\"",
                "no model `gpt`",
            ),
            (
                "[pool.a]\nmodel = \"haiku\"\nselect = \"w\"\nkeywords = [\"rust\"]",
                "lacks `rust`",
            ),
            (
                "[pool.a]\nmodel = \"haiku\"\nselect = \"w\"\nkeywords = [\"rustt\"]",
                "did you mean `rust`",
            ),
            (
                "[pool.a]\nmodel = \"haiku\"\nselect = \"w\"\ncount = 5",
                "over fleet.max_workers",
            ),
            (
                "[pool.a]\nmodel = \"haiku\"\nselect = \"w\"\ncount = 3\nmax = 2",
                "min <= count <= max",
            ),
            (
                "[pool.a]\nmodel = \"haiku\"\nselect = \"w\"\nlease = \"5 minutes\"",
                "bad duration",
            ),
            (
                "[pool.Big]\nmodel = \"haiku\"\nselect = \"w\"",
                "must be 1-32",
            ),
            (
                "[pool.a]\nmodel = \"haiku\"\nselect = \"w\"\nsize = 1",
                "unknown field",
            ),
            (
                "[pool.a]\nmodel = \"haiku\"\nselect = \"work-*\"",
                "whole segment",
            ),
            (
                "[pool.a]\nmodel = \"haiku\"\nselect = \"**\"",
                "only the lead pool takes",
            ),
            (
                "[pool.a]\nmodel = \"haiku\"\nselect = [\"*/**\"]",
                "add \"!*/features/\"",
            ),
            (
                "[pool.a]\nmodel = \"haiku\"\nselect = \"features/x/\"",
                "only the lead pool takes",
            ),
            (
                "[pool.a]\nmodel = \"haiku\"\nselect = [\"!work/\"]",
                "not an exclusion",
            ),
        ];
        for (p, want) in bad {
            let e = Fleet::parse(&format!("{head}{p}"), EXAMPLE).unwrap_err();
            assert!(e.contains(want), "{p}: {e}");
        }
    }

    #[test]
    fn select_takes_a_string_or_a_list() {
        let w = r#"
[fleet]
name = "dev"
models = "m"
[pool.tests]
model = "haiku"
select = ["work/*/tests", "ci/**", "!ci/features/"]
[pool.general]
model = "sonnet"
select = ["**", "!features/", "!*/features/"]
[pool.lead]
model = "opus"
select = "features/"
"#;
        let f = Fleet::parse(w, EXAMPLE).unwrap();
        let t = &f.pools["tests"].select;
        assert!(t.matches("work/api/tests") && t.matches("ci/x/y") && !t.matches("work/tests"));
        assert_eq!(t.to_param(), "ci/,work/*/tests,!ci/features/");
        let g = &f.pools["general"].select;
        assert!(g.matches("work/a") && !g.matches("features/x"));
        assert!(f.pools["lead"].select.matches("features/x"));
        assert!(!g.matches("shop/features") && g.matches("shop/work"));
    }

    #[test]
    fn every_projects_features_is_the_leads() {
        let head = "[fleet]\nname = \"dev\"\nmodels = \"m\"\n";
        let ok = |p: &str| Fleet::parse(&format!("{head}{p}"), EXAMPLE);
        let f = ok("[pool.lead]\nmodel = \"opus\"\nselect = \"*/features/\"\n[pool.w]\nmodel = \"haiku\"\nselect = \"*/work/\"").unwrap();
        assert_eq!(f.pools["lead"].skill, "lead");
        assert_eq!(f.pools["w"].skill, "worker");
        let f = ok("[pool.shop]\nmodel = \"opus\"\nselect = \"shop/features/\"").unwrap();
        assert_eq!(f.pools["shop"].skill, "lead");
        for (select, want) in [
            ("\"shop/\"", "!shop/features/"),
            ("[\"**\", \"!features/\"]", "!*/features/"),
            ("\"**\"", "!features/"),
        ] {
            let e = ok(&format!("[pool.a]\nmodel = \"haiku\"\nselect = {select}")).unwrap_err();
            assert!(e.contains(want), "{select}: {e}");
        }
        assert!(ok("[pool.a]\nmodel = \"haiku\"\nselect = [\"shop/\", \"!*/features/\"]").is_ok());
    }

    #[test]
    fn loads_files_and_json() {
        let d = std::env::temp_dir().join(format!("cork-fleet-cfg-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("models.toml"), EXAMPLE).unwrap();
        std::fs::write(d.join("workers.toml"), EXAMPLE_WORKERS).unwrap();
        let f = Fleet::load(&d.join("workers.toml")).unwrap();
        assert_eq!(f.pools.len(), 3);
        let j = r#"{"fleet":{"name":"j","models":"models.toml"},"pool":{"a":{"model":"haiku","select":"work/","cwd":"sub"}}}"#;
        std::fs::write(d.join("workers.json"), j).unwrap();
        let f = Fleet::load(&d.join("workers.json")).unwrap();
        assert_eq!(f.pools["a"].cwd.as_deref(), Some(d.join("sub").as_path()));
        let _ = std::fs::remove_dir_all(&d);
    }
}
