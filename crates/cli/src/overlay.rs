//! The app's own entries for the Android project, from `resources/native/android`. `sync` puts
//! them in the project that Tauri makes, so nobody edits `gen/android`.

use std::io::ErrorKind;

use lairport_config::AndroidOverlay;
use miette::{Report, Result, miette};
use roxmltree::{Document, Node};

use crate::project::{Project, cannot_read};

/// Elements for `AndroidManifest.xml`, in `resources/native`.
const MANIFEST: &str = "android/manifest.xml";

/// Kotlin for the end of `app/build.gradle.kts`, in `resources/native`.
const GRADLE: &str = "android/build.gradle.kts";

/// The app's own entries; empty without the files.
pub fn read(project: &Project) -> Result<AndroidOverlay> {
    let mut overlay = match file(project, MANIFEST)? {
        Some(xml) => manifest(&project.resource(MANIFEST), &xml)?,
        None => AndroidOverlay::default(),
    };
    if let Some(kotlin) = file(project, GRADLE)? {
        refuse_imports(&project.resource(GRADLE), &kotlin)?;
        overlay.gradle = kotlin;
    }
    Ok(overlay)
}

fn file(project: &Project, name: &str) -> Result<Option<String>> {
    let path = project.path(&project.resource(name));
    match std::fs::read_to_string(&path) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(cannot_read(&path)(error)),
    }
}

/// The elements in `xml`, the manifest at `name`.
fn manifest(name: &str, xml: &str) -> Result<AndroidOverlay> {
    let invalid = |problem: String| {
        miette!(
            code = "sync::invalid_android_manifest",
            help = "put your elements between `<manifest xmlns:android=\"http://schemas.android.com/apk/res/android\">` and `</manifest>`, as in an AndroidManifest.xml",
            "{name} is not a valid Android manifest: {problem}"
        )
    };
    let document = Document::parse(xml).map_err(|error| invalid(error.to_string()))?;
    let root = document.root_element();
    if !root.has_tag_name("manifest") {
        return Err(invalid(format!("it starts with <{}>, not <manifest>", root.tag_name().name())));
    }
    let (applications, elements): (Vec<Node>, Vec<Node>) =
        root.children().filter(Node::is_element).partition(|node| node.has_tag_name("application"));
    for node in std::iter::once(root).chain(applications.iter().copied()) {
        if let Some(attribute) = node.attributes().next() {
            return Err(attribute_problem(name, &document, node, attribute.range_qname()));
        }
    }
    let services = applications.iter().flat_map(Node::children).filter(Node::is_element);
    Ok(AndroidOverlay {
        manifest: elements.into_iter().map(|node| element(xml, node, "    ")).collect(),
        application: services.map(|node| element(xml, node, "        ")).collect(),
        gradle: String::new(),
    })
}

/// `<manifest>` and `<application>` are Tauri's own, so an attribute on them would be lost.
fn attribute_problem(name: &str, document: &Document, node: Node, attribute: std::ops::Range<usize>) -> Report {
    miette!(
        code = "sync::invalid_android_manifest",
        help = "remove it; only the elements inside <manifest> and <application> go into the Android project",
        "{name}:{} sets `{}` on <{}>, which Lairport can't add",
        document.text_pos_at(attribute.start).row,
        &document.input_text()[attribute],
        node.tag_name().name()
    )
}

/// `node` as `xml` has it, on lines of its own. It declares the XML namespaces it uses, such as
/// `tools`, because Tauri's manifest declares only `android`.
fn element(xml: &str, node: Node, indent: &str) -> String {
    let text = &xml[node.range()];
    let opening = node.first_child().map_or(text, |child| &text[..child.range().start - node.range().start]);
    let declares =
        |prefix: &str| opening.split(&format!("xmlns:{prefix}")).skip(1).any(|rest| rest.trim_start().starts_with('='));
    let declared: String = node
        .parent()
        .into_iter()
        .flat_map(|parent| parent.namespaces())
        .filter_map(|namespace| Some((namespace.name()?, namespace.uri())))
        .filter(|(prefix, _)| !["android", "xml"].contains(prefix))
        .filter(|(prefix, _)| text.contains(&format!("{prefix}:")) && !declares(prefix))
        .map(|(prefix, uri)| format!(" xmlns:{prefix}=\"{uri}\""))
        .collect();
    let end = text.find(|c: char| c.is_whitespace() || c == '/' || c == '>').unwrap_or(text.len());
    format!("{indent}{}{declared}{}\n", &text[..end], &text[end..])
}

