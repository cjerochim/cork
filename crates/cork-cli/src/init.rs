//! `cork init` (HANDOFF 21.3, 24): starter teams that run as soon as they
//! are written. The default team is free dummy workers; a real `mixed`
//! team, with a lead, is beside it. No skill files: each pool names its
//! skill, and `cork tasks run` hands it over as `$CORK_SKILL` (22).

use cork_client::ClientError;
use std::path::Path;

/// What every Claude model runs, workers and leads alike: the pool's skill,
/// from `$CORK_SKILL`, goes into the system prompt.
const CLAUDE: &str = r#"exec claude -p 'You were started by `cork tasks run`. Follow the Cork skill in your system prompt. Your task is in $CORK_TASK_TEXT.' --model {model} --output-format json --max-budget-usd {BUDGET} --append-system-prompt "$(cat "$CORK_SKILL")" --allowedTools "Bash,Edit,Write,Read,Glob,Grep""#;

const MODELS: &str = r#"# The models this fleet can run, and what each one is good at (HANDOFF 16).
# Written by `cork init`. Every field is explained; change what you like.

# The words tasks can ask for: `cork tasks create work "..." --needs code`.
[keywords]
general = "Any small job"
code = "Writes and changes code"
docs = "Prose: READMEs, guides, changelogs"

# A pretend model: waits 2 s, then completes the task with a made-up cost of
# $0.01. Free, for trying the fleet out.
[model.dummy]
command = ["sh", "-c", '''sleep 2; echo "dummy did: $CORK_TASK_TEXT" > "$CORK_RESULT"; printf '{"cost_usd":0.01,"input_tokens":1000,"output_tokens":100,"turns":1}' > "$CORK_USAGE"''']
tier = 1                 # 1 is the weakest; a model covers every tier up to its own
cost = 0                 # relative cost: among pools that can take a task, the cheapest wins
keywords = ["general", "code", "docs"]

# Claude Code on Haiku. `{model}` becomes the model's name, here `haiku`.
# --max-budget-usd caps what one task can spend. `cork tasks run` writes the
# pool's skill (worker or lead) to a file and sets $CORK_SKILL; this command
# puts it in the agent's system prompt. Leads and workers use the same line.
[model.haiku]
command = ["sh", "-c", '''{HAIKU}''']
usage = "claude-json"    # read the cost and tokens from Claude Code's JSON, for `cork stats`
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

const TEAMS: &str = r#"# Your teams (HANDOFF 24). Written by `cork init`.
#
# A team is a named mix of models. Start one inside a project's folder:
#   cork team up            # the default team below
#   cork team up mixed      # a team by name
# It only takes that project's cards and only works in copies of its folder.
# Selects are read inside the project: "work/" is that project's work.
# Edit a count while a team runs and it grows or shrinks by itself.

default = "dummy"          # the team a folder gets when it names none
max_workers = 8            # cap for this machine, across every running team

# Free pretend workers, so you can watch cards flow before spending anything.
[team.dummy.pool.dummy]
model = "dummy"            # select = "work/" is the default
count = 2

# Real agents: a Sonnet lead that splits features into tasks, and a mix of
# workers. To use it: `cork team up mixed`, or set default = "mixed" above.
[team.mixed]
max_workers = 6            # cap for this team

[team.mixed.pool.lead]
model = "sonnet"
select = "features/"       # only this pool takes the project's features
count = 1
lease = "30m"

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

const HERE: &str = r#"# This project's Cork settings (HANDOFF 24.4). Written by `cork init --here`.
# Commit it, and anyone who clones the project gets the same team.
# Teams and models here win over ones of the same name in ~/.config/cork.

# name = "{NAME}"          # the project's name; default: the folder's name
default = "{NAME}"         # the team `cork team up` runs here
# include = ["~/teams/frontend.toml"]   # more team files to look in

[team.{NAME}.pool.lead]
model = "sonnet"
select = "features/"
count = 1
lease = "30m"

[team.{NAME}.pool.haiku]
model = "haiku"
count = 2
max = 4
lease = "15m"
"#;

/// The models.toml `init` writes.
fn models() -> String {
    MODELS
        .replace("{HAIKU}", &CLAUDE.replace("{BUDGET}", "0.50"))
        .replace("{SONNET}", &CLAUDE.replace("{BUDGET}", "2.00"))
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

/// Write `teams.toml` and `models.toml` into the home. Exits 2, writing
/// nothing, if either is there and `force` is off.
pub fn init(home: &Path, force: bool) -> Result<i32, ClientError> {
    let internal = |e: std::io::Error| ClientError::new("internal", e.to_string());
    let files = ["teams.toml", "models.toml"];
    refuse_existing(home, &files, force)?;
    std::fs::create_dir_all(home).map_err(internal)?;
    let dir = std::fs::canonicalize(home).map_err(internal)?;
    std::fs::write(dir.join("teams.toml"), TEAMS).map_err(internal)?;
    std::fs::write(dir.join("models.toml"), models()).map_err(internal)?;
    for f in files {
        println!("wrote {}", dir.join(f).display());
    }
    println!();
    println!("next:");
    println!("  cork serve --detach                  # start the board");
    println!("  cd <a project folder>");
    println!("  cork team up --detach                # start its team (dummy workers)");
    println!("  cork tasks create work \"Say hello\"   # give them something to do");
    println!("  cork inspect                         # watch it on the board");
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
    println!("wrote {}", dir.join("cork.toml").display());
    println!("start its team here with `cork team up`");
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
        std::fs::write(home.join("teams.toml"), TEAMS).unwrap();
        std::fs::write(home.join("models.toml"), models()).unwrap();
        let teams = cork_fleet::Teams::load(&home, Some(&proj)).unwrap();
        assert_eq!(teams.machine_cap, Some(8));
        assert_eq!(teams.pick(None).unwrap(), "dummy");
        let f = teams.build("dummy", "shop").unwrap();
        assert_eq!(f.pools["dummy"].count, 2);
        assert_eq!(f.pools["dummy"].select.to_param(), "shop/work/");
        let f = teams.build("mixed", "shop").unwrap();
        assert_eq!(f.pools.len(), 3);
        assert_eq!(f.pools["lead"].skill, "lead");
        assert_eq!(f.pools["haiku"].skill, "worker");
        assert_eq!(f.pools["haiku"].usage.as_deref(), Some("claude-json"));
        assert!(f.pools["haiku"].command[2].contains("--model haiku"));
        // One method for every pool: the same line reads $CORK_SKILL, and
        // only the pool's declared skill differs.
        for p in ["haiku", "sonnet", "lead"] {
            assert!(
                f.pools[p].command[2].contains(r#"$(cat "$CORK_SKILL")"#),
                "{p}"
            );
        }
        assert!(!models().contains("cork-skill.md"));

        std::fs::write(proj.join("cork.toml"), HERE.replace("{NAME}", "shop")).unwrap();
        let teams = cork_fleet::Teams::load(&home, Some(&proj)).unwrap();
        assert_eq!(teams.pick(None).unwrap(), "shop");
        assert_eq!(teams.build("shop", "shop").unwrap().pools.len(), 2);
    }
}
