//! What the app draws around a page, worked out from `[[tabs]]` and `[[rules]]` as its Swift and
//! Kotlin do, and warnings for what a phone may read in another way than this crate.

use std::cmp::Reverse;
use std::collections::HashMap;
use std::ops::Range;
use std::sync::{LazyLock, Mutex, PoisonError};

use regex::Regex;
use regex_syntax::ast::{self, AssertionKind, Ast, ClassSetBinaryOpKind, ClassSetItem, ClassUnicodeKind, Flag};

use crate::diagnostic::{Issue, path};
use crate::{Config, Presentation, Rule};

/// Which of the app's native bars a page has around it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PageChrome {
    /// Whether the native header shows above the page.
    pub header: bool,
    /// Whether the native tab bar shows below the page.
    pub tabs: bool,
}

impl Config {
    /// What the app at `app_version` draws around the page at `path`, which has no query and is
    /// percent-decoded, as the phones see it. A page in a sheet has both, because the sheet has its
    /// own bar and covers the page's. Without a version, no rule with a `minimum_version` applies.
    ///
    /// ```
    /// # let toml = r#"
    /// # [app]
    /// # name = "Acme"
    /// # id = "com.acme.receipts"
    /// # [server]
    /// # url = "https://acme.com"
    /// # [header]
    /// # [[tabs]]
    /// # title = "Home"
    /// # path = "/dashboard"
    /// # icon = "home"
    /// # [[tabs]]
    /// # title = "Settings"
    /// # path = "/settings"
    /// # icon = "settings"
    /// # "#;
    /// let config = lairport_config::Config::parse(toml, "lairport.toml").unwrap();
    /// assert!(config.page_chrome("/settings/profile", None).tabs);
    /// assert!(!config.page_chrome("/login", None).tabs);
    /// ```
    pub fn page_chrome(&self, path: &str, app_version: Option<&str>) -> PageChrome {
        let path = if path.is_empty() { "/" } else { path };
        let rules: Vec<&Rule> = self
            .rules_for(app_version)
            .filter(|rule| rule.patterns.iter().any(|pattern| matches(pattern, path)))
            .collect();
        // Each key comes from the last matching rule that sets it.
        if rules.iter().rev().find_map(|rule| rule.presentation) == Some(Presentation::Modal) {
            return PageChrome { header: true, tabs: true };
        }
        let header = rules.iter().rev().find_map(|rule| rule.header).unwrap_or(true);
        PageChrome { header: self.header.is_some() && header, tabs: self.tab_of(path).is_some() }
    }

    /// The rules that the app at `app_version` gets: those with no `minimum_version`, or one that it
    /// has reached.
    pub(crate) fn rules_for(&self, app_version: Option<&str>) -> impl Iterator<Item = &Rule> {
        let app = app_version.and_then(version_numbers);
        self.rules.iter().filter(move |rule| {
            let Some(minimum) = &rule.minimum_version else { return true };
            app.zip(version_numbers(minimum)).is_some_and(|(app, minimum)| app >= minimum)
        })
    }

    /// The tab that the page at `path` is under: of those that match, the one with the most
    /// segments, then the one with the most plain segments, then the first.
    fn tab_of(&self, path: &str) -> Option<usize> {
        let matching = self.tabs.iter().enumerate().filter(|(_, tab)| is_under(&tab.path, path));
        matching.min_by_key(|(_, tab)| Reverse(rank(&tab.path))).map(|(index, _)| index)
    }

    /// The phones without screens of their own, when a rule opens pages in them. The pages still
    /// open there, as web pages, so this is no error.
    pub fn native_screen_warnings(&self) -> Vec<String> {
        messages(self.native_screen_issues())
    }

    pub(crate) fn native_screen_issues(&self) -> Vec<Issue> {
        let native = |rule: &&Rule| rule.presentation == Some(Presentation::Native);
        let Some(rule) = self.rules_for(Some(&self.app.version)).find(native) else { return Vec::new() };
        let index = self.rules.iter().position(|other| std::ptr::eq(other, rule)).unwrap_or_default();
        [("iOS", self.native_screens.ios), ("Android", self.native_screens.android)]
            .into_iter()
            .filter(|(_, has_screens)| !has_screens)
            .map(|(phone, _)| {
                let message = format!(
                    "The {phone} app has no native screens, so pages with `presentation = \"native\"` open there as web pages. Run `lairport install native-screens` to add them."
                );
                let at = path("rules").index(index).key("presentation");
                Issue::new("lairport_toml::no_native_screens", at, message)
            })
            .collect()
    }

    /// Rule patterns that a phone may refuse or read in another way, and tab paths that can match
    /// the same page. The app still works, so these are no errors.
    pub fn navigation_warnings(&self) -> Vec<String> {
        messages(self.navigation_issues())
    }