/// Kotlin takes `import` lines only at the top of a file, and this text goes at the end of one.
fn refuse_imports(name: &str, kotlin: &str) -> Result<()> {
    let import = kotlin
        .lines()
        .enumerate()
        .find_map(|(at, line)| Some((at + 1, line.trim().strip_prefix("import ")?.split_whitespace().next()?)));
    let Some((line, class)) = import else { return Ok(()) };
    let help = match class {
        "java.util.Properties" => "remove the line; app/build.gradle.kts has it already".to_owned(),
        // In a Gradle script, `java` is the project's own extension, except where a type goes.
        _ if class.starts_with("java.") => match class.rsplit('.').next() {
            Some("*") | None => {
                "write a `typealias` for each class you use instead, such as `typealias FileInputStream = java.io.FileInputStream`".to_owned()
            }
            Some(name) => format!("write `typealias {name} = {class}` instead"),
        },
        _ => format!("remove the line, and write `{class}` in full where you use it"),
    };
    Err(miette!(
        code = "sync::gradle_import",
        help = help,
        "{name}:{line} imports `{class}`, but its text goes at the end of app/build.gradle.kts, where Kotlin takes no imports"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_element_declares_the_namespaces_it_uses() {
        let xml = r#"<?xml version="1.0" encoding="utf-8"?>
<manifest xmlns:android="http://schemas.android.com/apk/res/android" xmlns:tools="http://schemas.android.com/tools">
  <uses-permission android:name="a.B" tools:node="remove"/>
  <uses-permission android:name="a.C" />
  <queries xmlns:tools="http://schemas.android.com/tools"><package android:name="a.D" tools:ignore="x" /></queries>
  <application xmlns:dist="http://schemas.android.com/apk/distribution">
    <!-- Left out. -->
    <service
        android:name=".Sync"
        tools:ignore="x">
      <dist:module />
    </service>
  </application>
</manifest>
"#;
        let overlay = manifest("manifest.xml", xml).unwrap();
        assert_eq!(
            overlay.manifest,
            r#"    <uses-permission xmlns:tools="http://schemas.android.com/tools" android:name="a.B" tools:node="remove"/>
    <uses-permission android:name="a.C" />
    <queries xmlns:tools="http://schemas.android.com/tools"><package android:name="a.D" tools:ignore="x" /></queries>
"#
        );
        let service = overlay.application;
        assert!(service.starts_with("        <service xmlns:") && service.ends_with("</service>\n"), "{service}");
        assert_eq!(service.matches("xmlns:tools=\"http://schemas.android.com/tools\"").count(), 1, "{service}");
        assert_eq!(service.matches("xmlns:dist=").count(), 1, "{service}");
    }

    #[test]
    fn what_cannot_go_in_is_refused_with_its_place() {
        let android = r#"xmlns:android="http://schemas.android.com/apk/res/android""#;
        for (xml, problem) in [
            ("".to_owned(), "is not a valid Android manifest"),
            (format!("<manifest {android}>\n<service>\n</manifest>"), "3:1"),
            ("<manifest>\n<service android:name=\".Sync\" />\n</manifest>".to_owned(), "'android'"),
            (format!("<service {android} />"), "it starts with <service>, not <manifest>"),
            (
                format!("<manifest {android}>\n<application android:largeHeap=\"true\" />\n</manifest>"),
                "manifest.xml:2 sets `android:largeHeap` on <application>",
            ),
        ] {
            let error = manifest("manifest.xml", &xml).unwrap_err();
            assert_eq!(error.code().unwrap().to_string(), "sync::invalid_android_manifest");
            assert!(error.to_string().contains(problem), "{error}");
        }
    }

    #[test]
    fn gradle_imports_are_refused() {
        assert!(refuse_imports("build.gradle.kts", "dependencies {\n    // import nothing\n}\n").is_ok());
        let error = refuse_imports("build.gradle.kts", "\nimport com.acme.Sdk\n").unwrap_err();
        assert_eq!(error.code().unwrap().to_string(), "sync::gradle_import");
        assert!(error.to_string().starts_with("build.gradle.kts:2 imports `com.acme.Sdk`"), "{error}");
        assert!(error.help().unwrap().to_string().contains("write `com.acme.Sdk` in full"));

        // Gradle reads `java.io` in an expression as part of the project's `java` extension.
        let help = |line: &str| refuse_imports("build.gradle.kts", line).unwrap_err().help().unwrap().to_string();
        let alias = "`typealias FileInputStream = java.io.FileInputStream`";
        assert_eq!(help("import java.io.FileInputStream\n"), format!("write {alias} instead"));
        assert!(help("import java.io.*\n").contains(alias));
    }
}
