//! The agent skills that teach coding agents this app's native conventions: `building-native-apps`
//! for the apps themselves, and `releasing-to-the-stores` for taking them to Google Play and the
//! App Store. `init` installs them where agents look for skills, next to the ones a Laravel Rust
//! app ships with, and `sync` keeps them in step with this version of the CLI.

use crate::project::Project;

/// One skill: its name, its SKILL.md, the files it links to, and its line in the `## Skills` list
/// of `AGENTS.md`.
struct Skill {
    name: &'static str,
    text: &'static str,
    /// The name and text of each file in the skill's `references` folder.
    references: &'static [(&'static str, &'static str)],
    line: &'static str,
}

const SKILLS: [Skill; 2] = [
    Skill {
        name: "building-native-apps",
        text: include_str!("../templates/skill.md"),
        references: &[
            ("cloud-builds.md", include_str!("../templates/skill/references/cloud-builds.md")),
            ("device-apis.md", include_str!("../templates/skill/references/device-apis.md")),
            ("mobile-review.md", include_str!("../templates/skill/references/mobile-review.md")),
            ("paid-plugins.md", include_str!("../templates/skill/references/paid-plugins.md")),
            ("verify.md", include_str!("../templates/skill/references/verify.md")),
        ],
        line: "- `building-native-apps` — The iOS, Android, and desktop apps: `lairport.toml`, native pages, plugins and permissions, `apps/native`, `crates/shared`, and `lairport` commands.",
    },
    Skill {
        name: "releasing-to-the-stores",
        text: include_str!("../templates/releasing-skill.md"),
        references: &[],
        line: "- `releasing-to-the-stores` — Taking the app to Google Play and the App Store: store accounts, keys, the first upload, and `build --cloud --submit`.",
    },
];

/// Where agents find skills: `.agents/skills` for Amp, Codex, Cursor, and most others, and
/// `.claude/skills` for Claude Code.
const DIRS: [&str; 2] = [".agents/skills", ".claude/skills"];

/// The skill's directories before Lairport 0.5, when it was `building-mobile-apps`.
const OLD_DIRS: [&str; 2] = [".agents/skills/building-mobile-apps", ".claude/skills/building-mobile-apps"];

/// The start of the skill's line before Lairport 0.5.
const OLD_LINE: &str = "- `building-mobile-apps`";

/// Every copy of every skill, by its path in the app.
pub fn files() -> Vec<(String, &'static [u8])> {
    SKILLS.iter().flat_map(|skill| DIRS.iter().flat_map(|dir| skill.files(dir))).collect()
}

impl Skill {
    fn files(&self, dir: &str) -> Vec<(String, &'static [u8])> {
        let folder = format!("{dir}/{}", self.name);
        let references =
            self.references.iter().map(|(name, text)| (format!("{folder}/references/{name}"), text.as_bytes()));
        std::iter::once((format!("{folder}/SKILL.md"), self.text.as_bytes())).chain(references).collect()
    }
}

/// Deletes the skill's copies from before Lairport 0.5, which `sync` replaces with the current
/// ones.
pub fn remove_old_files(project: &Project) {
    for dir in OLD_DIRS {
        std::fs::remove_dir_all(project.path(dir)).ok();
    }
}

/// `AGENTS.md` with every skill in its `## Skills` list, adding the list when it has none, or
/// `None` when they are all listed already.
pub fn list_in_agents(agents: &str) -> Option<String> {
    let listed = SKILLS.iter().fold(agents.to_owned(), |agents, skill| list_one(&agents, skill).unwrap_or(agents));
    (listed != agents).then_some(listed)
}

fn list_one(agents: &str, skill: &Skill) -> Option<String> {
    let line = skill.line;
    if agents.contains(&format!("`{}`", skill.name)) {
        return None;
    }
    if skill.name == "building-native-apps"
        && let Some(at) = agents.find(OLD_LINE)
    {
        let end = agents[at..].find('\n').map_or(agents.len(), |end| at + end);
        return Some(format!("{}{line}{}", &agents[..at], &agents[end..]));
    }
    // A list at the very top of the file has no newline before its heading.
    let heading = if agents.starts_with("## Skills") { Some(0) } else { agents.find("\n## Skills") };
    let Some(heading) = heading else {
        let section = format!(
            "## Skills\n\nLoad the relevant skill under `.agents/skills/` when working on these areas:\n\n{line}\n"
        );
        return Some(format!("{}\n\n{section}", agents.trim_end()));
    };
    let section_end = agents[heading + 1..].find("\n## ").map_or(agents.len(), |end| heading + 1 + end);
    let insert_at = match agents[heading..section_end].rfind("\n- ") {
        Some(last_item) => {
            let last_item = last_item + heading;
            agents[last_item + 1..].find('\n').map_or(agents.len(), |end| last_item + 1 + end)
        }
        None => agents[heading + 1..].find('\n').map_or(agents.len(), |end| heading + 1 + end),
    };
    Some(format!("{}\n{line}{}", &agents[..insert_at], &agents[insert_at..]))
}

#[cfg(test)]
mod tests {
    use clap::CommandFactory;

    use super::*;

    #[test]
    fn a_skills_references_sit_beside_it() {
        let skill = Skill { name: "a", text: "A", references: &[("b.md", "B")], line: "" };
        let expected = [("dir/a/SKILL.md".to_owned(), &b"A"[..]), ("dir/a/references/b.md".to_owned(), &b"B"[..])];
        assert_eq!(skill.files("dir"), expected);
    }

