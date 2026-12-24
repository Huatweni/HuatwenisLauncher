//! Huatweni's own update feed: one small JSON file listing the newest stable and TEST build.
//!
//! The feed location is `[ui] update_feed` in lmb.toml: `github:OWNER/REPO` (public GitHub
//! Releases, see the section below), an `https://` URL or a local / network path (for example
//! a shared or synced folder). Empty means no update checks. Nothing is
//! hard-coded and no secrets are stored; the owner decides where the feed lives.
//!
//! ```json
//! {
//!   "stable": { "version": "1.6.3", "url": "huatweni-1.6.3.zip", "sha256": "<64 hex>", "notes": "..." },
//!   "test":   { "version": "1.6.5-TEST6", "url": "huatweni-1.6.5-TEST6.zip", "sha256": "<64 hex>" }
//! }
//! ```
//! A relative `url` is resolved next to the feed. Every entry must carry a SHA-256; packages are
//! installed through `updater::apply_staged_update`, which verifies the hash, stages the files,
//! keeps `data/`, `lmb.toml`, `settings-backup/`, logs and cache, and rolls back on failure.

use super::*;
use crate::updater::{HttpClient, ReleaseInfo, UpdateStatus};
use std::cmp::Ordering;

/// Which builds the user wants offered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Channel {
    Stable,
    Test,
}

