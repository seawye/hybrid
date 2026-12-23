//! Release tags (`v0.1.0-beta.14+mc26.3`) and development builds (`dev-20261221-1204`, with a
//! line `Version: 0.1.0-beta.37+mc26.4` in their notes): their version, their Minecraft version
//! and which one is newer than the running program.

use std::cmp::Ordering;

use hybrid_config::UpdateChannel;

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
    /// The tag of a development build (`dev-YYYYMMDD-HHMM`); `None` for a release.
    pub(crate) dev: Option<String>,
    /// When it was published (`2026-12-21T00:20:35Z`: UTC, compares as text); empty if unknown.
    pub(crate) published: String,
}

/// The running program: its version and, for a development build, its tag.
#[derive(Debug, Clone)]
pub(crate) struct Running<'a> {
    pub(crate) version: Version,
    pub(crate) dev: Option<&'a str>,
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
            dev: None,
            published: String::new(),
        })
    }

    /// A development build from its tag `dev-YYYYMMDD-HHMM` and its notes, which name its
    /// version in a line `Version: <version>+mc<minecraft>`; `None` for other tags and for
    /// notes without that line.
    pub(crate) fn from_dev(
        tag: &str,
        notes: &str,
        url: String,
        assets: Vec<(String, String)>,
    ) -> Option<Self> {
        if !dev_tag(tag) {
            return None;
        }
        let version = notes
            .lines()
            .find_map(|line| line.trim().strip_prefix("Version: "))?;
        let mut release = Self::from_tag(&format!("v{}", version.trim()), url, assets)?;
        release.dev = Some(tag.to_owned());
        Some(release)
    }

    /// The most stable channel that offers it.
    pub(crate) fn channel(&self) -> UpdateChannel {
        if self.dev.is_some() {
            UpdateChannel::Dev
        } else if self.version.pre.is_empty() {
            UpdateChannel::Release
        } else {
            UpdateChannel::Beta
        }
    }

    /// How the answers name it: `0.1.0-beta.15`, or `development build dev-20261221-1204
    /// (0.1.0-beta.37)`.
    pub(crate) fn name(&self) -> String {
        match &self.dev {
            Some(tag) => format!("development build {tag} ({})", self.version_text),
            None => self.version_text.clone(),
        }
    }

    /// The download URL of the file `name`.
    pub(crate) fn asset(&self, name: &str) -> Option<&str> {
        self.assets
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, url)| url.as_str())
    }
}

/// `dev-YYYYMMDD-HHMM`.
pub(crate) fn dev_tag(tag: &str) -> bool {
    tag.strip_prefix("dev-").is_some_and(|slot| {
        slot.len() == 13
            && slot.bytes().enumerate().all(|(i, b)| match i {
                8 => b == b'-',
                _ => b.is_ascii_digit(),
            })
    })
}

/// The builds of `channel` worth telling about: the newest one newer than `running` for the same
/// Minecraft version (by version; with development builds the newest by publication, a release
/// before a development build of the same time), and the newest release newer than both for a
/// newer Minecraft version.
pub(crate) fn newer<'a>(
    releases: &'a [Release],
    running: &Running<'_>,
    minecraft: &Minecraft,
    channel: UpdateChannel,
) -> (Option<&'a Release>, Option<&'a Release>) {
    let time = running_time(releases, running);
    let same = releases
        .iter()
        .filter(|r| r.channel() <= channel)
        .filter(|r| r.minecraft == *minecraft && newer_than(r, running, time.as_deref()))
        .max_by(|a, b| match channel {
            UpdateChannel::Release | UpdateChannel::Beta => a.version.cmp(&b.version),
            UpdateChannel::Dev => a
                .published
                .cmp(&b.published)
                .then_with(|| b.dev.is_some().cmp(&a.dev.is_some()))
                .then_with(|| a.version.cmp(&b.version)),
        });
    let floor = same.map_or(&running.version, |r| &r.version);
    let other = releases
        .iter()
        .filter(|r| r.dev.is_none() && r.channel() <= channel)
        .filter(|r| r.version > *floor && r.minecraft > *minecraft)
        .max_by(|a, b| a.version.cmp(&b.version));
    (same, other)
}

