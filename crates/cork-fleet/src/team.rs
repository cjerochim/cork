//! Where teams and models come from (HANDOFF 24.3, 24.4, 26.6).
//!
//! One file name at two levels: `<home>/cork.toml` is the machine's
//! default, and `cork.toml` in a project's folder overrides it by name. One
//! lookup rule finds every `default`, `[model]`, `[team]` and `[keywords]`
//! entry: **the project's file first, then the files it includes, then the
//! home file and the files that includes. The first match wins.**

use crate::catalog::Catalog;
use crate::config::Fleet;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The project file at a project's root (24.4).
pub const PROJECT_FILE: &str = "cork.toml";
/// The home file (26.6): the same name and shape as a project's.
pub const HOME_FILE: &str = "cork.toml";
/// The home files of 0.4, which the home `cork.toml` replaces (26.6).
pub const OLD_HOME_FILES: [&str; 2] = ["teams.toml", "models.toml"];

/// What a file is, which decides the keys it may hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// The project's `cork.toml`: `name`, `default`, `include`, teams, models.
    Project,
    /// The home `cork.toml`: `default`, `max_workers`, `include`, teams, models.
    Home,
    /// A file named by `include`: `include`, teams, models.
    Include,
}

/// One file read, in lookup order.
#[derive(Debug, Clone)]
pub struct Source {
    pub path: PathBuf,
    pub kind: Kind,
    table: toml::Table,
}

/// A team as `cork team list` shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    pub name: String,
    pub file: PathBuf,
    /// A team of the same name earlier in the lookup hides this one.
    pub hidden: bool,
}

/// Every team and model a folder can see, resolved.
#[derive(Debug, Clone)]
pub struct Teams {
    pub sources: Vec<Source>,
    /// `name =` in the project's `cork.toml` (24.8).
    pub project_name: Option<String>,
    /// The team to run when none is named: the project's `default`, else home's.
    pub default: Option<String>,
    /// Where `default` came from.
    pub default_from: Option<PathBuf>,
    /// `max_workers` at the top of the home `cork.toml`: the machine cap (24.6).
    pub machine_cap: Option<usize>,
    pub catalog: Catalog,
    /// The home file, for messages.
    pub home_file: PathBuf,
}

fn allowed(kind: Kind) -> &'static [&'static str] {
    match kind {
        Kind::Project => &[
            "name", "default", "include", "team", "keywords", "aliases", "model",
        ],
        Kind::Home => &[
            "default",
            "max_workers",
            "include",
            "team",
            "keywords",
            "aliases",
            "model",
        ],
        Kind::Include => &["include", "team", "keywords", "aliases", "model"],
    }
}

/// `~/x` is in the home folder; a relative path is next to `base`'s file.
pub fn expand(p: &str, base: &Path) -> PathBuf {
    if let Some(rest) = p.strip_prefix("~/")
        && let Some(h) = std::env::var_os("HOME")
    {
        return PathBuf::from(h).join(rest);
    }
    let p = PathBuf::from(p);
    if p.is_absolute() {
        p
    } else {
        base.parent().unwrap_or(Path::new(".")).join(p)
    }
}

fn read(path: &Path, kind: Kind) -> Result<Option<Source>, String> {
    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound && kind != Kind::Include => {
            return Ok(None);
        }
        Err(e) => return Err(format!("could not read {}: {e}", path.display())),
    };
    let table: toml::Table =
        toml::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    for k in table.keys() {
        if !allowed(kind).contains(&k.as_str()) {
            let why = match (kind, k.as_str()) {
                (Kind::Project | Kind::Include, "max_workers") => {
                    "; the machine cap is set only in the home cork.toml (24.6)"
                }
                (Kind::Include, "default" | "name") => "; set it in the project's cork.toml",
                (Kind::Home, "name") => "; a project's name is set in its own cork.toml",
                _ => "",
            };
            return Err(format!(
                "{}: `{k}` is not allowed here{why}; allowed: {}",
                path.display(),
                allowed(kind).join(", ")
            ));
        }
    }
    Ok(Some(Source {
        path: path.to_path_buf(),
        kind,
        table,
    }))
}

