# Cork guide

The details behind the [README](../README.md): how projects, settings, teams, leading, skills and output work.

## Projects

A project is a folder, named after it: nothing to register. Its channels start with its name, such as `cork-test/work`: a channel's first part is its project. Name a channel in full and it works from anywhere. From inside the folder, `work` is short for it; outside any project's folder, `work` alone is refused, with the projects the board knows.

One board shows every project, with a Projects list in its sidebar that says which team is working on each.

Each task runs in its own copy of the folder, on its own branch (`cork/<task>/<attempt>`), so agents never write in your folder or over each other.

Cork tidies up after itself: once nothing in a channel is open, it removes the copies, and deletes each finished branch whose work is already inside another finished branch. What is left is the branch to review (the last task's, when a plan ends with an integrate task) and the branches of failed tasks. If the folder is not a git repo, Cork runs `git init` in it the first time, with one commit, `cork: starting point`.

## Settings

One file name, `cork.toml`, at two levels. `~/.config/cork/cork.toml` is the default for the machine: its models and teams. A `cork.toml` in a project's folder overrides it by name, so a project can keep its own team or model. Coming from 0.4: the first run that finds the old `teams.toml` or `models.toml` and no `cork.toml` joins them into one, says so, and leaves the old files in place, unused.

## Teams

A team is a named mix of models, defined once in `~/.config/cork/cork.toml`. `cork init` writes two: `dummy` (the default) and `mixed`, Sonnet and Haiku workers. `cork team up mixed` runs another team in a folder. A project can keep its own team in its `cork.toml`, or point at team files elsewhere with `include`; the project's wins. Edit a count while a team runs and it follows; `cork team scale haiku +2` is a quick change. `max_workers` at the top of the home `cork.toml` caps every running team together, for cost.

## Real agents

Run `cork team up mixed`, or set `default = "mixed"` in `~/.config/cork/cork.toml`. Each task is capped at a few dollars, and `cork board stats` shows the real cost.

## Who leads

There is no lead agent to configure. Workers take tasks and keep going until each is done, blocked or failed. **Leading is a role**: whoever is active right now (you, a Claude Code session, any agent) plans the work, posts it to a project's channel, follows it and answers questions. Nobody has to hand it out: posting tasks to a channel nobody leads makes you its lead, and posting or answering keeps you lead. Close the app and the workers carry on; tomorrow another session reads the board and picks up where things are. A good plan ends with one "integrate and test" task that waits on all the others, so the result is one branch to review.

## Skills

Two skills are built into `cork`. Each one teaches an agent how to use Cork, and nothing else.

| Skill | For |
| --- | --- |
| `worker` | Agents that do a task: the commands, the trail to leave, how a run ends. |
| `lead` | Whichever tool leads: plan, post, follow, answer, report. |

There is one way to get each of them:

```bash
cork skill list                 # list them
cork skill show worker          # print one
cork skill install lead         # save one where Claude Code finds it
```

A running board also serves them at `/skills/<name>` and `/llms.txt`. In a team, every worker receives the worker skill as `$CORK_SKILL`.

## How output reads

Plain output is for reading; `--json` is for machines and has every detail. Each command leads with one line: `✓` worked, `!` a warning, `✗` failed, `●` running, `○` not running. Facts follow with their labels lined up, lists are small tables, and anything left running says how to watch and stop it. Errors and warnings say what happened, then what to do, on the next line. Scripts read ids and states from `--json`, never from the text, which may change. Colour and progress show only in a terminal, so logs and tools get plain lines.
