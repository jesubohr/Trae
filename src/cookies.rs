//! Browser cookie extraction for yt-dlp.

use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

/// Browser yt-dlp reads cookies from. `Auto` picks an installed browser.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CookieBrowser {
    Auto,
    Chrome,
    Edge,
    Firefox,
    Brave,
}

pub const ALL: [CookieBrowser; 5] = [
    CookieBrowser::Auto,
    CookieBrowser::Chrome,
    CookieBrowser::Edge,
    CookieBrowser::Firefox,
    CookieBrowser::Brave,
];

impl CookieBrowser {
    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::Chrome => "Chrome",
            Self::Edge => "Edge",
            Self::Firefox => "Firefox",
            Self::Brave => "Brave",
        }
    }

    fn ytdlp_name(self) -> Option<&'static str> {
        match self {
            Self::Auto => None,
            Self::Chrome => Some("chrome"),
            Self::Edge => Some("edge"),
            Self::Firefox => Some("firefox"),
            Self::Brave => Some("brave"),
        }
    }
}

/// Browser names to try, in order, followed by an attempt without cookies.
/// The last attempt keeps the app working when no browser is installed or
/// when a browser locks its cookie database.
pub fn attempts(enabled: bool, browser: CookieBrowser) -> Vec<Option<&'static str>> {
    plan(enabled, browser, installed_browsers())
}

fn plan(
    enabled: bool,
    browser: CookieBrowser,
    installed: Vec<CookieBrowser>,
) -> Vec<Option<&'static str>> {
    if !enabled {
        return vec![None];
    }
    let browsers = match browser {
        CookieBrowser::Auto => installed,
        other => vec![other],
    };
    let mut attempts: Vec<Option<&'static str>> = browsers
        .into_iter()
        .map(CookieBrowser::ytdlp_name)
        .collect();
    attempts.push(None);
    attempts
}

/// Installed browsers that have a cookie database, most reliable first.
/// Firefox comes first because its database stays readable while it runs.
fn installed_browsers() -> Vec<CookieBrowser> {
    installed_in(
        &dirs::data_dir().unwrap_or_default(),
        &dirs::data_local_dir().unwrap_or_default(),
    )
}

fn installed_in(roaming: &Path, local: &Path) -> Vec<CookieBrowser> {
    [
        (CookieBrowser::Firefox, firefox_cookies(roaming)),
        (
            CookieBrowser::Chrome,
            chromium_cookies(&local.join("Google/Chrome/User Data")),
        ),
        (
            CookieBrowser::Edge,
            chromium_cookies(&local.join("Microsoft/Edge/User Data")),
        ),
        (
            CookieBrowser::Brave,
            chromium_cookies(&local.join("BraveSoftware/Brave-Browser/User Data")),
        ),
    ]
    .into_iter()
    .filter_map(|(browser, found)| found.then_some(browser))
    .collect()
}

fn firefox_cookies(roaming: &Path) -> bool {
    let profiles = roaming.join("Mozilla/Firefox/Profiles");
    fs::read_dir(profiles)
        .map(|entries| {
            entries
                .flatten()
                .any(|profile| profile.path().join("cookies.sqlite").is_file())
        })
        .unwrap_or(false)
}

fn chromium_cookies(user_data: &Path) -> bool {
    fs::read_dir(user_data)
        .map(|profiles| {
            profiles.flatten().any(|profile| {
                let dir = profile.path();
                dir.join("Network/Cookies").is_file() || dir.join("Cookies").is_file()
            })
        })
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_browser_then_no_cookies() {
        assert_eq!(
            plan(true, CookieBrowser::Chrome, vec![]),
            [Some("chrome"), None]
        );
        assert_eq!(
            plan(true, CookieBrowser::Firefox, vec![]),
            [Some("firefox"), None]
        );
        assert_eq!(plan(false, CookieBrowser::Chrome, vec![]), [None]);
    }

    #[test]
    fn auto_uses_installed_browsers_in_order() {
        let installed = vec![CookieBrowser::Firefox, CookieBrowser::Edge];
        assert_eq!(
            plan(true, CookieBrowser::Auto, installed),
            [Some("firefox"), Some("edge"), None]
        );
        assert_eq!(plan(true, CookieBrowser::Auto, vec![]), [None]);
    }

    #[test]
    fn detects_installed_browser_profiles() {
        let roaming = tempfile::tempdir().unwrap();
        let local = tempfile::tempdir().unwrap();
        assert!(installed_in(roaming.path(), local.path()).is_empty());

        let profile = roaming
            .path()
            .join("Mozilla/Firefox/Profiles/abc.default-release");
        fs::create_dir_all(&profile).unwrap();
        fs::write(profile.join("cookies.sqlite"), b"").unwrap();

        let edge = local
            .path()
            .join("Microsoft/Edge/User Data/Default/Network");
        fs::create_dir_all(&edge).unwrap();
        fs::write(edge.join("Cookies"), b"").unwrap();

        let chrome = local.path().join("Google/Chrome/User Data/Profile 1");
        fs::create_dir_all(&chrome).unwrap();
        fs::write(chrome.join("Cookies"), b"").unwrap();

        assert_eq!(
            installed_in(roaming.path(), local.path()),
            [
                CookieBrowser::Firefox,
                CookieBrowser::Chrome,
                CookieBrowser::Edge
            ]
        );
    }
}
