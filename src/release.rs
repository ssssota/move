use semver::Version;
use serde::Deserialize;
use std::time::Duration;

pub const REPOSITORY: &str = "https://github.com/ssssota/move";

#[derive(Deserialize)]
pub struct Release {
    pub tag_name: String,
    pub html_url: String,
}

pub fn check() -> Option<Release> {
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(10))
        .user_agent(concat!("ssssota-move/", env!("CARGO_PKG_VERSION")))
        .build()
        .ok()?;
    let release: Release = client
        .get("https://api.github.com/repos/ssssota/move/releases/latest")
        .send()
        .ok()?
        .error_for_status()
        .ok()?
        .json()
        .ok()?;
    let installed = Version::parse(env!("CARGO_PKG_VERSION")).ok()?;
    let latest = Version::parse(release.tag_name.trim_start_matches('v')).ok()?;
    (latest > installed
        && release
            .html_url
            .starts_with(&format!("{REPOSITORY}/releases/")))
    .then_some(release)
}