    pub(crate) fn navigation_issues(&self) -> Vec<Issue> {
        let patterns = self.rules.iter().enumerate().flat_map(|(rule, Rule { patterns, .. })| {
            patterns.iter().enumerate().filter_map(move |(index, pattern)| {
                let message = format!("`{pattern}` is not a pattern every phone can read. {}", phone_fix(pattern)?);
                let at = path("rules").index(rule).key("patterns").index(index);
                Some(Issue::new("lairport_toml::phone_pattern", at, message))
            })
        });
        let paths: Vec<&str> = self.tabs.iter().map(|tab| tab.path.as_str()).collect();
        let tabs = paths.iter().enumerate().flat_map(|(index, first)| {
            let later = paths.iter().enumerate().skip(index + 1);
            later.filter(|(_, second)| overlap(first, second)).map(move |(index, second)| {
                let message = format!(
                    "`{first}` and `{second}` can both match one page. The first one wins; make one path longer."
                );
                Issue::new("lairport_toml::overlapping_tabs", path("tabs").index(index).key("path"), message)
            })
        });
        patterns.chain(tabs).collect()
    }
}

fn messages(issues: Vec<Issue>) -> Vec<String> {
    issues.into_iter().map(|issue| issue.message).collect()
}

/// The three numbers of a version such as `1.2.0-beta.1`.
pub(crate) fn version_numbers(version: &str) -> Option<[u64; 3]> {
    let numbers = version.split(['-', '+']).next()?;
    let numbers: Vec<u64> = numbers.split('.').map(str::parse).collect::<Result<_, _>>().ok()?;
    numbers.try_into().ok()
}

/// Whether `pattern` matches `path`. The server asks for each page, so a pattern is compiled once.
fn matches(pattern: &str, path: &str) -> bool {
    static COMPILED: LazyLock<Mutex<HashMap<String, Option<Regex>>>> = LazyLock::new(Mutex::default);
    let mut compiled = COMPILED.lock().unwrap_or_else(PoisonError::into_inner);
    if !compiled.contains_key(pattern) {
        compiled.insert(pattern.to_owned(), Regex::new(pattern).ok());
    }
    let regex = compiled[pattern].clone();
    drop(compiled);
    regex.is_some_and(|regex| regex.is_match(path))
}

fn segments(path: &str) -> impl Iterator<Item = &str> {
    path.split('/').filter(|segment| !segment.is_empty())
}

fn is_parameter(segment: &str) -> bool {
    segment.starts_with('{')
}

/// Whether `page` is a tab's own page or one below it.
fn is_under(tab: &str, page: &str) -> bool {
    let mut page = segments(page);
    segments(tab).all(|part| page.next().is_some_and(|segment| is_parameter(part) || part == segment))
}

/// A tab path's number of segments, and of plain ones.
fn rank(tab: &str) -> (usize, usize) {
    (segments(tab).count(), segments(tab).filter(|segment| !is_parameter(segment)).count())
}

/// Whether two tab paths rank the same and can match one page, so only their order decides.
fn overlap(first: &str, second: &str) -> bool {
    rank(first) == rank(second)
        && segments(first).zip(segments(second)).all(|(a, b)| is_parameter(a) || is_parameter(b) || a == b)
}

/// How to write `pattern` for the phones, when it has syntax that ICU, the engine of both, lacks or
/// reads in another way. `None` for a pattern they read as this crate does.
fn phone_fix(pattern: &str) -> Option<String> {
    let ast = ast::parse::Parser::new().parse(pattern).ok()?;
    let Ok(mut syntax) = ast::visit(&ast, RustSyntax::default());
    // From the end, so that the places before stay the same.
    syntax.rewrites.sort_by_key(|(place, _)| Reverse(place.start));
    let mut fixed = pattern.to_owned();
    for (place, text) in &syntax.rewrites {
        fixed.replace_range(place.clone(), text);
    }
    let without = syntax.unsupported.join(" and ");
    match (fixed == pattern, without.is_empty()) {
        (true, true) => None,
        (true, false) => Some(format!("Write it without {without}.")),
        (false, true) => Some(format!("Write `{fixed}`.")),
        (false, false) => Some(format!("Write `{fixed}`, but without {without}.")),
    }
}

/// The parts of a pattern that only Rust reads this way.
#[derive(Default)]
struct RustSyntax {
    /// Places with another spelling that means the same on a phone.
    rewrites: Vec<(Range<usize>, String)>,
    /// What has no other spelling.
    unsupported: Vec<String>,
}

impl RustSyntax {
    fn rewrite(&mut self, span: &ast::Span, text: impl Into<String>) {
        self.rewrites.push((span.start.offset..span.end.offset, text.into()));
    }

    fn lacks(&mut self, syntax: String) {
        if !self.unsupported.contains(&syntax) {
            self.unsupported.push(syntax);
        }
    }

