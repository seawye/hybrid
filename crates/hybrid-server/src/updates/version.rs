//! Release tags (`v0.1.0-beta.14+mc26.3`): their version, their Minecraft version and which
//! release is newer than the running one.

use std::cmp::Ordering;

/// A semantic version without build metadata; ordered like `SemVer` (a pre-release comes before
/// its release, numeric identifiers compare as numbers and before text ones).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Version {
    core: [u64; 3],
    pre: Vec<Ident>,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Ident {
    Number(u64),
    Text(String),
}

impl Version {
    /// `0.1.0-beta.14`; `None` for anything else.
    pub(crate) fn parse(text: &str) -> Option<Version> {
        let (core, pre) = match text.split_once('-') {
            Some((core, pre)) => (core, Some(pre)),
            None => (text, None),
        };
        let mut parts = core.split('.').map(|p| p.parse::<u64>().ok());
        let core = [parts.next()??, parts.next()??, parts.next()??];
        if parts.next().is_some() {
            return None;
        }
        let pre = match pre {
            None => Vec::new(),
            Some(pre) => pre
                .split('.')
                .map(|id| match id.parse::<u64>() {
                    Ok(n) => Some(Ident::Number(n)),
                    Err(_) if !id.is_empty() => Some(Ident::Text(id.to_owned())),
                    Err(_) => None,
                })
                .collect::<Option<_>>()?,
        };
        Some(Version { core, pre })
    }
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> Ordering {
        self.core
            .cmp(&other.core)
            .then_with(|| match (self.pre.is_empty(), other.pre.is_empty()) {
                (true, true) => Ordering::Equal,
                (true, false) => Ordering::Greater,
                (false, true) => Ordering::Less,
                (false, false) => self.pre.cmp(&other.pre),
            })
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// A Minecraft release version (`26.3`, `26.3.1`), compared part by part.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Minecraft(Vec<u32>);

impl Minecraft {
    pub(crate) fn parse(text: &str) -> Option<Minecraft> {
        let mut parts: Vec<u32> = text
            .split('.')
            .map(|p| p.parse().ok())
            .collect::<Option<_>>()?;
        // 26.3 and 26.3.0 are the same version.
        while parts.len() > 2 && parts.last() == Some(&0) {
            parts.pop();
        }
        Some(Minecraft(parts))
    }
}

/// One published release.
#[derive(Debug, Clone)]
pub(crate) struct Release {
    /// `0.1.0-beta.14`, as in the tag.
    pub(crate) version_text: String,
    pub(crate) version: Version,
    /// `26.3`, as in the tag.
    pub(crate) minecraft_text: String,
    pub(crate) minecraft: Minecraft,
    /// The release's page.
    pub(crate) url: String,
    /// Its files: name and download URL.
    pub(crate) assets: Vec<(String, String)>,
}

impl Release {
    /// A release from its tag `v<version>+mc<minecraft>`; `None` for other tags.
    pub(crate) fn from_tag(tag: &str, url: String, assets: Vec<(String, String)>) -> Option<Self> {
        let (version_text, minecraft_text) = tag.strip_prefix('v')?.split_once("+mc")?;
        Some(Release {
            version: Version::parse(version_text)?,
            version_text: version_text.to_owned(),
            minecraft: Minecraft::parse(minecraft_text)?,
            minecraft_text: minecraft_text.to_owned(),
            url,
            assets,
        })
    }

    /// The download URL of the file `name`.
    pub(crate) fn asset(&self, name: &str) -> Option<&str> {
        self.assets
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, url)| url.as_str())
    }
}

