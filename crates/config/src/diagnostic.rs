use std::fmt;
use std::ops::Range;

use miette::{Diagnostic, LabeledSpan, NamedSource, SourceSpan};

/// One step in a path to a value in `lairport.toml`, such as `tabs`, `[1]`, `icon`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Segment {
    Key(String),
    Index(usize),
}

/// A path to a value in `lairport.toml`, displayed as `tabs[1].icon`.
#[derive(Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct KeyPath(pub Vec<Segment>);

impl KeyPath {
    pub fn key(mut self, key: impl Into<String>) -> Self {
        self.0.push(Segment::Key(key.into()));
        self
    }

    pub fn index(mut self, index: usize) -> Self {
        self.0.push(Segment::Index(index));
        self
    }

    pub fn join(mut self, inner: &[Segment]) -> Self {
        self.0.extend_from_slice(inner);
        self
    }

    pub fn starts_with(&self, outer: &KeyPath) -> bool {
        self.0.starts_with(&outer.0)
    }

    pub fn strip_prefix(&self, outer: &KeyPath) -> Option<KeyPath> {
        self.0.strip_prefix(outer.0.as_slice()).map(|inner| KeyPath(inner.to_vec()))
    }
}

/// Builds a [`KeyPath`] from dotted keys, such as `path("app.id")`.
pub fn path(dotted: &str) -> KeyPath {
    dotted.split('.').fold(KeyPath::default(), KeyPath::key)
}

impl fmt::Display for KeyPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (i, segment) in self.0.iter().enumerate() {
            match segment {
                Segment::Key(key) if i == 0 => write!(f, "{key}")?,
                Segment::Key(key) => write!(f, ".{key}")?,
                Segment::Index(index) => write!(f, "[{index}]")?,
            }
        }
        Ok(())
    }
}

/// One problem in `lairport.toml`, pointing at the line it is on.
#[derive(Debug, Clone)]
pub struct Issue {
    pub(crate) code: &'static str,
    pub(crate) path: KeyPath,
    pub(crate) message: String,
    pub(crate) label: String,
    pub(crate) help: Option<String>,
    pub(crate) span: Option<Range<usize>>,
    pub(crate) source: Option<NamedSource<String>>,
    pub(crate) line: Option<usize>,
}

impl Issue {
    pub(crate) fn new(code: &'static str, path: KeyPath, message: impl Into<String>) -> Self {
        Self {
            code,
            path,
            message: message.into(),
            label: String::new(),
            help: None,
            span: None,
            source: None,
            line: None,
        }
    }

    pub(crate) fn label(mut self, label: impl Into<String>) -> Self {
        self.label = label.into();
        self
    }

    pub(crate) fn help(mut self, help: impl Into<String>) -> Self {
        self.help = Some(help.into());
        self
    }

    /// A stable identifier for the kind of problem, such as `lairport_toml::unknown_key`.
    pub fn code(&self) -> &'static str {
        self.code
    }

    /// The path of the offending key, such as `tabs[1].icon`. Empty for syntax errors.
    pub fn path(&self) -> String {
        self.path.to_string()
    }

    pub fn message(&self) -> &str {
        &self.message
    }

    pub fn help_text(&self) -> Option<&str> {
        self.help.as_deref()
    }

    /// The 1-based line the problem is on, when it is on one.
    pub fn line(&self) -> Option<usize> {
        self.line
    }

    pub(crate) fn locate(&mut self, span: Option<Range<usize>>, source: &NamedSource<String>) {
        if let Some(span) = &span {
            self.line = Some(source.inner()[..span.start.min(source.inner().len())].matches('\n').count() + 1);
        }
        self.span = span;
        self.source = Some(source.clone());
    }
}

impl fmt::Display for Issue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Issue {}

impl Diagnostic for Issue {
    fn code<'a>(&'a self) -> Option<Box<dyn fmt::Display + 'a>> {
        Some(Box::new(self.code))
    }

    fn help<'a>(&'a self) -> Option<Box<dyn fmt::Display + 'a>> {
        self.help.as_ref().map(|help| Box::new(help) as Box<dyn fmt::Display>)
    }

    fn source_code(&self) -> Option<&dyn miette::SourceCode> {
        self.source.as_ref().map(|source| source as &dyn miette::SourceCode)
    }

    fn labels(&self) -> Option<Box<dyn Iterator<Item = LabeledSpan> + '_>> {
        let span = self.span.clone()?;
        let label = (!self.label.is_empty()).then(|| self.label.clone());
        let span = SourceSpan::new(span.start.into(), span.end - span.start);
        Some(Box::new(std::iter::once(LabeledSpan::new_with_span(label, span))))
    }
}

/// Every problem found in a `lairport.toml`. Its [`Diagnostic`] output shows each problem with the
/// lines it is on, so print it with `miette`.
#[derive(Debug, Clone)]
pub struct ConfigError {
    name: String,
    issues: Vec<Issue>,
}

impl ConfigError {
    pub(crate) fn new(name: &str, issues: Vec<Issue>) -> Self {
        Self { name: name.to_owned(), issues }
    }

    pub fn issues(&self) -> &[Issue] {
        &self.issues
    }
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.issues.len() {
            1 => write!(f, "{} has a problem", self.name),
            n => write!(f, "{} has {n} problems", self.name),
        }
    }
}

impl std::error::Error for ConfigError {}

impl Diagnostic for ConfigError {
    fn code<'a>(&'a self) -> Option<Box<dyn fmt::Display + 'a>> {
        Some(Box::new("lairport_toml::invalid"))
    }

    fn related<'a>(&'a self) -> Option<Box<dyn Iterator<Item = &'a dyn Diagnostic> + 'a>> {
        Some(Box::new(self.issues.iter().map(|issue| issue as &dyn Diagnostic)))
    }
}

/// The closest of `candidates` to `input`, when it is close enough to be a likely typo.
pub(crate) fn closest<'a>(input: &str, candidates: impl IntoIterator<Item = &'a str>) -> Option<&'a str> {
    let input = input.to_lowercase();
    candidates
        .into_iter()
        .map(|candidate| (strsim::jaro_winkler(&input, &candidate.to_lowercase()), candidate))
        .filter(|(score, _)| *score >= 0.8)
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, candidate)| candidate)
}
