//! The agent skills that teach coding agents this app's native conventions: `building-native-apps`
//! for the apps themselves, and `releasing-to-the-stores` for taking them to Google Play and the
//! App Store. `init` installs them where agents look for skills, next to the ones a Laravel Rust
//! app ships with, and `sync` keeps them in step with this version of the CLI.

use std::path::PathBuf;

use crate::project::Project;

/// One skill: its name, its SKILL.md, and its line in the `## Skills` list of `AGENTS.md`.
struct Skill {
    name: &'static str,
    text: &'static str,
    line: &'static str,
}

const SKILLS: [Skill; 2] = [
    Skill {
        name: "building-native-apps",
        text: include_str!("../templates/skill.md"),
        line: "- `building-native-apps` — The iOS, Android, and desktop apps: `lairport.toml`, native pages, plugins and permissions, `apps/native`, `crates/shared`, and `lairport` commands.",
    },
    Skill {
        name: "releasing-to-the-stores",
        text: include_str!("../templates/releasing-skill.md"),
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

/// Every copy of every skill, to write on `init`.
pub fn files() -> Vec<(String, &'static [u8])> {
    SKILLS
        .iter()
        .flat_map(|skill| DIRS.iter().map(move |dir| (format!("{dir}/{}/SKILL.md", skill.name), skill.text.as_bytes())))
        .collect()
}

/// The copies that are missing or differ from this version's, as `sync` plans its writes.
pub fn outdated(project: &Project) -> Vec<(PathBuf, Vec<u8>)> {
    files()
        .into_iter()
        .map(|(path, text)| (project.path(&path), text))
        .filter(|(path, text)| std::fs::read(path).ok().as_deref() != Some(*text))
        .map(|(path, text)| (path, text.to_vec()))
        .collect()
}

/// Deletes the skill's copies from before Lairport 0.5, which `outdated` replaces with the
/// current ones.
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
    use super::*;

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