/// Whether `r` is newer than the running program, published at `time` (if known). Two
/// development builds compare by their tags (their build times), two releases by their
/// versions. A release and a development build come from different branches whose versions
/// are set apart: the later publication decides (by version while the running program's is
/// unknown).
fn newer_than(r: &Release, running: &Running<'_>, time: Option<&str>) -> bool {
    match (r.dev.as_deref(), running.dev) {
        (Some(tag), Some(own)) => tag > own,
        (None, None) => r.version > running.version,
        _ => match time {
            Some(time) => !r.published.is_empty() && r.published.as_str() > time,
            None => r.version > running.version,
        },
    }
}

/// When the running program was published: the entry of its development build or release in
/// the list. A development build no longer listed (only the newest are kept) counts from its
/// tag (Berlin time read as UTC: up to two hours late, so a release must be that much newer).
fn running_time(releases: &[Release], running: &Running<'_>) -> Option<String> {
    let listed = releases
        .iter()
        .find(|r| match running.dev {
            Some(own) => r.dev.as_deref() == Some(own),
            None => r.dev.is_none() && r.version == running.version,
        })
        .map(|r| r.published.clone())
        .filter(|published| !published.is_empty());
    listed.or_else(|| {
        let slot = running.dev?.strip_prefix("dev-")?;
        let (d, t) = (slot.get(..8)?, slot.get(9..13)?);
        Some(format!(
            "{}-{}-{}T{}:{}:00Z",
            d.get(..4)?,
            d.get(4..6)?,
            d.get(6..)?,
            t.get(..2)?,
            t.get(2..)?
        ))
    })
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

    /// `newer` for a running release `version` on the beta channel.
    fn beta<'a>(
        releases: &'a [Release],
        version: &str,
        minecraft: &Minecraft,
    ) -> (Option<&'a Release>, Option<&'a Release>) {
        let running = Running {
            version: v(version),
            dev: None,
        };
        newer(releases, &running, minecraft, UpdateChannel::Beta)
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
        assert_eq!(
            tags(beta(&releases, "0.1.0-beta.14", &mc("26.3"))),
            (Some("0.1.0-beta.15"), Some("0.1.0-beta.16"))
        );
        // Up to date for 26.4; an older Minecraft version is never suggested.
        assert_eq!(
            tags(beta(&releases, "0.1.0-beta.16", &mc("26.4"))),
            (None, None)
        );
        // A newer Minecraft version only when it is newer than the same-version update.
        assert_eq!(
            tags(beta(&releases, "0.1.0-beta.16", &mc("26.2"))),
            (Some("0.1.0-beta.17"), None)
        );
        assert_eq!(
            tags(beta(&releases, "0.1.0-beta.15", &mc("26.3"))),
            (None, Some("0.1.0-beta.16"))
        );
        // A development build newer than every release.
        assert_eq!(tags(beta(&releases, "0.2.0", &mc("26.3"))), (None, None));
    }

    /// A release (`v…`) or development build (`dev-… <version>+mc<minecraft>`) published at
    /// `published`.
    fn at(tag: &str, published: &str) -> Release {
        let mut r = if let Some((tag, version)) = tag.split_once(' ') {
            Release::from_dev(
                tag,
                &format!("Version: {version}"),
                String::new(),
                Vec::new(),
            )
        } else {
            Release::from_tag(tag, String::new(), Vec::new())
        }
        .unwrap_or_else(|| panic!("{tag}"));
        r.published = published.to_owned();
        r
    }

    #[test]
    fn dev_tags_are_development_builds_only() {
        for tag in ["dev-20261221-0051", "dev-20261221-1204"] {
            assert!(dev_tag(tag), "{tag}");
            // The release parser never takes one for a release.
            assert!(Release::from_tag(tag, String::new(), Vec::new()).is_none());
        }
        for bad in [
            "dev-2026122-0051",
            "dev-20261221-005",
            "dev-20261221_0051",
            "dev-latest",
        ] {
            assert!(!dev_tag(bad), "{bad}");
        }
        let notes = "Server: 35e905c\nLayer: f2b68f1\nVersion: 0.1.0-beta.35+mc26.4.1\n";
        let dev = Release::from_dev("dev-20261221-0051", notes, String::new(), Vec::new());
        let dev = dev.unwrap_or_else(|| panic!("no development build"));
        assert_eq!(dev.version_text, "0.1.0-beta.35");
        assert_eq!(dev.minecraft_text, "26.4.1");
        assert_eq!(dev.channel(), UpdateChannel::Dev);
        assert_eq!(
            dev.name(),
            "development build dev-20261221-0051 (0.1.0-beta.35)"
        );
        // Notes without the version line (dev builds before it): passed over.
        let old = Release::from_dev(
            "dev-20261220-1200",
            "Server: 1\n",
            String::new(),
            Vec::new(),
        );
        assert!(old.is_none());
        assert_eq!(release("v0.1.0+mc26.3").channel(), UpdateChannel::Release);
        assert_eq!(release("v0.1.0-rc.1+mc26.3").channel(), UpdateChannel::Beta);
    }

    #[test]
    fn channels_take_the_more_stable_ones_too() {
        let mc = Minecraft::parse("26.4").unwrap_or_else(|| panic!("26.4"));
        let releases = [
            at("v0.1.0-beta.37+mc26.4", "2026-12-20T10:00:00Z"),
            at("v0.0.9+mc26.4", "2026-12-18T10:00:00Z"),
            at(
                "dev-20261221-1204 0.1.0-beta.36+mc26.4",
                "2026-12-21T11:30:00Z",
            ),
            at(
                "dev-20261221-0051 0.1.0-beta.36+mc26.4",
                "2026-12-21T00:20:00Z",
            ),
            at(
                "dev-20261222-0000 0.1.0-beta.36+mc26.5",
                "2026-12-22T00:00:00Z",
            ),
        ];
        let release = Running {
            version: v("0.0.8"),
            dev: None,
        };
        let pick = |running: &Running<'_>, channel| tags(newer(&releases, running, &mc, channel)).0;
        assert_eq!(pick(&release, UpdateChannel::Release), Some("0.0.9"));
        assert_eq!(pick(&release, UpdateChannel::Beta), Some("0.1.0-beta.37"));
        // The newest development build of this Minecraft version, by publication.
        let dev = newer(&releases, &release, &mc, UpdateChannel::Dev).0;
        assert_eq!(
            dev.and_then(|r| r.dev.as_deref()),
            Some("dev-20261221-1204")
        );
        // A development build goes to a later one; to a release only once one is published
        // after it.
        let running = Running {
            version: v("0.1.0-beta.36"),
            dev: Some("dev-20261221-0051"),
        };
        let dev = newer(&releases, &running, &mc, UpdateChannel::Dev).0;
        assert_eq!(
            dev.and_then(|r| r.dev.as_deref()),
            Some("dev-20261221-1204")
        );
        assert_eq!(pick(&running, UpdateChannel::Beta), None);
        let mut later = releases.to_vec();
        later.push(at("v0.1.0-beta.38+mc26.4", "2026-12-21T18:00:00Z"));
        let newest = newer(&later, &running, &mc, UpdateChannel::Dev).0;
        assert_eq!(newest.map(Release::name), Some("0.1.0-beta.38".to_owned()));
        // The newest development build runs: nothing newer.
        let running = Running {
            version: v("0.1.0-beta.36"),
            dev: Some("dev-20261221-1204"),
        };
        assert!(
            newer(&releases, &running, &mc, UpdateChannel::Dev)
                .0
                .is_none()
        );
        // A development build no longer listed counts from its tag.
        let running = Running {
            version: v("0.1.0-beta.36"),
            dev: Some("dev-20261219-1200"),
        };
        assert_eq!(pick(&running, UpdateChannel::Beta), Some("0.1.0-beta.37"));
    }
}