impl Channel {
    pub fn from_test_builds(test_builds: bool) -> Self {
        if test_builds { Channel::Test } else { Channel::Stable }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FeedEntry {
    pub version: String,
    pub url: String,
    pub sha256: String,
    pub notes: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Feed {
    pub stable: Option<FeedEntry>,
    pub test: Option<FeedEntry>,
}

const FEED_MAX: usize = 1 << 20;
const PACKAGE_MAX: usize = 1 << 30;

fn is_web(s: &str) -> bool {
    let l = s.trim().to_ascii_lowercase();
    l.starts_with("https://") || l.starts_with("http://")
}

fn parse_entry(v: Option<&serde_json::Value>, name: &str) -> Result<Option<FeedEntry>> {
    let Some(v) = v.filter(|v| !v.is_null()) else {
        return Ok(None);
    };
    let field = |k: &str| v.get(k).and_then(|s| s.as_str()).unwrap_or("").trim().to_string();
    let version = field("version");
    ensure!(
        parse_version(&version).is_some(),
        "Update feed '{name}': bad version '{version}'"
    );
    let url = field("url");
    ensure!(!url.is_empty(), "Update feed '{name}': missing url");
    let sha256 = field("sha256").to_ascii_lowercase();
    let sha256 = sha256.strip_prefix("sha256:").unwrap_or(&sha256).to_string();
    ensure!(
        larp_settings::hash(&sha256),
        "Update feed '{name}': missing or bad sha256"
    );
    Ok(Some(FeedEntry {
        version,
        url,
        sha256,
        notes: field("notes"),
    }))
}

pub fn parse_feed(bytes: &[u8]) -> Result<Feed> {
    let v: serde_json::Value = serde_json::from_slice(bytes).context("Update feed is not valid JSON")?;
    Ok(Feed {
        stable: parse_entry(v.get("stable"), "stable")?,
        test: parse_entry(v.get("test"), "test")?,
    })
}

/// A version split into its numeric core and an optional pre-release tag. Pre-release tags
/// compare by text, then by their trailing number, so TEST10 is newer than TEST9.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BuildVersion {
    core: (u64, u64, u64),
    pre: Option<(String, u64)>,
}

pub fn parse_version(s: &str) -> Option<BuildVersion> {
    let v = larp_settings::legacy::parse_engine_version(s)?;
    let pre = if v.pre.is_empty() {
        None
    } else {
        let p = v.pre.as_str().to_ascii_uppercase();
        let digits = p.len() - p.trim_end_matches(|c: char| c.is_ascii_digit()).len();
        let (text, num) = p.split_at(p.len() - digits);
        Some((text.to_string(), num.parse().unwrap_or(0)))
    };
    Some(BuildVersion {
        core: (v.major, v.minor, v.patch),
        pre,
    })
}

impl PartialOrd for BuildVersion {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for BuildVersion {
    fn cmp(&self, other: &Self) -> Ordering {
        self.core.cmp(&other.core).then_with(|| match (&self.pre, &other.pre) {
            (None, None) => Ordering::Equal,
            // A finished release is newer than any TEST of the same number.
            (None, Some(_)) => Ordering::Greater,
            (Some(_), None) => Ordering::Less,
            (Some(a), Some(b)) => a.cmp(b),
        })
    }
}

/// Pick the entry to offer: the stable channel only sees stable builds; the TEST channel sees
/// whichever of stable and TEST is newest. Returns None when nothing is newer than `current`.
pub fn choose<'a>(feed: &'a Feed, channel: Channel, current: &str) -> Option<&'a FeedEntry> {
    let cur = parse_version(current)?;
    let newer = |e: &&'a FeedEntry| parse_version(&e.version).is_some_and(|v| v > cur);
    let stable = feed.stable.as_ref().filter(newer);
    let test = match channel {
        Channel::Test => feed.test.as_ref().filter(newer),
        Channel::Stable => None,
    };
    match (stable, test) {
        (Some(s), Some(t)) => {
            if parse_version(&t.version) > parse_version(&s.version) {
                Some(t)
            } else {
                Some(s)
            }
        }
        (s, t) => s.or(t),
    }
}

/// Resolve a package url next to the feed when it is relative.
pub fn resolve(feed_src: &str, url: &str) -> String {
    let url = url.trim();
    if is_web(url) || Path::new(url).is_absolute() {
        return url.to_string();
    }
    let src = feed_src.trim();
    if is_web(src) {
        match src.rfind('/') {
            Some(i) => format!("{}/{}", &src[..i], url.trim_start_matches('/')),
            None => url.to_string(),
        }
    } else {
        Path::new(src)
            .parent()
            .unwrap_or(Path::new(""))
            .join(url)
            .to_string_lossy()
            .into_owned()
    }
}

/// Read a feed or package from a web address or a file path.
pub fn fetch(src: &str, max: usize, http: &dyn HttpClient) -> Result<Vec<u8>> {
    let src = src.trim();
    if is_web(src) {
        return http.get_bytes(src, max);
    }
    let path = Path::new(src);
    let len = fs::metadata(path)
        .with_context(|| format!("Update source not found: {src}"))?
        .len();
    ensure!(len as usize <= max, "Update file too large: {src}");
    Ok(fs::read(path)?)
}

pub fn fetch_package(url: &str, http: &dyn HttpClient) -> Result<Vec<u8>> {
    fetch(url, PACKAGE_MAX, http)
}

// ---------------------------------------------------------------------------------------------
// GitHub Releases source: `[ui] update_feed = "github:OWNER/REPO"` (or a github.com repo URL).
//
// A normal release is stable; a prerelease is a TEST build. Drafts are ignored. Each release
// needs a setup executable or legacy update ZIP and a SHA-256, taken from the asset's
// `digest` field when GitHub provides it, otherwise from a `SHA256SUMS` asset
// (`<hex>  <file name>` lines). Releases without both are skipped, never installed. The
// repository must be public: the launcher sends no token and stores none.
// ---------------------------------------------------------------------------------------------

pub const ASSET_PREFIX: &str = "huatweni-launcher-";
pub const SUMS_NAME: &str = "SHA256SUMS";
const GITHUB_API: &str = "https://api.github.com";
const SUMS_MAX: usize = 64 << 10;

/// `github:owner/repo`, `owner/repo` after `github:`, or `https://github.com/owner/repo[/...]`.
pub fn github_repo(src: &str) -> Option<(String, String)> {
    let s = src.trim();
    let rest = if s.get(..7).is_some_and(|p| p.eq_ignore_ascii_case("github:")) {
        &s[7..]
    } else {
        let l = s.to_ascii_lowercase();
        let p = ["https://github.com/", "http://github.com/", "https://www.github.com/"]
            .into_iter()
            .find(|p| l.starts_with(p))?;
        &s[p.len()..]
    };
    let mut parts = rest.trim().trim_matches('/').split('/');
    let owner = parts.next()?.trim();
    let repo = parts.next()?.trim();
    let repo = repo.strip_suffix(".git").unwrap_or(repo);
    let ok = |x: &str| {
        !x.is_empty()
            && x.len() <= 100
            && x != "."
            && x != ".."
            && x.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    };
    (ok(owner) && ok(repo)).then(|| (owner.to_string(), repo.to_string()))
}

pub fn github_api_url(owner: &str, repo: &str) -> String {
    format!("{GITHUB_API}/repos/{owner}/{repo}/releases?per_page=30")
}

/// Find `name` in a SHA256SUMS file. Accepts `hex  name`, `hex *name` and paths ending in name.
pub fn parse_sums(text: &str, name: &str) -> Option<String> {
    text.lines().find_map(|line| {
        let mut it = line.trim().splitn(2, char::is_whitespace);
        let hex = it.next()?.trim().to_ascii_lowercase();
        let file = it.next()?.trim().trim_start_matches('*');
        let base = file.rsplit(['/', '\\']).next().unwrap_or(file);
        (base.eq_ignore_ascii_case(name) && larp_settings::hash(&hex)).then_some(hex)
    })
}

struct GhRelease {
    version: String,
    prerelease: bool,
    notes: String,
    zip_name: String,
    zip_url: String,
    digest: Option<String>,
    sums_url: Option<String>,
}

pub fn is_setup(url: &str, version: &str) -> bool {
    url.starts_with("https://github.com/")
        && url.ends_with(&format!("/Huatweni-Launcher-Setup-{version}.exe"))
}

fn gh_releases(bytes: &[u8]) -> Result<Vec<GhRelease>> {
    let v: serde_json::Value =
        serde_json::from_slice(bytes).context("GitHub releases answer is not valid JSON")?;
    let list = v.as_array().context("GitHub releases answer is not a list")?;
    let s = |r: &serde_json::Value, k: &str| r.get(k).and_then(|x| x.as_str()).unwrap_or("").trim().to_string();
    let mut out = Vec::new();
    for r in list {
        if r.get("draft").and_then(|x| x.as_bool()).unwrap_or(false) {
            continue;
        }
        let tag = s(r, "tag_name");
        let version = tag.strip_prefix(['v', 'V']).unwrap_or(&tag).to_string();
        if parse_version(&version).is_none() {
            continue;
        }
        let assets = r.get("assets").and_then(|a| a.as_array()).cloned().unwrap_or_default();
        let setup = format!("Huatweni-Launcher-Setup-{version}.exe");
        let zip = assets.iter().find(|a| {
            s(a, "name") == setup && is_setup(&s(a, "browser_download_url"), &version)
        }).or_else(|| assets.iter().find(|a| {
            let n = s(a, "name").to_ascii_lowercase();
            n == format!("{ASSET_PREFIX}{}.zip", version.to_ascii_lowercase())
        }));
        let Some(zip) = zip else { continue };
        let zip_url = s(zip, "browser_download_url");
        if !zip_url.to_ascii_lowercase().starts_with("https://") {
            continue;
        }
        let digest = zip
            .get("digest")
            .and_then(|x| x.as_str())
            .map(|d| d.trim().to_ascii_lowercase())
            .and_then(|d| d.strip_prefix("sha256:").map(str::to_string))
            .filter(|d| larp_settings::hash(d));
        let sums_url = assets
            .iter()
            .find(|a| s(a, "name").eq_ignore_ascii_case(SUMS_NAME))
            .map(|a| s(a, "browser_download_url"))
            .filter(|u| u.to_ascii_lowercase().starts_with("https://"));
        out.push(GhRelease {
            version,
            prerelease: r.get("prerelease").and_then(|x| x.as_bool()).unwrap_or(false),
            notes: s(r, "body"),
            zip_name: s(zip, "name"),
            zip_url,
            digest,
            sums_url,
        });
    }
    Ok(out)
}

/// Turn a GitHub releases list into a feed: the newest usable stable and prerelease. `sums`
/// downloads a SHA256SUMS asset; it is only called for the two candidates that need it.
pub fn parse_github(bytes: &[u8], sums: &dyn Fn(&str) -> Result<Vec<u8>>) -> Result<Feed> {
    let mut rels = gh_releases(bytes)?;
    rels.sort_by(|a, b| parse_version(&b.version).cmp(&parse_version(&a.version)));
    let pick = |pre: bool| -> Option<FeedEntry> {
        rels.iter().filter(|r| r.prerelease == pre).find_map(|r| {
            let sha = r.digest.clone().or_else(|| {
                let bytes = sums(r.sums_url.as_deref()?).ok()?;
                parse_sums(&String::from_utf8_lossy(&bytes), &r.zip_name)
            })?;
            Some(FeedEntry {
                version: r.version.clone(),
                url: r.zip_url.clone(),
                sha256: sha,
                notes: r.notes.chars().take(4000).collect(),
            })
        })
    };
    Ok(Feed {
        stable: pick(false),
        test: pick(true),
    })
}

/// Every installable GitHub release, newest first, each with its SHA-256 (for Downgrade).
/// Releases whose hash cannot be found are left out.
pub fn all_releases(feed_src: &str, http: &dyn HttpClient) -> Result<Vec<(FeedEntry, bool)>> {
    let (owner, repo) = github_repo(feed_src).context("Downgrade needs a GitHub update feed")?;
    let bytes = http
        .get_bytes(&github_api_url(&owner, &repo), FEED_MAX)
        .with_context(|| format!("GitHub releases of {owner}/{repo}"))?;
    let mut rels = gh_releases(&bytes)?;
    rels.sort_by(|a, b| parse_version(&b.version).cmp(&parse_version(&a.version)));
    Ok(rels
        .iter()
        .take(20)
        .filter_map(|r| {
            let sha = r.digest.clone().or_else(|| {
                let bytes = http.get_bytes(r.sums_url.as_deref()?, SUMS_MAX).ok()?;
                parse_sums(&String::from_utf8_lossy(&bytes), &r.zip_name)
            })?;
            Some((
                FeedEntry {
                    version: r.version.clone(),
                    url: r.zip_url.clone(),
                    sha256: sha,
                    notes: r.notes.chars().take(4000).collect(),
                },
                r.prerelease,
            ))
        })
        .collect())
}

/// Load the feed from whichever source the owner configured.
pub fn load_feed(feed_src: &str, http: &dyn HttpClient) -> Result<Feed> {
    match github_repo(feed_src) {
        Some((owner, repo)) => {
            let bytes = http
                .get_bytes(&github_api_url(&owner, &repo), FEED_MAX)
                .with_context(|| format!("GitHub releases of {owner}/{repo} (is the repository public?)"))?;
            parse_github(&bytes, &|url| http.get_bytes(url, SUMS_MAX))
        }
        None => parse_feed(&fetch(feed_src, FEED_MAX, http)?),
    }
}

/// Check the feed. The returned `ReleaseInfo` carries an already-resolved `asset_url` and the
/// required `asset_sha256`, so the launcher's existing install path can use it directly.
pub fn check(
    feed_src: &str,
    channel: Channel,
    current: &str,
    http: &dyn HttpClient,
) -> Result<UpdateStatus> {
    if feed_src.trim().is_empty() {
        return Ok(UpdateStatus::Skipped("No update feed set".into()));
    }
    if parse_version(current).is_none() {
        return Ok(UpdateStatus::Skipped(format!(
            "Unrecognized local version '{current}'"
        )));
    }
    let feed = load_feed(feed_src, http)?;
    Ok(match choose(&feed, channel, current) {
        Some(e) => UpdateStatus::UpdateAvailable(ReleaseInfo {
            tag: e.version.clone(),
            version: e.version.clone(),
            notes: e.notes.clone(),
            asset_name: Some(if is_setup(&e.url, &e.version) {
                format!("Huatweni-Launcher-Setup-{}.exe", e.version)
            } else {
                format!("Huatweni-Launcher-{}.zip", e.version)
            }),
            asset_url: Some(resolve(feed_src, &e.url)),
            asset_sha256: Some(e.sha256.clone()),
        }),
        None => UpdateStatus::UpToDate(current.to_string()),
    })
}

/// TEST builds are the only ones installed without a click.
pub fn is_test_build(version: &str) -> bool {
    parse_version(version).is_some_and(|v| v.pre.is_some())
}

/// "Skip this version" from the stable pop-up is remembered in `data/update-skip.txt`, so
/// lmb.toml is not touched. Only that one version is skipped; a newer one asks again.
fn skip_path(root: &Path) -> PathBuf {
    root.join("data").join("update-skip.txt")
}

pub fn skipped_version(root: &Path) -> Option<String> {
    let s = fs::read_to_string(skip_path(root)).ok()?;
    let s = s.trim();
    parse_version(s).is_some().then(|| s.to_string())
}

pub fn skip_version(root: &Path, version: &str) -> Result<()> {
    let p = skip_path(root);
    if let Some(d) = p.parent() {
        fs::create_dir_all(d)?;
    }
    fs::write(&p, version.trim())?;
    Ok(())
}

/// Should the stable pop-up be shown for this offer? Only for stable releases that the user
/// did not skip.
pub fn wants_stable_popup(root: &Path, version: &str) -> bool {
    !is_test_build(version)
        && skipped_version(root).is_none_or(|s| parse_version(&s) != parse_version(version))
}

#[cfg(test)]
mod tests {
    use super::*;