/// Read `path` and, depth first, the files it includes.
fn read_tree(path: &Path, kind: Kind, out: &mut Vec<Source>) -> Result<(), String> {
    let canon = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    if out.iter().any(|s| s.path == canon) {
        return Ok(()); // read already: an include loop, or two names for one file
    }
    let Some(mut src) = read(path, kind)? else {
        return Ok(());
    };
    src.path = canon;
    let includes: Vec<PathBuf> = match src.table.get("include") {
        None => vec![],
        Some(toml::Value::Array(a)) => a
            .iter()
            .map(|v| {
                v.as_str().map(|s| expand(s, &src.path)).ok_or_else(|| {
                    format!("{}: include must be a list of paths", src.path.display())
                })
            })
            .collect::<Result<_, _>>()?,
        Some(toml::Value::String(s)) => vec![expand(s, &src.path)],
        Some(_) => {
            return Err(format!(
                "{}: include must be a list of paths",
                src.path.display()
            ));
        }
    };
    out.push(src);
    for inc in includes {
        read_tree(&inc, Kind::Include, out)?;
    }
    Ok(())
}

fn str_key(src: &Source, key: &str) -> Result<Option<String>, String> {
    match src.table.get(key) {
        None => Ok(None),
        Some(toml::Value::String(s)) => Ok(Some(s.clone())),
        Some(_) => Err(format!("{}: `{key}` must be a string", src.path.display())),
    }
}

impl Teams {
    /// Read what `project_root` (if any) and `home` hold.
    pub fn load(home: &Path, project_root: Option<&Path>) -> Result<Self, String> {
        let mut sources = vec![];
        if let Some(root) = project_root {
            read_tree(&root.join(PROJECT_FILE), Kind::Project, &mut sources)?;
        }
        let home_file = home.join(HOME_FILE);
        // A project file is read first, so a home file of the same path
        // (a project at ~/.config/cork) is not read twice.
        read_tree(&home_file, Kind::Home, &mut sources)?;
        Self::from_sources(sources, home_file)
    }

    fn from_sources(sources: Vec<Source>, home_file: PathBuf) -> Result<Self, String> {
        let mut project_name = None;
        let mut default = None;
        let mut default_from = None;
        let mut machine_cap = None;
        for s in &sources {
            match s.kind {
                Kind::Project => {
                    project_name = str_key(s, "name")?;
                    if let Some(d) = str_key(s, "default")? {
                        default = Some(d);
                        default_from = Some(s.path.clone());
                    }
                }
                Kind::Home => {
                    if default.is_none()
                        && let Some(d) = str_key(s, "default")?
                    {
                        default = Some(d);
                        default_from = Some(s.path.clone());
                    }
                    machine_cap = match s.table.get("max_workers") {
                        None => None,
                        Some(toml::Value::Integer(n)) if *n >= 1 => Some(*n as usize),
                        Some(_) => {
                            return Err(format!(
                                "{}: max_workers must be a whole number of at least 1",
                                s.path.display()
                            ));
                        }
                    };
                }
                _ => {}
            }
        }
        let catalog = merge_catalog(&sources)?;
        Ok(Self {
            sources,
            project_name,
            default,
            default_from,
            machine_cap,
            catalog,
            home_file,
        })
    }

    /// Every file read, for watching (24.5).
    pub fn files(&self) -> Vec<PathBuf> {
        self.sources.iter().map(|s| s.path.clone()).collect()
    }

    /// Every team in lookup order, the hidden ones too.
    pub fn list(&self) -> Vec<Found> {
        let mut seen = std::collections::BTreeSet::new();
        let mut out = vec![];
        for s in &self.sources {
            let Some(toml::Value::Table(t)) = s.table.get("team") else {
                continue;
            };
            for name in t.keys() {
                out.push(Found {
                    name: name.clone(),
                    file: s.path.clone(),
                    hidden: !seen.insert(name.clone()),
                });
            }
        }
        out
    }

    /// The team to run: `name`, else the default. Errors name the teams
    /// there are.
    pub fn pick(&self, name: Option<&str>) -> Result<String, String> {
        let names: Vec<String> = self
            .list()
            .into_iter()
            .filter(|f| !f.hidden)
            .map(|f| f.name)
            .collect();
        let have = if names.is_empty() {
            "there are no teams; run `cork init` to write ~/.config/cork/cork.toml".to_string()
        } else {
            format!("the teams are {}", names.join(", "))
        };
        let want = match (name, &self.default) {
            (Some(n), _) => n.to_string(),
            (None, Some(d)) => d.clone(),
            (None, None) => {
                return Err(format!(
                    "no team named and no `default` set (in this project's cork.toml or the home cork.toml); {have}"
                ));
            }
        };
        if names.contains(&want) {
            Ok(want)
        } else {
            Err(format!("no team `{want}`; {have}"))
        }
    }

