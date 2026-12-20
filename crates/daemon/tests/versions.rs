//! The project has one version: the Cargo workspace's, which the daemon reports. The
//! extension's `metadata.json` (`version-name`, shown by the Extensions app), its
//! `package.json` and the test helpers' `scripts/pyproject.toml` must carry the same one
//! (docs/development.md, "Versions").

use std::path::Path;

fn read(relative: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(relative);
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{relative}: {e}"))
}

fn json_field(relative: &str, field: &str) -> String {
    let value: serde_json::Value = serde_json::from_str(&read(relative)).unwrap();
    value[field]
        .as_str()
        .unwrap_or_else(|| panic!("{relative} has no \"{field}\""))
        .to_owned()
}

#[test]
fn the_extension_has_the_same_version_as_the_daemon() {
    let version = env!("CARGO_PKG_VERSION");
    assert_eq!(
        json_field("extension/metadata.json", "version-name"),
        version
    );
    assert_eq!(json_field("extension/package.json", "version"), version);
    assert_eq!(
        json_field("extension/package-lock.json", "version"),
        version
    );
    let pyproject: toml::Table = read("scripts/pyproject.toml").parse().unwrap();
    assert_eq!(pyproject["project"]["version"].as_str(), Some(version));
}
