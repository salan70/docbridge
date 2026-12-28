use serde::Deserialize;
use std::path::Path;

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub include: Include,
    #[serde(default)]
    pub exclude: Exclude,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Include {
    pub code: Code,
    pub docs: Vec<PathPattern>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Code {
    pub paths: Vec<PathPattern>,
    pub extensions: Vec<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Exclude {
    #[serde(default)]
    pub code: Vec<PathPattern>,
}

impl Config {
    pub fn load(root: &Path) -> Result<Self, String> {
        const FILE: &str = "kokoronome.config.json";
        let text = String::from_utf8(crate::paths::read(root, FILE)?)
            .map_err(|e| format!("{FILE}: {e}"))?;
        Self::parse(&text)
    }

    pub(crate) fn parse(text: &str) -> Result<Self, String> {
        let config: Self =
            serde_json::from_str(text).map_err(|e| format!("invalid configuration: {e}"))?;
        for ext in &config.include.code.extensions {
            if !ext.starts_with('.')
                || ext.len() < 2
                || ext
                    .chars()
                    .any(|c| matches!(c, '/' | '\\' | '*' | '?' | '[' | ']' | '#' | '\0' | ':'))
            {
                return Err(format!("invalid extension: {ext}"));
            }
        }
        Ok(config)
    }
}

/// Checks a root-relative path that names one file or directory.
pub fn validate_path(path: &str) -> Result<(), String> {
    if has_managed_shape(path) && !path.contains('*') {
        Ok(())
    } else {
        Err(invalid_path(path))
    }
}

/// A validated pattern: `.` for the root, or a path in which `*` matches within
/// one segment and a `**` segment matches any number of them.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(try_from = "String")]
pub struct PathPattern(String);

impl TryFrom<String> for PathPattern {
    type Error = String;

    fn try_from(pattern: String) -> Result<Self, String> {
        let supported = |segment: &str| {
            !segment.contains(['?', '[', ']', '{', '}'])
                && (segment == "**" || !segment.contains("**"))
        };
        if pattern == "." || (has_managed_shape(&pattern) && pattern.split('/').all(supported)) {
            Ok(Self(pattern))
        } else {
            Err(invalid_path(&pattern))
        }
    }
}

impl PathPattern {
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Whether the pattern itself matches `path`. `.` matches every path.
    pub fn matches(&self, path: &str) -> bool {
        self.0 == "." || glob_matches(&self.0, path)
    }

    /// Whether the pattern names `path` or a directory above it.
    pub(crate) fn covers(&self, path: &str) -> bool {
        if !self.0.contains('*') {
            return self.matches(path) || crate::paths::under(path, &self.0);
        }
        self.matches(path)
            || path
                .match_indices('/')
                .any(|(i, _)| glob_matches(&self.0, &path[..i]))
    }

    /// Whether the pattern may cover something at or below `directory`.
    pub(crate) fn may_contain(&self, directory: &str) -> bool {
        self.covers(directory)
            || self
                .0
                .match_indices('/')
                .any(|(end, _)| glob_matches(&self.0[..end], directory))
    }
}

fn invalid_path(path: &str) -> String {
    format!("invalid managed path: {path:?}")
}

/// The rules that paths and patterns share.
fn has_managed_shape(path: &str) -> bool {
    let forbidden = path.contains(['\\', '#', '\0', '\n', '\r'])
        || (cfg!(windows) && path.contains(':'))
        || has_drive_prefix(path);
    !forbidden
        && path
            .split('/')
            .all(|segment| !matches!(segment, "" | "." | ".." | ".git"))
}

/// Windows drive prefixes (`C:/x`, `C:foo`) are rejected on every platform.
fn has_drive_prefix(path: &str) -> bool {
    let b = path.as_bytes();
    b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':'
}

fn glob_matches(pattern: &str, path: &str) -> bool {
    fn segment(pattern: &str, value: &str) -> bool {
        let p = pattern.as_bytes();
        let v = value.as_bytes();
        let (mut i, mut j, mut star, mut retry) = (0, 0, None, 0);
        while j < v.len() {
            if i < p.len() && p[i] != b'*' && p[i] == v[j] {
                i += 1;
                j += 1;
            } else if i < p.len() && p[i] == b'*' {
                star = Some(i);
                i += 1;
                retry = j;
            } else if let Some(s) = star {
                retry += 1;
                j = retry;
                i = s + 1;
            } else {
                return false;
            }
        }
        while i < p.len() && p[i] == b'*' {
            i += 1;
        }
        i == p.len()
    }
    let (mut patterns, mut parts) = (pattern.split('/'), path.split('/'));
    // Where to resume after the last `**`. Letting only that one absorb another
    // segment is enough, which avoids exponential backtracking.
    let mut retry = None;
    loop {
        let (mut next_patterns, mut next_parts) = (patterns.clone(), parts.clone());
        match (next_patterns.next(), next_parts.next()) {
            (Some("**"), _) => {
                patterns = next_patterns;
                retry = Some((patterns.clone(), parts.clone()));
            }
            (Some(p), Some(v)) if segment(p, v) => (patterns, parts) = (next_patterns, next_parts),
            (None, None) => return true,
            _ => {
                let Some((after, absorbed)) = &mut retry else {
                    return false;
                };
                if absorbed.next().is_none() {
                    return false;
                }
                (patterns, parts) = (after.clone(), absorbed.clone());
            }
        }
    }
}