    /// Build team `team` for `project` (24.3).
    pub fn build(&self, team: &str, project: &str) -> Result<Fleet, String> {
        for s in &self.sources {
            if let Some(toml::Value::Table(t)) = s.table.get("team")
                && let Some(v) = t.get(team)
            {
                let toml::Value::Table(table) = v.clone() else {
                    return Err(format!(
                        "{}: team `{team}` must be a table",
                        s.path.display()
                    ));
                };
                return Fleet::team(
                    project,
                    team,
                    table,
                    self.catalog.clone(),
                    &s.path,
                    self.home_file.clone(),
                );
            }
        }
        Err(self
            .pick(Some(team))
            .err()
            .unwrap_or_else(|| format!("no team `{team}`")))
    }
}

/// One catalog from every file's `[keywords]`, `[aliases]` and `[model.*]`.
/// A model is taken from the first file that has it. Keywords and aliases
/// are merged; one defined twice, differently, is refused (24.4).
fn merge_catalog(sources: &[Source]) -> Result<Catalog, String> {
    let mut keywords: BTreeMap<String, (String, PathBuf)> = BTreeMap::new();
    let mut aliases: BTreeMap<String, (String, PathBuf)> = BTreeMap::new();
    let mut models = toml::Table::new();
    for s in sources {
        for (key, into) in [("keywords", &mut keywords), ("aliases", &mut aliases)] {
            let Some(v) = s.table.get(key) else { continue };
            let toml::Value::Table(t) = v else {
                return Err(format!("{}: [{key}] must be a table", s.path.display()));
            };
            for (k, v) in t {
                let text = v
                    .as_str()
                    .ok_or_else(|| format!("{}: {key}.{k} must be a string", s.path.display()))?
                    .to_string();
                match into.get(k) {
                    Some((old, from)) if *old != text => {
                        return Err(format!(
                            "{key} `{k}` is \"{old}\" in {} but \"{text}\" in {}; keep one",
                            from.display(),
                            s.path.display()
                        ));
                    }
                    Some(_) => {}
                    None => {
                        into.insert(k.clone(), (text, s.path.clone()));
                    }
                }
            }
        }
        if let Some(v) = s.table.get("model") {
            let toml::Value::Table(t) = v else {
                return Err(format!("{}: [model] must be a table", s.path.display()));
            };
            for (k, v) in t {
                models.entry(k.clone()).or_insert_with(|| v.clone());
            }
        }
    }
    let mut out = toml::Table::new();
    let flat = |m: BTreeMap<String, (String, PathBuf)>| -> toml::Table {
        m.into_iter()
            .map(|(k, (v, _))| (k, toml::Value::String(v)))
            .collect()
    };
    out.insert("keywords".into(), toml::Value::Table(flat(keywords)));
    out.insert("aliases".into(), toml::Value::Table(flat(aliases)));
    out.insert("model".into(), toml::Value::Table(models));
    let text = toml::to_string(&out).map_err(|e| e.to_string())?;
    Catalog::parse_toml(&text).map_err(|e| format!("the models: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const MODELS: &str = r#"
[keywords]
code = "Writes code"
[model.haiku]
command = ["h"]
keywords = ["code"]
[model.sonnet]
command = ["s"]
tier = 2
keywords = ["code"]
"#;

    /// The home file: `top` (keys and teams) and then the models.
    fn home_with(home: &Path, top: &str) {
        std::fs::write(home.join(HOME_FILE), format!("{top}\n{MODELS}")).unwrap();
    }

    fn dirs() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let t = tempfile::tempdir().unwrap();
        let home = t.path().join("home");
        let proj = t.path().join("shop");
        std::fs::create_dir_all(&home).unwrap();
        std::fs::create_dir_all(&proj).unwrap();
        std::fs::write(home.join(HOME_FILE), MODELS).unwrap();
        (t, home, proj)
    }

    #[test]
    fn home_teams_build_inside_the_project() {
        let (_t, home, proj) = dirs();
        home_with(
            &home,
            r#"
default = "mixed"
max_workers = 6
[team.mixed.pool.docs]
model = "sonnet"
select = "docs/"
[team.mixed.pool.haiku]
model = "haiku"
count = 3
"#,
        );
        let t = Teams::load(&home, Some(&proj)).unwrap();
        assert_eq!(t.machine_cap, Some(6));
        assert_eq!(t.pick(None).unwrap(), "mixed");
        let f = t.build("mixed", "shop").unwrap();
        assert_eq!(f.name, "shop");
        assert_eq!(f.team.as_deref(), Some("mixed"));
        assert_eq!(f.pools["haiku"].select.to_param(), "shop/work/");
        assert_eq!(f.pools["docs"].select.to_param(), "shop/docs/");
        assert_eq!(f.pools["docs"].skill, "worker");
        assert_eq!(f.pools["haiku"].skill, "worker");
        assert!(f.pools["haiku"].select.matches("shop/work/api"));
        assert!(!f.pools["haiku"].select.matches("other/work"));
    }

    #[test]
    fn the_project_wins_and_includes_are_read() {
        let (t, home, proj) = dirs();
        let shared = t.path().join("shared");
        std::fs::create_dir_all(&shared).unwrap();
        std::fs::write(
            shared.join("frontend.toml"),
            "[team.front.pool.a]\nmodel = \"haiku\"\n[model.opus]\ncommand = [\"o\"]\ntier = 3\n",
        )
        .unwrap();
        home_with(
            &home,
            "default = \"mixed\"\n[team.mixed.pool.a]\nmodel = \"haiku\"\n",
        );
        std::fs::write(
            proj.join(PROJECT_FILE),
            "default = \"front\"\nname = \"shop-2\"\ninclude = [\"../shared/frontend.toml\"]\n\
             [team.mixed.pool.b]\nmodel = \"opus\"\ncount = 2\n",
        )
        .unwrap();
        let t = Teams::load(&home, Some(&proj)).unwrap();
        assert_eq!(t.project_name.as_deref(), Some("shop-2"));
        assert_eq!(t.pick(None).unwrap(), "front");
        let list = t.list();
        let mixed: Vec<&Found> = list.iter().filter(|f| f.name == "mixed").collect();
        assert_eq!(mixed.len(), 2);
        assert!(!mixed[0].hidden && mixed[0].file.ends_with("shop/cork.toml"));
        assert!(mixed[1].hidden);
        // The project's `mixed`, on a model from an included file.
        let f = t.build("mixed", "shop-2").unwrap();
        assert_eq!(f.pools["b"].model.name, "opus");
        assert!(t.build("front", "shop-2").is_ok());
        assert_eq!(t.files().len(), 3);
    }

    #[test]
    fn refusals() {
        let (_t, home, proj) = dirs();
        std::fs::write(proj.join(PROJECT_FILE), "max_workers = 50\n").unwrap();
        let e = Teams::load(&home, Some(&proj)).unwrap_err();
        assert!(e.contains("machine cap"), "{e}");

        std::fs::write(
            proj.join(PROJECT_FILE),
            "[keywords]\ncode = \"Other text\"\n",
        )
        .unwrap();
        let e = Teams::load(&home, Some(&proj)).unwrap_err();
        assert!(e.contains("keep one"), "{e}");

        std::fs::write(
            proj.join(PROJECT_FILE),
            "[team.t.pool.a]\nmodel = \"haiku\"\ncwd = \"x\"\n",
        )
        .unwrap();
        let t = Teams::load(&home, Some(&proj)).unwrap();
        assert!(t.build("t", "shop").unwrap_err().contains("cwd"));

        std::fs::write(
            proj.join(PROJECT_FILE),
            "[team.t.pool.a]\nmodel = \"haiku\"\nselect = \"**\"\n",
        )
        .unwrap();
        let t = Teams::load(&home, Some(&proj)).unwrap();
        // Any channel in the project, now that no lead keeps features (25).
        assert!(
            t.build("t", "shop").unwrap().pools["a"]
                .select
                .matches("shop/features")
        );
        assert!(
            t.pick(Some("nope"))
                .unwrap_err()
                .contains("the teams are t")
        );
        assert!(t.pick(None).unwrap_err().contains("no `default`"));

        std::fs::write(proj.join(PROJECT_FILE), "include = [\"missing.toml\"]\n").unwrap();
        assert!(
            Teams::load(&home, Some(&proj))
                .unwrap_err()
                .contains("missing.toml")
        );
    }

    #[test]
    fn exclusions_stay_inside_the_project() {
        let (_t, home, proj) = dirs();
        std::fs::write(
            proj.join(PROJECT_FILE),
            "[team.t.pool.a]\nmodel = \"haiku\"\nselect = [\"**\", \"!features/\"]\n",
        )
        .unwrap();
        let f = Teams::load(&home, Some(&proj))
            .unwrap()
            .build("t", "shop")
            .unwrap();
        let s = &f.pools["a"].select;
        assert!(s.matches("shop/notes"));
        assert!(!s.matches("shop/features"));
        assert!(!s.matches("other/work"));
    }
}
