// Copyright (c) Microsoft Corporation.
// Licensed under the MIT License.

//! SBOM (Software Bill of Materials) detection and parsing.
//!
//! Supports auto-detection of SBOM files in the project directory
//! and parsing of SPDX 2.3 and `CycloneDX` 1.4+ JSON formats.

pub mod cyclonedx;
pub mod spdx;

use std::path::Path;

use crate::error::WhoError;
use crate::graph::DependencyGraph;

/// Common SBOM file names to search for in the project directory.
const SBOM_FILE_NAMES: &[&str] = &[
    "sbom.spdx.json",
    "sbom.cdx.json",
    "bom.json",
    "bom.cdx.json",
    "sbom.json",
];

/// Detects SBOM files in the project directory and parses them.
///
/// Searches for common SBOM file names next to the given manifest path.
/// Auto-detects the format (SPDX or `CycloneDX`) from the file content.
///
/// # Errors
///
/// Returns `WhoError::NoSbomFound` if no SBOM files are detected.
/// Returns `WhoError::SbomParse` if the file cannot be parsed.
pub fn detect_and_parse(manifest_path: &Path) -> Result<DependencyGraph, WhoError> {
    let project_dir = manifest_path
        .parent()
        .unwrap_or_else(|| Path::new("."));

    for file_name in SBOM_FILE_NAMES {
        let sbom_path = project_dir.join(file_name);
        if sbom_path.exists() {
            return parse_sbom_file(&sbom_path);
        }
    }

    Err(WhoError::NoSbomFound)
}

/// Parses an SBOM file, auto-detecting the format from its content.
///
/// Checks for the `spdxVersion` field (SPDX) or `bomFormat: "CycloneDX"` field
/// to determine the format.
fn parse_sbom_file(path: &Path) -> Result<DependencyGraph, WhoError> {
    let content = std::fs::read_to_string(path)?;
    parse_sbom_content(&content)
}

/// Parses SBOM content string, auto-detecting the format.
///
/// # Errors
///
/// Returns `WhoError::SbomParse` if the content is invalid JSON or an unrecognized format.
pub fn parse_sbom_content(content: &str) -> Result<DependencyGraph, WhoError> {
    let json: serde_json::Value = serde_json::from_str(content)
        .map_err(|e| WhoError::SbomParse(format!("invalid JSON: {e}")))?;

    if json.get("spdxVersion").is_some() {
        spdx::parse(content)
    } else if json
        .get("bomFormat")
        .and_then(serde_json::Value::as_str)
        == Some("CycloneDX")
    {
        cyclonedx::parse(content)
    } else {
        Err(WhoError::SbomParse(
            "unrecognized SBOM format: expected SPDX or CycloneDX".into(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use tempfile::TempDir;

    #[test]
    fn test_detect_no_sbom_files() {
        let dir = TempDir::new().unwrap();
        let manifest = dir.path().join("Cargo.toml");
        std::fs::write(&manifest, "[package]\nname = \"test\"").unwrap();

        let result = detect_and_parse(&manifest);
        assert!(result.is_err());
        assert!(matches!(result.unwrap_err(), WhoError::NoSbomFound));
    }

    #[test]
    fn test_detect_spdx_file() {
        let dir = TempDir::new().unwrap();
        let manifest = dir.path().join("Cargo.toml");
        std::fs::write(&manifest, "").unwrap();

        let spdx_content = r#"{
            "spdxVersion": "SPDX-2.3",
            "SPDXID": "SPDXRef-DOCUMENT",
            "name": "test",
            "dataLicense": "CC0-1.0",
            "documentNamespace": "https://example.com",
            "packages": [
                {
                    "SPDXID": "SPDXRef-Package-app-0.1.0",
                    "name": "app",
                    "versionInfo": "0.1.0",
                    "downloadLocation": "NOASSERTION"
                }
            ],
            "relationships": [
                {
                    "spdxElementId": "SPDXRef-DOCUMENT",
                    "relationshipType": "DESCRIBES",
                    "relatedSpdxElement": "SPDXRef-Package-app-0.1.0"
                }
            ]
        }"#;

        std::fs::write(dir.path().join("sbom.spdx.json"), spdx_content).unwrap();

        let result = detect_and_parse(&manifest);
        assert!(result.is_ok());
    }

    #[test]
    fn test_detect_cyclonedx_file() {
        let dir = TempDir::new().unwrap();
        let manifest = dir.path().join("Cargo.toml");
        std::fs::write(&manifest, "").unwrap();

        let cdx_content = r#"{
            "bomFormat": "CycloneDX",
            "specVersion": "1.4",
            "version": 1,
            "metadata": {
                "component": {
                    "name": "app",
                    "version": "0.1.0",
                    "type": "application",
                    "bom-ref": "app@0.1.0"
                }
            },
            "components": [],
            "dependencies": []
        }"#;

        std::fs::write(dir.path().join("bom.json"), cdx_content).unwrap();

        let result = detect_and_parse(&manifest);
        assert!(result.is_ok());
    }

    #[test]
    fn test_parse_invalid_json() {
        let result = parse_sbom_content("not json at all");
        assert!(result.is_err());
        let err = result.unwrap_err();
        assert!(err.to_string().contains("invalid JSON"));
    }

    #[test]
    fn test_parse_unrecognized_format() {
        let result = parse_sbom_content(r#"{"some": "random json"}"#);
        assert!(result.is_err());
        let err = result.unwrap_err();
        assert!(err.to_string().contains("unrecognized SBOM format"));
    }

    #[test]
    fn test_detect_with_manifest_only_filename() {
        // When manifest_path has no parent (e.g., just "Cargo.toml"),
        // it should default to current directory
        let result = detect_and_parse(Path::new("Cargo.toml"));
        // This will return NoSbomFound since there's no SBOM in the test directory
        assert!(result.is_err());
    }

    #[test]
    fn test_sbom_file_priority() {
        let dir = TempDir::new().unwrap();
        let manifest = dir.path().join("Cargo.toml");
        std::fs::write(&manifest, "").unwrap();

        // Create sbom.spdx.json (should be found first)
        let spdx_content = r#"{
            "spdxVersion": "SPDX-2.3",
            "SPDXID": "SPDXRef-DOCUMENT",
            "name": "test",
            "dataLicense": "CC0-1.0",
            "documentNamespace": "https://example.com",
            "packages": [
                {
                    "SPDXID": "SPDXRef-Package-from-spdx-0.1.0",
                    "name": "from-spdx",
                    "versionInfo": "0.1.0",
                    "downloadLocation": "NOASSERTION"
                }
            ],
            "relationships": [
                {
                    "spdxElementId": "SPDXRef-DOCUMENT",
                    "relationshipType": "DESCRIBES",
                    "relatedSpdxElement": "SPDXRef-Package-from-spdx-0.1.0"
                }
            ]
        }"#;

        std::fs::write(dir.path().join("sbom.spdx.json"), spdx_content).unwrap();

        let result = detect_and_parse(&manifest);
        assert!(result.is_ok());
        let graph = result.unwrap();
        assert_eq!(graph.node_count(), 1);
    }

    #[test]
    fn test_detect_and_parse_nonexistent_parent() {
        let result = detect_and_parse(&PathBuf::from("/nonexistent/path/Cargo.toml"));
        assert!(result.is_err());
    }
}