    #[test]
    fn the_skills_name_only_real_commands_and_flags() {
        let mut cli = crate::Cli::command();
        cli.build();
        assert_eq!(unknown_word(&cli, "lairport deploy android").as_deref(), Some("deploy"));
        assert_eq!(unknown_word(&cli, "lairport credentials android make").as_deref(), Some("make"));
        assert_eq!(unknown_word(&cli, "lairport build ios --fast=1").as_deref(), Some("--fast"));
        assert_eq!(unknown_word(&cli, "lairport build ios [--simulator] -- --verbose"), None);

        let mut wrong = Vec::new();
        for (path, text) in files() {
            let commands = lairport_commands(std::str::from_utf8(text).unwrap());
            assert!(!path.ends_with("SKILL.md") || !commands.is_empty(), "{path} names no command");
            wrong.extend(commands.into_iter().filter_map(|command| {
                unknown_word(&cli, command).map(|word| format!("{path}: `{word}` in `{command}`"))
            }));
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    #[test]
    fn the_skill_stays_small() {
        for (path, text) in files() {
            let text = std::str::from_utf8(text).unwrap();
            if path.ends_with("SKILL.md") {
                assert!(text.len() <= 25_000, "{path} is {} bytes; move a part of it to a reference", text.len());
            }
            // Agents load this one for every change to the app.
            if path.contains("building-native-apps") {
                let long =
                    text.lines().filter(|line| line.trim_start().starts_with("- ") && line.chars().count() > 600);
                assert_eq!(long.collect::<Vec<_>>(), Vec::<&str>::new(), "{path}: split these bullets");
            }
        }
    }

    #[test]
    fn the_skill_says_which_paid_plugins_are_in_alpha() {
        let guide = SKILLS[0].references.iter().find(|(name, _)| *name == "device-apis.md").unwrap().1;
        for plugin in lairport_config::PLUGINS.iter().filter(|plugin| plugin.registry.is_some()) {
            let label = match plugin.stage {
                lairport_config::Stage::Alpha => format!("`{}` (paid, Alpha) |", plugin.key),
                _ => format!("`{}` (paid) |", plugin.key),
            };
            assert!(guide.contains(&label), "device-apis.md has no {label}");
        }
    }

    #[test]
    fn the_skills_front_matter_is_valid_yaml() {
        for skill in &SKILLS {
            let front = skill.text.strip_prefix("---\n").and_then(|text| text.split_once("\n---\n")).unwrap().0;
            let front =
                &yaml_rust2::YamlLoader::load_from_str(front).unwrap_or_else(|e| panic!("{}: {e}", skill.name))[0];
            assert_eq!(front["name"].as_str(), Some(skill.name));
            assert!(front["description"].as_str().is_some_and(|text| !text.is_empty()), "{}", skill.name);
        }
    }

    /// The `lairport ...` commands in code spans and at the start of a line in code blocks.
    fn lairport_commands(text: &str) -> Vec<&str> {
        let mut in_block = false;
        let mut commands = Vec::new();
        for line in text.lines() {
            if line.trim_start().starts_with("```") {
                in_block = !in_block;
            } else if in_block {
                commands.push(line.split(" #").next().unwrap_or_default().trim());
            } else {
                commands.extend(line.split('`').skip(1).step_by(2));
            }
        }
        commands.retain(|command| command.starts_with("lairport "));
        commands
    }

    /// The first subcommand or flag in `command` that the CLI doesn't have.
    fn unknown_word(cli: &clap::Command, command: &str) -> Option<String> {
        let mut current = cli;
        for word in command.split_whitespace().skip(1).map(|word| word.trim_matches(['[', ']'])) {
            if word == "--" {
                return None;
            }
            if word.starts_with('-') {
                let flag = word.split('=').next().unwrap_or(word);
                let known = current.get_arguments().any(|arg| {
                    let long = arg.get_long_and_visible_aliases().unwrap_or_default();
                    let short = arg.get_short_and_visible_aliases().unwrap_or_default();
                    long.iter().any(|name| flag == format!("--{name}"))
                        || short.iter().any(|name| flag == format!("-{name}"))
                });
                if !known {
                    return Some(flag.to_owned());
                }
            } else if let Some(subcommand) = current.find_subcommand(word) {
                current = subcommand;
            } else if current.has_subcommands() && current.get_positionals().next().is_none() && !word.starts_with('<')
            {
                return Some(word.to_owned());
            }
        }
        None
    }

    #[test]
    fn the_skill_is_listed_once_after_the_last_skill_or_in_a_new_list() {
        let agents = "# App\n\n## Skills\n\nLoad these:\n\n- `a` — A.\n- `b` — B.\n\n## Other\n";
        let listed = list_in_agents(agents).unwrap();
        assert_eq!(
            listed,
            format!(
                "# App\n\n## Skills\n\nLoad these:\n\n- `a` — A.\n- `b` — B.\n{}\n{}\n\n## Other\n",
                SKILLS[0].line, SKILLS[1].line
            )
        );
        assert_eq!(list_in_agents(&listed), None);

        let added = list_in_agents("# App without skills\n").unwrap();
        assert!(added.starts_with("# App without skills\n\n## Skills\n"), "{added}");
        assert!(added.ends_with(&format!("{}\n{}\n", SKILLS[0].line, SKILLS[1].line)), "{added}");
        assert_eq!(list_in_agents(&added), None);

        let old = "## Skills\n\n- `building-mobile-apps` — The apps: `mobile.toml`.\n- `b` — B.\n";
        assert_eq!(
            list_in_agents(old).unwrap(),
            format!("## Skills\n\n{}\n- `b` — B.\n{}\n", SKILLS[0].line, SKILLS[1].line)
        );
    }
}