    const H: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";

    #[test]
    fn setup_precedes_zip_and_requires_its_own_hash() {
        let name = "Huatweni-Launcher-Setup-1.6.5-TEST8.exe";
        let url = format!("https://github.com/o/r/releases/download/v1.6.5-TEST8/{name}");
        let mut releases = serde_json::json!([{
            "tag_name":"v1.6.5-TEST8", "prerelease":true, "assets":[
                {"name":"Huatweni-Launcher-1.6.5-TEST8.zip","browser_download_url":"https://example.org/a.zip","digest":format!("sha256:{H}")},
                {"name":name,"browser_download_url":url}
            ]
        }]);
        let parse = |v: &serde_json::Value| parse_github(v.to_string().as_bytes(), &|_| unreachable!()).unwrap();
        assert!(parse(&releases).test.is_none());
        releases[0]["assets"][1]["digest"] = format!("sha256:{H}").into();
        let feed = parse(&releases);
        assert_eq!(choose(&feed, Channel::Test, "1.6.5-TEST7").unwrap().url, url);
        assert!(choose(&feed, Channel::Stable, "1.6.5-TEST7").is_none());
        assert!(!is_setup(&url, "1.6.5-TEST7"));
    }

    fn feed(stable: Option<&str>, test: Option<&str>) -> Feed {
        let e = |v: &str| FeedEntry {
            version: v.into(),
            url: format!("{v}.zip"),
            sha256: H.into(),
            notes: String::new(),
        };
        Feed {
            stable: stable.map(e),
            test: test.map(e),
        }
    }

