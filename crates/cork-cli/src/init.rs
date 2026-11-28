//! `cork init` (HANDOFF 21.3): a starter fleet that runs as soon as it is
//! written. A dummy pool is on; the Claude pools are written out, commented.

use cork_client::ClientError;
use std::path::Path;

/// The worker skill this `cork` was built with.
const SKILL: &str = include_str!("../../../skills/cork/SKILL.md");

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
# --max-budget-usd caps what one task can spend. The skill file teaches the
# agent how to work on a Cork task; `cork init --force` rewrites it.
[model.haiku]
command = ["sh", "-c", '''exec claude -p 'You were started by `cork tasks run`. Do the Cork task described in $CORK_TASK_TEXT, following the Cork skill in your system prompt.' --model {model} --output-format json --max-budget-usd 0.50 --append-system-prompt "$(cat "{SKILL}")" --allowedTools "Bash,Edit,Write,Read,Glob,Grep"''']
usage = "claude-json"    # read the cost and tokens from Claude Code's JSON, for `cork stats`
tier = 1
cost = 1
keywords = ["general", "code", "docs"]

# Claude Code on Sonnet: stronger, about 3x the price of Haiku.
[model.sonnet]
command = ["sh", "-c", '''exec claude -p 'You were started by `cork tasks run`. Do the Cork task described in $CORK_TASK_TEXT, following the Cork skill in your system prompt.' --model {model} --output-format json --max-budget-usd 2.00 --append-system-prompt "$(cat "{SKILL}")" --allowedTools "Bash,Edit,Write,Read,Glob,Grep"''']
usage = "claude-json"
tier = 2
cost = 3
keywords = ["general", "code", "docs"]
"#;

const WORKERS: &str = r#"# Which pools of workers run on this machine (HANDOFF 16.4).
# Written by `cork init`. Start them with `cork workers up` in this folder.

[fleet]
name = "{FLEET}"           # used in worker names, such as {FLEET}-dummy-1
models = "models.toml"     # the model catalog, next to this file

# Free pretend workers, so you can watch tasks flow before spending anything.
# To go real: comment this pool out and uncomment the haiku pool below.
[pool.dummy]
model = "dummy"
select = "work/"           # take tasks from work/ and every channel under it
count = 2                  # how many workers

# Real agents. Each worker runs in the folder where you ran `cork workers up`,
# so start the fleet inside the git repo you want the agents to work on.
# [pool.haiku]
# model = "haiku"
# select = "work/"
# count = 1
# lease = "15m"            # how long a claim lasts between renewals
# max_runtime = "30m"      # fail a task that runs longer than this

# [pool.sonnet]
# model = "sonnet"
# select = "work/"
# count = 1
# lease = "15m"
# max_runtime = "1h"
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

/// Write the three files into `dir`. Exits 2, writing nothing, if any is
/// already there and `force` is off.
pub fn init(dir: &Path, global: bool, force: bool) -> Result<i32, ClientError> {
    let internal = |e: std::io::Error| ClientError::new("internal", e.to_string());
    let files = ["workers.toml", "models.toml", "cork-skill.md"];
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
    let skill = dir.join("cork-skill.md");
    let models = MODELS.replace("{SKILL}", &skill.display().to_string());
    let workers = WORKERS.replace("{FLEET}", &fleet_name(&dir, global));
    std::fs::write(dir.join("workers.toml"), workers).map_err(internal)?;
    std::fs::write(dir.join("models.toml"), models).map_err(internal)?;
    std::fs::write(&skill, SKILL).map_err(internal)?;
    for f in files {
        println!("wrote {}", dir.join(f).display());
    }
    println!();
    println!("next:");
    println!("  cork serve --detach                  # start the board");
    println!("  cork workers up                      # start the dummy workers");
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
        let models = MODELS.replace("{SKILL}", "/tmp/cork-skill.md");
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
        assert_eq!(f.pools.len(), 3);
        assert_eq!(f.pools["haiku"].usage.as_deref(), Some("claude-json"));
        assert!(f.pools["haiku"].command[2].contains("--model haiku"));
    }
}
