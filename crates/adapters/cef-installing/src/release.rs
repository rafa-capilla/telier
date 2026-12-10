//! What there is to download.

use serde_json::Value;

/// Which of CEF's builds is this system's.
pub const PLATFORM: &str = if cfg!(windows) { "windows64" } else { "linux64" };

/// The numbers of a version, to tell which is newer.
pub type Version = Vec<u64>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Sum {
    Sha256(String),
    Sha1(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub version: Version,
    /// Its whole name (`158.0.6+g23f1736+chromium-158.0.8127.89`).
    pub build: String,
    /// In bytes, as it is downloaded.
    pub size: u64,
    pub sum: Sum,
}

impl Release {
    pub fn archive(&self) -> String {
        format!("cef_binary_{}_{PLATFORM}_minimal", self.build)
    }

    /// The version of Chromium in it.
    pub fn chromium(&self) -> &str {
        self.build.rsplit_once("chromium-").map_or(&self.build, |(_, version)| version)
    }

    pub fn megabytes(&self) -> u64 {
        self.size / 1_000_000
    }
}

/// The numbers at the start of a build's name.
pub fn version_of(build: &str) -> Option<Version> {
    let numbers = build.split('+').next()?.split('.').map(|number| number.parse().ok());
    numbers.collect::<Option<Version>>().filter(|numbers| numbers.len() == 3)
}

/// The one that the engine is built with: what it is, and its sum, come with
/// telier.
pub fn pinned() -> Release {
    let text = match cfg!(windows) {
        true => include_str!("../pinned-windows64"),
        false => include_str!("../pinned-linux64"),
    };
    let value = |key: &str| {
        let line = text.lines().find_map(|line| line.split_once('=').filter(|(name, _)| *name == key));
        line.map_or(String::new(), |(_, value)| value.to_string())
    };
    let build = value("build");
    Release {
        version: version_of(&build).unwrap_or_default(),
        size: value("size").parse().unwrap_or_default(),
        sum: Sum::Sha256(value("sha256")),
        build,
    }
}

/// The newest stable one of CEF's index, whose sums are only SHA-1.
pub fn newest(index: &str) -> Option<Release> {
    let index: Value = serde_json::from_str(index).ok()?;
    let versions = index[PLATFORM]["versions"].as_array()?;
    versions
        .iter()
        .filter(|version| version["channel"] == "stable")
        .filter_map(release_of)
        .max_by(|one, other| one.version.cmp(&other.version))
}

fn release_of(version: &Value) -> Option<Release> {
    let build = version["cef_version"].as_str().filter(|build| is_name(build))?.to_string();
    let file = version["files"].as_array()?.iter().find(|file| file["type"] == "minimal")?;
    let sum = file["sha1"].as_str().filter(|sum| sum.len() == 40)?.to_string();
    Some(Release { version: version_of(&build)?, size: file["size"].as_u64()?, sum: Sum::Sha1(sum), build })
}

/// It names folders: never another one.
fn is_name(build: &str) -> bool {
    build.chars().all(|character| character.is_ascii_alphanumeric() || matches!(character, '.' | '+' | '-'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_one_that_comes_with_telier() {
        let pinned = pinned();
        assert_eq!(pinned.version.len(), 3);
        assert!(pinned.size > 100_000_000 && pinned.build.contains("chromium-"));
        assert!(matches!(&pinned.sum, Sum::Sha256(sum) if sum.len() == 64));
        assert!(!pinned.chromium().contains('+'));
    }

    #[test]
    fn the_newest_of_the_index() {
        let version = |build: &str, channel: &str| {
            format!(
                r#"{{"cef_version":"{build}","channel":"{channel}","files":[{{"type":"minimal","size":5,"sha1":"{}"}}]}}"#,
                "a".repeat(40)
            )
        };
        let versions = [
            version("99.0.1+g1+chromium-99.0.1.2", "stable"),
            version("158.0.10+g2+chromium-158.0.1.3", "stable"),
            version("158.0.9+g3+chromium-158.0.1.1", "stable"),
            version("159.0.1+g4+chromium-159.0.1.1", "beta"),
            version("200.0.1/../x", "stable"),
        ];
        let index = format!(r#"{{"{PLATFORM}":{{"versions":[{}]}}}}"#, versions.join(","));
        let newest = newest(&index).unwrap();
        assert_eq!((newest.version.as_slice(), newest.chromium()), (&[158, 0, 10][..], "158.0.1.3"));
        assert_eq!(super::newest("{}"), None);
        assert_eq!(super::newest("nothing"), None);
    }

    #[test]
    fn versions() {
        assert_eq!(version_of("158.0.6+g2"), Some(vec![158, 0, 6]));
        assert_eq!([version_of("158.0"), version_of("a.b.c"), version_of("")], [None, None, None]);
    }
}