    fn v(s: &str) -> BuildVersion {
        parse_version(s).unwrap()
    }

    #[test]
    fn version_order() {
        assert!(v("1.6.5") > v("1.6.5-TEST6"));
        assert!(v("1.6.5-TEST10") > v("1.6.5-TEST9"));
        assert!(v("1.6.5-TEST2") > v("1.6.4"));
        assert!(v("1.6.4") > v("1.6.3"));
        assert!(v("v1.7.0") > v("1.6.10"));
        assert_eq!(v("1.6.5-test5"), v("1.6.5-TEST5"));
    }

    #[test]
    fn stable_hotfix_requires_a_higher_patch_and_stops_after_upgrade() {
        let review = feed(Some("2.1.0"), None);
        assert!(choose(&review, Channel::Stable, "2.1.0").is_none());
        let hotfix = feed(Some("2.1.1"), None);
        for current in ["2.0.0", "2.1.0"] {
            assert_eq!(choose(&hotfix, Channel::Stable, current).unwrap().version, "2.1.1");
        }
        assert!(choose(&hotfix, Channel::Stable, "2.1.1").is_none());
    }

    #[test]
    fn stable_channel_ignores_test() {
        let f = feed(Some("1.6.3"), Some("1.6.5-TEST6"));
        assert!(choose(&f, Channel::Stable, "1.6.3").is_none());
        assert_eq!(choose(&f, Channel::Stable, "1.6.2").unwrap().version, "1.6.3");
    }

