//! The `building-native-apps` agent skill, which teaches coding agents this app's iOS, Android,
//! and desktop conventions. `init` installs it where agents look for skills, next to the ones a Laravel Rust
//! app ships with, and `sync` keeps it in step with this version of the CLI.

use std::path::PathBuf;

use crate::project::Project;

const SKILL: &str = include_str!("../templates/skill.md");

/// Where agents find skills: `.agents/skills` for Amp, Codex, Cursor, and most others, and
/// `.claude/skills` for Claude Code.
pub const PATHS: [&str; 2] =
    [".agents/skills/building-native-apps/SKILL.md", ".claude/skills/building-native-apps/SKILL.md"];

/// The skill's directories before Lairport 0.5, when it was `building-mobile-apps`.
const OLD_DIRS: [&str; 2] = [".agents/skills/building-mobile-apps", ".claude/skills/building-mobile-apps"];

/// The skill's line in the `## Skills` list of `AGENTS.md`.
const LINE: &str = "- `building-native-apps` — The iOS, Android, and desktop apps: `lairport.toml`, native pages, plugins and permissions, `apps/native`, `crates/shared`, and `lairport` commands.";

/// The start of the skill's line before Lairport 0.5.
const OLD_LINE: &str = "- `building-mobile-apps`";

/// Every copy of the skill, to write on `init`.
pub fn files() -> Vec<(&'static str, &'static [u8])> {
    PATHS.iter().map(|path| (*path, SKILL.as_bytes())).collect()
}

/// The copies that are missing or differ from this version's, as `sync` plans its writes.
pub fn outdated(project: &Project) -> Vec<(PathBuf, Vec<u8>)> {
    PATHS
        .iter()
        .map(|path| project.path(path))
        .filter(|path| std::fs::read_to_string(path).ok().as_deref() != Some(SKILL))
        .map(|path| (path, SKILL.as_bytes().to_vec()))
        .collect()
}

/// Deletes the skill's copies from before Lairport 0.5, which `outdated` replaces with the
/// current ones.
pub fn remove_old_files(project: &Project) {
    for dir in OLD_DIRS {
        std::fs::remove_dir_all(project.path(dir)).ok();
    }
}

/// `AGENTS.md` with the skill in its `## Skills` list, adding the list when it has none, or
/// `None` when the skill is already listed.
pub fn list_in_agents(agents: &str) -> Option<String> {
    if agents.contains("`building-native-apps`") {
        return None;
    }
    if let Some(at) = agents.find(OLD_LINE) {
        let end = agents[at..].find('\n').map_or(agents.len(), |end| at + end);
        return Some(format!("{}{LINE}{}", &agents[..at], &agents[end..]));
    }
    let Some(heading) = agents.find("\n## Skills") else {
        let section = format!(
            "## Skills\n\nLoad the relevant skill under `.agents/skills/` when working on these areas:\n\n{LINE}\n"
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
    Some(format!("{}\n{LINE}{}", &agents[..insert_at], &agents[insert_at..]))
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
            format!("# App\n\n## Skills\n\nLoad these:\n\n- `a` — A.\n- `b` — B.\n{LINE}\n\n## Other\n")
        );
        assert_eq!(list_in_agents(&listed), None);

        let added = list_in_agents("# App without skills\n").unwrap();
        assert!(added.starts_with("# App without skills\n\n## Skills\n"), "{added}");
        assert!(added.ends_with(&format!("{LINE}\n")));
        assert_eq!(list_in_agents(&added), None);

        let old = "## Skills\n\n- `building-mobile-apps` — The apps: `mobile.toml`.\n- `b` — B.\n";
        assert_eq!(list_in_agents(old).unwrap(), format!("## Skills\n\n{LINE}\n- `b` — B.\n"));
    }
}
