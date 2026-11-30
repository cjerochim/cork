//! `cork init` (HANDOFF 21.3): a starter fleet that runs as soon as it is
//! written. A dummy pool is on; the Claude pools, the lead among them, are
//! written out, commented. No skill files: each pool names its skill, and
//! `cork tasks run` hands it over as `$CORK_SKILL` (22).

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

const WORKERS: &str = r#"# Which pools of workers run on this machine (HANDOFF 16.4).
# Written by `cork init`. Start them with `cork workers up`, from any folder.
#
# One fleet serves every project (HANDOFF 23). A project is a folder you add
# with `cork projects add`; its channels start with its name: shop/features,
# shop/work. `*/work/` below means every project's work.

[fleet]
name = "{FLEET}"           # used in worker names, such as {FLEET}-dummy-1
models = "models.toml"     # the model catalog, next to this file

# Free pretend workers, so you can watch tasks flow before spending anything.
# To go real: comment this pool out and uncomment the haiku pool below.
[pool.dummy]
model = "dummy"
select = "*/work/"         # every project's work, and every channel under it
count = 2                  # how many workers

# Real agents. Each task runs in its own copy of its project's folder, on its
# own branch, so agents never write in your folder or over each other.
# [pool.haiku]
# model = "haiku"
# select = "*/work/"
# skill = "worker"
# count = 1
# lease = "15m"            # how long a claim lasts between renewals
# max_runtime = "30m"      # fail a task that runs longer than this

# [pool.sonnet]
# model = "sonnet"
# select = "*/work/"
# skill = "worker"         # what its agents get as $CORK_SKILL; worker is the default
# count = 1
# lease = "15m"
# max_runtime = "1h"

# The lead: takes each project's features, splits them into tasks in that
# project's work, and reviews what the workers did. Only this pool may take
# features. Hand it one from inside the project's folder:
#   cork tasks create features "$(cat prd.md)" --label kind=feature
# [pool.lead]
# model = "sonnet"
# select = "*/features/"
# skill = "lead"           # the default for a pool on features
# count = 1
# lease = "30m"
"#;

fn fleet_name(dir: &Path, global: bool) -> String {
    if global {
        return "local".into();
    }
    let raw = dir
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let mut s: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' {
                c
            } else {
                '-'
            }
        })
        .collect();
    s = s.trim_matches('-').chars().take(32).collect();
    let s = s.trim_end_matches('-').to_string();
    if s.is_empty() { "local".into() } else { s }
}

/// The models.toml `init` writes.
fn models() -> String {
    MODELS
        .replace("{HAIKU}", &CLAUDE.replace("{BUDGET}", "0.50"))
        .replace("{SONNET}", &CLAUDE.replace("{BUDGET}", "2.00"))
}

/// Write the two files into `dir`. Exits 2, writing nothing, if any is
/// already there and `force` is off.
pub fn init(dir: &Path, global: bool, force: bool) -> Result<i32, ClientError> {
    let internal = |e: std::io::Error| ClientError::new("internal", e.to_string());
    let files = ["workers.toml", "models.toml"];
    if !force {
        let there: Vec<&str> = files
            .iter()
            .copied()
            .filter(|f| dir.join(f).exists())
            .collect();
        if !there.is_empty() {
            return Err(ClientError::new(
                "usage",
                format!(
                    "{} already in {}; pass --force to overwrite",
                    there.join(", "),
                    dir.display()
                ),
            ));
        }
    }
    std::fs::create_dir_all(dir).map_err(internal)?;
    let dir = std::fs::canonicalize(dir).map_err(internal)?;
    let workers = WORKERS.replace("{FLEET}", &fleet_name(&dir, global));
    std::fs::write(dir.join("workers.toml"), workers).map_err(internal)?;
    std::fs::write(dir.join("models.toml"), models()).map_err(internal)?;
    for f in files {
        println!("wrote {}", dir.join(f).display());
    }
    println!();
    println!("next:");
    println!("  cork serve --detach                  # start the board");
    println!("  cork workers up --detach             # start the dummy workers");
    println!("  cd <a project folder>");
    println!("  cork projects add                    # let agents work there");
    println!("  cork tasks create work \"Say hello\"   # give them something to do");
    println!("  cork inspect                         # watch it on the board");
    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fleet_names_from_folders() {
        assert_eq!(fleet_name(Path::new("/x/My Project"), false), "my-project");
        assert_eq!(fleet_name(Path::new("/x/cork"), false), "cork");
        assert_eq!(fleet_name(Path::new("/x/..."), false), "local");
        assert_eq!(fleet_name(Path::new("/x/repo"), true), "local");
        assert_eq!(fleet_name(Path::new(&"a".repeat(40)), false).len(), 32);
    }

    #[test]
    fn the_templates_load() {
        let models = models();
        let workers = WORKERS.replace("{FLEET}", "demo");
        let f = cork_fleet::Fleet::parse(&workers, &models).unwrap();
        assert_eq!(f.pools.len(), 1);
        assert_eq!(f.pools["dummy"].count, 2);
        assert_eq!(
            f.catalog.models["haiku"].usage.as_deref(),
            Some("claude-json")
        );
        // Uncommenting the Claude pools gives a fleet that loads too.
        let keys = [
            "[pool.",
            "model ",
            "select ",
            "skill ",
            "count ",
            "lease ",
            "max_runtime ",
        ];
        let real: String = workers
            .lines()
            .map(|l| match l.strip_prefix("# ") {
                Some(rest) if keys.iter().any(|k| rest.starts_with(k)) => rest,
                _ => l,
            })
            .map(|l| format!("{l}\n"))
            .collect();
        let f = cork_fleet::Fleet::parse(&real, &models).unwrap();
        assert_eq!(f.pools.len(), 4);
        assert_eq!(f.pools["haiku"].usage.as_deref(), Some("claude-json"));
        assert!(f.pools["haiku"].command[2].contains("--model haiku"));
        // One method for every pool: the same line reads $CORK_SKILL, and
        // only the pool's declared skill differs.
        assert_eq!(f.pools["lead"].skill, "lead");
        assert_eq!(f.pools["haiku"].skill, "worker");
        for p in ["haiku", "sonnet", "lead"] {
            assert!(
                f.pools[p].command[2].contains(r#"$(cat "$CORK_SKILL")"#),
                "{p}"
            );
        }
        assert!(!models.contains("cork-skill.md"));
    }
}