    #[test]
    fn test_channel_picks_newest() {
        let f = feed(Some("1.6.3"), Some("1.6.5-TEST6"));
        assert_eq!(choose(&f, Channel::Test, "1.6.3").unwrap().version, "1.6.5-TEST6");
        assert!(choose(&f, Channel::Test, "1.6.5-TEST6").is_none());
        let f = feed(Some("1.6.5"), Some("1.6.5-TEST6"));
        assert_eq!(choose(&f, Channel::Test, "1.6.5-TEST5").unwrap().version, "1.6.5");
    }

    #[test]
    fn test_user_moves_to_newer_stable_on_stable_channel() {
        let f = feed(Some("1.6.5"), None);
        assert_eq!(choose(&f, Channel::Stable, "1.6.5-TEST5").unwrap().version, "1.6.5");
        let f = feed(Some("1.6.3"), None);
        assert!(choose(&f, Channel::Stable, "1.6.5-TEST5").is_none());
    }

    #[test]
    fn feed_requires_hash() {
        let ok = format!(r#"{{"stable":{{"version":"1.6.3","url":"a.zip","sha256":"sha256:{H}"}}}}"#);
        let f = parse_feed(ok.as_bytes()).unwrap();
        assert_eq!(f.stable.unwrap().sha256, H);
        assert!(f.test.is_none());
        let bad = r#"{"stable":{"version":"1.6.3","url":"a.zip"}}"#;
        assert!(parse_feed(bad.as_bytes()).is_err());
        let bad = format!(r#"{{"test":{{"version":"nope","url":"a.zip","sha256":"{H}"}}}}"#);
        assert!(parse_feed(bad.as_bytes()).is_err());
    }

    #[test]
    fn relative_urls() {
        assert_eq!(
            resolve("https://x.test/feed/feed.json", "b.zip"),
            "https://x.test/feed/b.zip"
        );
        assert_eq!(resolve("https://x.test/f.json", "https://y.test/b.zip"), "https://y.test/b.zip");
        let p = resolve(r"C:\share\feed.json", "b.zip");
        assert!(p.ends_with("b.zip") && p.contains("share"));
    }

    #[test]
    fn check_from_file() {
        let dir = tempfile::tempdir().unwrap();
        let feed_path = dir.path().join("feed.json");
        fs::write(
            &feed_path,
            format!(
                r#"{{"stable":{{"version":"1.6.3","url":"s.zip","sha256":"{H}"}},
                    "test":{{"version":"1.6.5-TEST6","url":"t.zip","sha256":"{H}"}}}}"#
            ),
        )
        .unwrap();
        let src = feed_path.to_string_lossy().into_owned();
        let http = crate::updater::WinHttpClient;
        match check(&src, Channel::Test, "1.6.5-TEST5", &http).unwrap() {
            UpdateStatus::UpdateAvailable(i) => {
                assert_eq!(i.version, "1.6.5-TEST6");
                assert!(i.asset_url.unwrap().ends_with("t.zip"));
                assert_eq!(i.asset_sha256.as_deref(), Some(H));
            }
            other => panic!("{other:?}"),
        }
        assert!(matches!(
            check(&src, Channel::Stable, "1.6.5-TEST5", &http).unwrap(),
            UpdateStatus::UpToDate(_)
        ));
        assert!(matches!(
            check("", Channel::Test, "1.6.3", &http).unwrap(),
            UpdateStatus::Skipped(_)
        ));
        assert!(is_test_build("1.6.5-TEST6") && !is_test_build("1.6.3"));
    }