    /// `\u{e9}` and `\U{e9}`, which ICU knows only as `\x{e9}`.
    fn literal(&mut self, literal: &ast::Literal) {
        use ast::HexLiteralKind::{UnicodeLong, UnicodeShort};
        if let ast::LiteralKind::HexBrace(UnicodeShort | UnicodeLong) = literal.kind {
            self.rewrite(&literal.span, format!("\\x{{{:x}}}", u32::from(literal.c)));
        }
    }

    fn flags(&mut self, flags: &ast::Flags) {
        for item in &flags.items {
            let name = match item.kind {
                ast::FlagsItemKind::Flag(Flag::Unicode) => 'u',
                ast::FlagsItemKind::Flag(Flag::SwapGreed) => 'U',
                ast::FlagsItemKind::Flag(Flag::CRLF) => 'R',
                _ => continue,
            };
            self.lacks(format!("the flag `{name}`"));
        }
    }

    /// `\pL`, which ICU knows only as `\p{L}`.
    fn unicode_class(&mut self, class: &ast::ClassUnicode) {
        if let ClassUnicodeKind::OneLetter(letter) = class.kind {
            let p = if class.negated { 'P' } else { 'p' };
            self.rewrite(&class.span, format!("\\{p}{{{letter}}}"));
        }
    }
}

impl ast::Visitor for RustSyntax {
    type Output = Self;
    type Err = std::convert::Infallible;

    fn finish(self) -> Result<Self, Self::Err> {
        Ok(self)
    }

    fn visit_pre(&mut self, ast: &Ast) -> Result<(), Self::Err> {
        match ast {
            Ast::Flags(set) => self.flags(&set.flags),
            Ast::Group(group) => match &group.kind {
                ast::GroupKind::CaptureName { starts_with_p, name } => {
                    // ICU takes only letters and digits in a name. A rule never uses it, so it can go.
                    let plain = name.name.chars().all(|c| c.is_ascii_alphanumeric());
                    if *starts_with_p || !plain {
                        let end = name.span.end.offset + 1;
                        let open = if plain { format!("(?<{}>", name.name) } else { "(".to_owned() };
                        self.rewrites.push((group.span.start.offset..end, open));
                    }
                }
                ast::GroupKind::NonCapturing(flags) => self.flags(flags),
                ast::GroupKind::CaptureIndex(_) => {}
            },
            // ICU reads `\<` as `<`, and refuses the others.
            Ast::Assertion(assertion) => match assertion.kind {
                AssertionKind::WordBoundaryStart
                | AssertionKind::WordBoundaryEnd
                | AssertionKind::WordBoundaryStartAngle
                | AssertionKind::WordBoundaryEndAngle
                | AssertionKind::WordBoundaryStartHalf
                | AssertionKind::WordBoundaryEndHalf => self.rewrite(&assertion.span, r"\b"),
                _ => {}
            },
            Ast::Literal(literal) if literal.c == '}' && literal.kind == ast::LiteralKind::Verbatim => {
                self.rewrite(&literal.span, r"\}");
            }
            Ast::Literal(literal) => self.literal(literal),
            Ast::ClassUnicode(class) => self.unicode_class(class),
            _ => {}
        }
        Ok(())
    }

    fn visit_class_set_item_pre(&mut self, item: &ClassSetItem) -> Result<(), Self::Err> {
        match item {
            ClassSetItem::Unicode(class) => self.unicode_class(class),
            ClassSetItem::Literal(literal) => self.literal(literal),
            ClassSetItem::Range(range) => {
                self.literal(&range.start);
                self.literal(&range.end);
            }
            _ => {}
        }
        Ok(())
    }

    fn visit_class_set_binary_op_pre(&mut self, op: &ast::ClassSetBinaryOp) -> Result<(), Self::Err> {
        if op.kind == ClassSetBinaryOpKind::SymmetricDifference {
            self.lacks("`~~`".to_owned());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `tests/tabs.json` is also the table for `lairport verify`, which picks tabs in JavaScript.
    #[test]
    fn a_page_is_under_the_most_specific_tab() {
        let cases: Vec<serde_json::Value> = serde_json::from_str(include_str!("../tests/tabs.json")).unwrap();
        for case in &cases {
            let tabs = case["tabs"].as_array().unwrap().iter().map(|path| {
                let path = path.as_str().unwrap();
                format!("[[tabs]]\ntitle = \"Tab\"\npath = \"{path}\"\nicon = \"home\"\n")
            });
            let toml = format!(
                "[app]\nname = \"Acme\"\nid = \"com.acme.app\"\n[server]\nurl = \"https://acme.com\"\n{}",
                tabs.collect::<String>()
            );
            let config = Config::parse(&toml, "lairport.toml").unwrap();
            for (page, tab) in case["pages"].as_object().unwrap() {
                let expected = tab.as_u64().map(|tab| tab as usize);
                assert_eq!(config.tab_of(page), expected, "{page} in {}", case["tabs"]);
                let chrome = PageChrome { header: false, tabs: expected.is_some() };
                assert_eq!(config.page_chrome(page, None), chrome, "{page} in {}", case["tabs"]);
            }
        }
    }
}