/// The releases worth telling about: the newest one newer than `running` for the same
/// Minecraft version, and the newest one newer than both for a newer Minecraft version.
pub(crate) fn newer<'a>(
    releases: &'a [Release],
    running: &Version,
    minecraft: &Minecraft,
) -> (Option<&'a Release>, Option<&'a Release>) {
    let newest = |same: bool, floor: &Version| {
        releases
            .iter()
            .filter(|r| r.version > *floor)
            .filter(|r| {
                if same {
                    r.minecraft == *minecraft
                } else {
                    r.minecraft > *minecraft
                }
            })
            .max_by(|a, b| a.version.cmp(&b.version))
    };
    let same = newest(true, running);
    let floor = same.map_or(running, |r| &r.version);
    (same, newest(false, floor))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(text: &str) -> Version {
        Version::parse(text).unwrap_or_else(|| panic!("{text}"))
    }

    fn release(tag: &str) -> Release {
        Release::from_tag(tag, String::new(), Vec::new()).unwrap_or_else(|| panic!("{tag}"))
    }

    #[test]
    fn versions_order_like_semver() {
        let ordered = [
            "0.1.0-alpha",
            "0.1.0-alpha.1",
            "0.1.0-beta",
            "0.1.0-beta.2",
            "0.1.0-beta.9",
            "0.1.0-beta.10",
            "0.1.0-beta.14",
            "0.1.0-beta.14.1",
            "0.1.0-rc.1",
            "0.1.0",
            "0.1.1",
            "0.2.0",
            "1.0.0-beta.1",
            "1.0.0",
            "10.0.0",
        ];
        for pair in ordered.windows(2) {
            assert!(v(pair[0]) < v(pair[1]), "{} < {}", pair[0], pair[1]);
        }
        assert_eq!(v("0.1.0-beta.14"), v("0.1.0-beta.14"));
        for bad in [
            "",
            "1",
            "1.2",
            "1.2.3.4",
            "1.2.x",
            "1.2.3-",
            "1.2.3-beta..1",
        ] {
            assert!(Version::parse(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn tags_name_version_and_minecraft() {
        let r = release("v0.1.0-beta.14+mc26.3");
        assert_eq!(r.version, v("0.1.0-beta.14"));
        assert_eq!(r.version_text, "0.1.0-beta.14");
        assert_eq!(r.minecraft_text, "26.3");
        assert!(Minecraft::parse("26.3") < Minecraft::parse("26.3.1"));
        assert!(Minecraft::parse("26.3.1") < Minecraft::parse("26.10"));
        assert_eq!(Minecraft::parse("26.3.0"), Minecraft::parse("26.3"));
        for bad in [
            "0.1.0+mc26.3",
            "v0.1.0",
            "v0.1.0+26.3",
            "v0.1.0+mc26.x",
            "nightly",
        ] {
            assert!(
                Release::from_tag(bad, String::new(), Vec::new()).is_none(),
                "{bad}"
            );
        }
    }

    fn tags<'a>(
        (same, other): (Option<&'a Release>, Option<&'a Release>),
    ) -> (Option<&'a str>, Option<&'a str>) {
        (
            same.map(|r| r.version_text.as_str()),
            other.map(|r| r.version_text.as_str()),
        )
    }

    #[test]
    fn newer_prefers_the_same_minecraft_version() {
        let releases = [
            "v0.1.0-beta.13+mc26.3",
            "v0.1.0-beta.14+mc26.3",
            "v0.1.0-beta.15+mc26.3",
            "v0.1.0-beta.16+mc26.4",
            "v0.1.0-beta.17+mc26.2",
        ]
        .map(release);
        let mc = |t| Minecraft::parse(t).unwrap_or_else(|| panic!("{t}"));
        let running = v("0.1.0-beta.14");
        assert_eq!(
            tags(newer(&releases, &running, &mc("26.3"))),
            (Some("0.1.0-beta.15"), Some("0.1.0-beta.16"))
        );
        // Up to date for 26.4; an older Minecraft version is never suggested.
        let running = v("0.1.0-beta.16");
        assert_eq!(tags(newer(&releases, &running, &mc("26.4"))), (None, None));
        // A newer Minecraft version only when it is newer than the same-version update.
        let running = v("0.1.0-beta.16");
        assert_eq!(
            tags(newer(&releases, &running, &mc("26.2"))),
            (Some("0.1.0-beta.17"), None)
        );
        let running = v("0.1.0-beta.15");
        assert_eq!(
            tags(newer(&releases, &running, &mc("26.3"))),
            (None, Some("0.1.0-beta.16"))
        );
        // A development build newer than every release.
        let running = v("0.2.0");
        assert_eq!(tags(newer(&releases, &running, &mc("26.3"))), (None, None));
    }
}