    const H2: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

    fn gh_json() -> String {
        format!(
            r#"[
  {{"tag_name":"v1.6.6-TEST1","draft":true,"prerelease":true,"body":"",
    "assets":[{{"name":"Huatweni-Launcher-1.6.6-TEST1.zip","browser_download_url":"https://github.com/o/r/releases/download/v1.6.6-TEST1/Huatweni-Launcher-1.6.6-TEST1.zip","digest":"sha256:{H}"}}]}},
  {{"tag_name":"v1.6.5-TEST6","draft":false,"prerelease":true,"body":"risky fixes",
    "assets":[{{"name":"Huatweni-Launcher-1.6.5-TEST6.zip","browser_download_url":"https://github.com/o/r/releases/download/v1.6.5-TEST6/Huatweni-Launcher-1.6.5-TEST6.zip"}},
              {{"name":"SHA256SUMS","browser_download_url":"https://github.com/o/r/releases/download/v1.6.5-TEST6/SHA256SUMS"}}]}},
  {{"tag_name":"v1.6.4","draft":false,"prerelease":false,"body":"no hash",
    "assets":[{{"name":"Huatweni-Launcher-1.6.4.zip","browser_download_url":"https://github.com/o/r/releases/download/v1.6.4/Huatweni-Launcher-1.6.4.zip"}}]}},
  {{"tag_name":"v1.6.3","draft":false,"prerelease":false,"body":"stable",
    "assets":[{{"name":"Huatweni-Launcher-1.6.3.zip","browser_download_url":"https://github.com/o/r/releases/download/v1.6.3/Huatweni-Launcher-1.6.3.zip","digest":"sha256:{H}"}}]}},
  {{"tag_name":"v1.6.2","draft":false,"prerelease":false,"body":"other zip",
    "assets":[{{"name":"source.zip","browser_download_url":"https://github.com/o/r/x.zip","digest":"sha256:{H}"}}]}}
]"#
        )
    }

