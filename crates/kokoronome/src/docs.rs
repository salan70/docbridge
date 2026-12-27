const GUIDES: &[(&str, &str, &str)] = &[
    (
        "getting-started",
        "Start using Kokoronome",
        include_str!("../guides/getting-started.md"),
    ),
    (
        "configuration",
        "Configure managed files",
        include_str!("../guides/configuration.md"),
    ),
    (
        "linking",
        "Link sections to code",
        include_str!("../guides/linking.md"),
    ),
    (
        "commands",
        "Command reference",
        include_str!("../guides/commands.md"),
    ),
    (
        "automation",
        "Automate structural checks",
        include_str!("../guides/automation.md"),
    ),
    (
        "deinit",
        "Remove project assets",
        include_str!("../guides/deinit.md"),
    ),
];

pub fn list() -> String {
    use std::fmt::Write;
    GUIDES
        .iter()
        .fold(String::new(), |mut out, (name, description, _)| {
            let _ = writeln!(out, "{name}: {description}");
            out
        })
}

pub fn show(name: &str) -> Option<&'static str> {
    GUIDES
        .iter()
        .find(|(id, _, _)| *id == name)
        .map(|(_, _, content)| *content)
}

pub fn overview() -> String {
    format!(
        "Start with kokoronome init, then kokoronome validate.\n\nGuides:\n{}",
        list()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guides_are_embedded_and_listed() {
        for name in [
            "getting-started",
            "configuration",
            "linking",
            "commands",
            "automation",
            "deinit",
        ] {
            assert!(!show(name).unwrap().trim().is_empty(), "{name}");
            assert!(list().contains(name), "{name}");
            assert!(overview().contains(name), "{name}");
        }
        assert!(show("unknown").is_none());
        assert!(overview().contains("init"));
    }
}
