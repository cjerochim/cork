//! `cork init` (HANDOFF 21.3, 24, 26.6): one `cork.toml` for the machine,
//! with starter teams that run as soon as they are written. The default team is free dummy workers; a real `mixed`
//! team of real workers is beside it. No skill files: each pool names its
//! skill, and `cork task run` hands it over as `$CORK_SKILL` (22).

use crate::out::{self, Mark};
use cork_client::ClientError;
use cork_fleet::team::HOME_FILE;
use std::path::Path;

/// What every Claude model runs: the pool's skill,
/// from `$CORK_SKILL`, goes into the system prompt.
const CLAUDE: &str = r#"exec claude -p 'You were started by `cork task run`. Follow the Cork skill in your system prompt. Your task is in $CORK_TASK_TEXT.' --model {model} --output-format json --max-budget-usd {BUDGET} --append-system-prompt "$(cat "$CORK_SKILL")" --allowedTools "Bash,Edit,Write,Read,Glob,Grep""#;

const MODELS: &str = r#"# The models teams can run, and what each one is good at.
# Every field is explained; change what you like.

# The words a task can ask for: `cork task create work "..." --needs code`.
[keywords]
general = "Any small job"
code = "Writes and changes code"
docs = "Prose: READMEs, guides, changelogs"

# A pretend model: waits 2 s, then completes the task with a made-up cost of
# $0.01. Free, for trying things out.
[model.dummy]
command = ["sh", "-c", '''sleep 2; echo "dummy did: $CORK_TASK_TEXT" > "$CORK_RESULT"; printf '{"cost_usd":0.01,"input_tokens":1000,"output_tokens":100,"turns":1}' > "$CORK_USAGE"''']
tier = 1                 # 1 is the weakest; a model covers every tier up to its own
cost = 0                 # relative cost: among pools that can take a task, the cheapest wins
keywords = ["general", "code", "docs"]

# Claude Code on Haiku. `{model}` becomes the section's name, here `haiku`;
# write a full model id in its place to pin one.
# --max-budget-usd caps what one task can spend. `cork task run` writes the
# worker skill to a file and sets $CORK_SKILL; this command puts it in the
# agent's system prompt.
[model.haiku]
command = ["sh", "-c", '''{HAIKU}''']
usage = "claude-json"    # read the cost and tokens from Claude Code's JSON, for `cork board stats`
tier = 1
cost = 1
keywords = ["general", "code", "docs"]

# Claude Code on Sonnet: stronger, about 3x the price of Haiku.
[model.sonnet]
command = ["sh", "-c", '''{SONNET}''']
usage = "claude-json"
tier = 2
cost = 3
keywords = ["general", "code", "docs"]
"#;

const TEAMS: &str = r#"# Cork's settings for this machine: teams first, then models. Written by `cork init`.
# A project's own cork.toml overrides any team or model here by name.
#
# A team is a named mix of models. Start one inside a project's folder:
#   cork team up            # the default team below
#   cork team up mixed      # a team by name
# It only takes that project's tasks and works in copies of its folder.
# Selects are read inside the project: "work/" is that project's work.
# Edit a count while a team runs and it grows or shrinks by itself.

default = "dummy"          # the team a folder gets when it names none
max_workers = 8            # cap for this machine, across every running team

# Free pretend workers, so you can watch tasks flow before spending anything.
[team.dummy.pool.dummy]
model = "dummy"            # select = "work/" is the default
count = 2

# Real agents: a mix of Sonnet and Haiku workers. Whoever leads the
# project's work (you, Claude, any agent) posts the tasks; see `cork skill show lead`.
# To use it: `cork team up mixed`, or set default = "mixed" above.
# A pool's `model` names a [model.<name>] section below.
[team.mixed]
max_workers = 6            # cap for this team

[team.mixed.pool.sonnet]
model = "sonnet"
count = 1
max = 3
lease = "15m"
max_runtime = "1h"

[team.mixed.pool.haiku]
model = "haiku"
count = 2
max = 4
lease = "15m"
max_runtime = "30m"
"#;

const HERE: &str = r#"# This project's Cork settings. Written by `cork init --here`.
# Commit it, and anyone who clones the project gets the same team.
# Teams and models here win over ones of the same name in ~/.config/cork/cork.toml.

# name = "{NAME}"          # the project's name; default: the folder's name
default = "{NAME}"         # the team `cork team up` runs here
# include = ["~/teams/frontend.toml"]   # more team files to look in

[team.{NAME}.pool.sonnet]
model = "sonnet"
count = 0
max = 1
lease = "15m"

[team.{NAME}.pool.haiku]
model = "haiku"
count = 2
max = 4
lease = "15m"
"#;