    struct FakeHttp(String);
    impl HttpClient for FakeHttp {
        fn get_bytes(&self, url: &str, _max: usize) -> Result<Vec<u8>> {
            if url.starts_with("https://api.github.com/repos/o/r/releases") {
                Ok(self.0.clone().into_bytes())
            } else if url.ends_with("/v1.6.5-TEST6/SHA256SUMS") {
                Ok(format!("{H}  other.zip\n{H2}  Huatweni-Launcher-1.6.5-TEST6.zip\n").into_bytes())
            } else {
                bail!("unexpected url {url}")
            }
        }
    }

    #[test]
    fn github_repo_forms() {
        let r = |s: &str| github_repo(s).map(|(o, r)| format!("{o}/{r}"));
        assert_eq!(r("github:Owner/Repo").as_deref(), Some("Owner/Repo"));
        assert_eq!(r("GitHub: o/r/").as_deref(), Some("o/r"));
        assert_eq!(r("https://github.com/o/r.git").as_deref(), Some("o/r"));
        assert_eq!(r("https://github.com/o/r/releases").as_deref(), Some("o/r"));
        assert!(r("https://example.com/o/r").is_none());
        assert!(r("github:o").is_none());
        assert!(r("github:o/r?x=1").is_none());
        assert!(r("github:../r").is_none());
        assert!(r(r"C:\share\feed.json").is_none());
        // Multi-byte text around byte 7 must not panic.
        assert!(r(r"C:\123456é.json").is_none());
        assert!(r("123456é.json").is_none());
        assert!(r("github:é/r").is_none());
    }

    #[test]
    fn sums_lookup() {
        let t = format!("{H}  a.zip\n{H2} *dist/B.zip\nnot a line\n");
        assert_eq!(parse_sums(&t, "a.zip").as_deref(), Some(H));
        assert_eq!(parse_sums(&t, "b.zip").as_deref(), Some(H2));
        assert!(parse_sums(&t, "c.zip").is_none());
    }

    #[test]
    fn github_releases_to_feed() {
        let http = FakeHttp(gh_json());
        let f = load_feed("github:o/r", &http).unwrap();
        let s = f.stable.unwrap();
        // 1.6.4 has no hash and 1.6.2 has no launcher zip: both skipped.
        assert_eq!((s.version.as_str(), s.sha256.as_str()), ("1.6.3", H));
        let t = f.test.unwrap();
        // The draft 1.6.6-TEST1 is ignored; 1.6.5-TEST6 takes its hash from SHA256SUMS.
        assert_eq!((t.version.as_str(), t.sha256.as_str()), ("1.6.5-TEST6", H2));
        assert!(t.url.starts_with("https://github.com/") && t.url.ends_with("TEST6.zip"));
    }

    #[test]
    fn github_rc_is_opt_in_until_final() {
        let rc = "2.1.4-rc.1";
        let releases = gh_json()
            .replace("1.6.5-TEST6", rc)
            .replace("1.6.3", "2.1.3")
            .replace("2.1.4-rc.1.zip\"}", &format!(r#"2.1.4-rc.1.zip","digest":"sha256:{H}"}} "#));
        let http = FakeHttp(releases.clone());
        assert!(is_test_build(rc));
        let check_rc = |enabled| {
            check("github:o/r", Channel::from_test_builds(enabled), "2.1.3", &http).unwrap()
        };
        assert!(matches!(check_rc(false), UpdateStatus::UpToDate(_)));
        assert!(matches!(check_rc(true), UpdateStatus::UpdateAvailable(i) if i.version == rc));
        let final_http = FakeHttp(releases.replace("2.1.3", "2.1.4"));
        for channel in [Channel::Stable, Channel::Test] {
            assert!(matches!(
                check("github:o/r", channel, rc, &final_http).unwrap(),
                UpdateStatus::UpdateAvailable(i) if i.version == "2.1.4"
            ));
        }
    }

    #[test]
    fn github_check_channels() {
        let http = FakeHttp(gh_json());
        match check("github:o/r", Channel::Test, "1.6.3", &http).unwrap() {
            UpdateStatus::UpdateAvailable(i) => {
                assert_eq!(i.version, "1.6.5-TEST6");
                assert_eq!(i.asset_sha256.as_deref(), Some(H2));
            }
            other => panic!("{other:?}"),
        }
        assert!(matches!(
            check("github:o/r", Channel::Stable, "1.6.3", &http).unwrap(),
            UpdateStatus::UpToDate(_)
        ));
        match check("https://github.com/o/r", Channel::Stable, "1.6.2", &http).unwrap() {
            UpdateStatus::UpdateAvailable(i) => assert_eq!(i.version, "1.6.3"),
            other => panic!("{other:?}"),
        }
        assert!(parse_github(b"{\"message\":\"Not Found\"}", &|_| bail!("no")).is_err());
    }

    #[test]
    fn skip_only_that_version() {
        let dir = tempfile::tempdir().unwrap();
        assert!(wants_stable_popup(dir.path(), "1.6.6"));
        assert!(!wants_stable_popup(dir.path(), "1.6.6-TEST1"));
        skip_version(dir.path(), "1.6.6").unwrap();
        assert!(!wants_stable_popup(dir.path(), "1.6.6"));
        assert!(wants_stable_popup(dir.path(), "1.6.7"));
    }
}