/// The home `cork.toml` `init` writes: settings and teams, then models.
fn home_file() -> String {
    let models = MODELS
        .replace("{HAIKU}", &CLAUDE.replace("{BUDGET}", "0.50"))
        .replace("{SONNET}", &CLAUDE.replace("{BUDGET}", "2.00"));
    format!("{TEAMS}\n{models}")
}

fn refuse_existing(dir: &Path, files: &[&str], force: bool) -> Result<(), ClientError> {
    if force {
        return Ok(());
    }
    let there: Vec<&str> = files
        .iter()
        .copied()
        .filter(|f| dir.join(f).exists())
        .collect();
    if there.is_empty() {
        return Ok(());
    }
    Err(ClientError::new(
        "usage",
        format!(
            "{} already in {}; pass --force to overwrite",
            there.join(", "),
            dir.display()
        ),
    ))
}

/// Write the home `cork.toml`. Exits 2, writing nothing, if it is there
/// and `force` is off. A 0.4 home is moved first, so its teams are kept.
pub fn init(home: &Path, force: bool) -> Result<i32, ClientError> {
    let internal = |e: std::io::Error| ClientError::new("internal", e.to_string());
    if !force {
        crate::team::migrate(home);
    }
    refuse_existing(home, &[HOME_FILE], force)?;
    std::fs::create_dir_all(home).map_err(internal)?;
    let dir = std::fs::canonicalize(home).map_err(internal)?;
    std::fs::write(dir.join(HOME_FILE), home_file()).map_err(internal)?;
    out::headline(Mark::Ok, &format!("cork is set up in {}", out::tilde(&dir)));
    println!();
    out::facts(&[("Wrote", HOME_FILE.to_string())]);
    println!();
    println!("  Next");
    for (cmd, what) in [
        ("cork board up", "start the board"),
        ("cd <a project folder>", ""),
        ("cork team up", "start its team (dummy workers)"),
        (
            "cork task create work \"Say hello\"",
            "give them something to do",
        ),
        ("cork board open", "watch it on the board"),
    ] {
        println!("    {}", format!("{cmd:<36}{what}").trim_end());
    }
    Ok(0)
}

/// `cork init --here`: a `cork.toml` for this folder, with its own team.
pub fn init_here(dir: &Path, force: bool) -> Result<i32, ClientError> {
    let internal = |e: std::io::Error| ClientError::new("internal", e.to_string());
    refuse_existing(dir, &["cork.toml"], force)?;
    let dir = std::fs::canonicalize(dir).map_err(internal)?;
    let name = crate::projects::slug(&dir.file_name().unwrap_or_default().to_string_lossy());
    let name = if name.is_empty() {
        "project".to_string()
    } else {
        name
    };
    std::fs::write(dir.join("cork.toml"), HERE.replace("{NAME}", &name)).map_err(internal)?;
    out::headline(
        Mark::Ok,
        &format!("wrote {}", out::tilde(&dir.join("cork.toml"))),
    );
    println!();
    out::facts(&[("Next", "cork team up".into())]);
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_templates_load() {
        let t = tempfile::tempdir().unwrap();
        let home = t.path().join("home");
        let proj = t.path().join("shop");
        std::fs::create_dir_all(&home).unwrap();
        std::fs::create_dir_all(&proj).unwrap();
        std::fs::write(home.join(HOME_FILE), home_file()).unwrap();
        let teams = cork_fleet::Teams::load(&home, Some(&proj)).unwrap();
        assert_eq!(teams.machine_cap, Some(8));
        assert_eq!(teams.pick(None).unwrap(), "dummy");
        let f = teams.build("dummy", "shop").unwrap();
        assert_eq!(f.pools["dummy"].count, 2);
        assert_eq!(f.pools["dummy"].select.to_param(), "shop/work/");
        let f = teams.build("mixed", "shop").unwrap();
        assert_eq!(f.pools.len(), 2);
        assert!(f.warnings().is_empty());
        assert_eq!(f.pools["haiku"].skill, "worker");
        assert_eq!(f.pools["haiku"].usage.as_deref(), Some("claude-json"));
        assert!(f.pools["haiku"].command[2].contains("--model haiku"));
        // One method for every pool: the same line reads $CORK_SKILL, and
        // only the pool's declared skill differs.
        for p in ["haiku", "sonnet"] {
            assert!(
                f.pools[p].command[2].contains(r#"$(cat "$CORK_SKILL")"#),
                "{p}"
            );
        }
        assert!(!home_file().contains("cork-skill.md"));

        std::fs::write(proj.join("cork.toml"), HERE.replace("{NAME}", "shop")).unwrap();
        let teams = cork_fleet::Teams::load(&home, Some(&proj)).unwrap();
        assert_eq!(teams.pick(None).unwrap(), "shop");
        assert_eq!(teams.build("shop", "shop").unwrap().pools.len(), 2);
    }
}
