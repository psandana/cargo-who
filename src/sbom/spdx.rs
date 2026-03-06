// Copyright (c) Microsoft Corporation.
// Licensed under the MIT License.

//! SPDX 2.3 JSON format parser.
//!
//! Parses SPDX Software Bill of Materials documents to extract
//! dependency relationships and build a [`DependencyGraph`].

use std::collections::{HashMap, HashSet};

use serde::Deserialize;

use crate::error::WhoError;
use crate::graph::{make_crate_id, CrateNode, DependencyGraph};

/// Root SPDX document structure.
#[derive(Deserialize)]
struct SpdxDocument {
    #[allow(dead_code)]
    #[serde(rename = "spdxVersion")]
    spdx_version: String,

    packages: Vec<SpdxPackage>,
    relationships: Vec<SpdxRelationship>,
}

/// An SPDX package entry.
#[derive(Deserialize)]
struct SpdxPackage {
    /// Unique identifier within the SPDX document.
    #[serde(rename = "SPDXID")]
    spdx_id: String,

    /// Package name.
    name: String,

    /// Package version.
    #[serde(rename = "versionInfo")]
    version_info: Option<String>,
}

/// An SPDX relationship entry.
#[derive(Deserialize)]
struct SpdxRelationship {
    /// Source element of the relationship.
    #[serde(rename = "spdxElementId")]
    spdx_element_id: String,

    /// Type of relationship (e.g., `DEPENDS_ON`, `DESCRIBES`).
    #[serde(rename = "relationshipType")]
    relationship_type: String,

    /// Target element of the relationship.
    #[serde(rename = "relatedSpdxElement")]
    related_spdx_element: String,
}

/// Parses an SPDX 2.3 JSON document into a [`DependencyGraph`].
///
/// Identifies workspace members by the `DESCRIBES` relationship from
/// `SPDXRef-DOCUMENT`, and dependency edges from `DEPENDS_ON` relationships.
///
/// # Errors
///
/// Returns `WhoError::SbomParse` if the JSON cannot be deserialized.
pub fn parse(content: &str) -> Result<DependencyGraph, WhoError> {
    let doc: SpdxDocument = serde_json::from_str(content)
        .map_err(|e| WhoError::SbomParse(format!("failed to parse SPDX document: {e}")))?;

    let mut graph = DependencyGraph::new();

    // Find workspace members: packages described by the document
    let workspace_spdx_ids: HashSet<&str> = doc
        .relationships
        .iter()
        .filter(|r| {
            r.spdx_element_id == "SPDXRef-DOCUMENT" && r.relationship_type == "DESCRIBES"
        })
        .map(|r| r.related_spdx_element.as_str())
        .collect();

    // Build SPDXID -> CrateId mapping and add nodes
    let mut spdx_to_crate: HashMap<&str, String> = HashMap::new();

    for pkg in &doc.packages {
        let version = pkg.version_info.as_deref().unwrap_or("0.0.0");
        let crate_id = make_crate_id(&pkg.name, version);
        let is_workspace = workspace_spdx_ids.contains(pkg.spdx_id.as_str());

        graph.add_node(
            crate_id.clone(),
            CrateNode {
                name: pkg.name.clone(),
                version: version.to_string(),
                is_workspace_member: is_workspace,
            },
        );

        spdx_to_crate.insert(&pkg.spdx_id, crate_id);
    }

    // Add dependency edges from DEPENDS_ON relationships
    for rel in &doc.relationships {
        if rel.relationship_type == "DEPENDS_ON" {
            if let (Some(from), Some(to)) = (
                spdx_to_crate.get(rel.spdx_element_id.as_str()),
                spdx_to_crate.get(rel.related_spdx_element.as_str()),
            ) {
                graph.add_edge(from, to.clone());
            }
        }
    }

    Ok(graph)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_SPDX: &str = r#"{
        "spdxVersion": "SPDX-2.3",
        "SPDXID": "SPDXRef-DOCUMENT",
        "name": "test-project",
        "dataLicense": "CC0-1.0",
        "documentNamespace": "https://example.com/test",
        "packages": [
            {
                "SPDXID": "SPDXRef-Package-my-app-0.1.0",
                "name": "my-app",
                "versionInfo": "0.1.0",
                "downloadLocation": "NOASSERTION"
            },
            {
                "SPDXID": "SPDXRef-Package-serde-1.0.188",
                "name": "serde",
                "versionInfo": "1.0.188",
                "downloadLocation": "https://crates.io/api/v1/crates/serde/1.0.188/download"
            },
            {
                "SPDXID": "SPDXRef-Package-tokio-1.32.0",
                "name": "tokio",
                "versionInfo": "1.32.0",
                "downloadLocation": "https://crates.io/api/v1/crates/tokio/1.32.0/download"
            }
        ],
        "relationships": [
            {
                "spdxElementId": "SPDXRef-DOCUMENT",
                "relationshipType": "DESCRIBES",
                "relatedSpdxElement": "SPDXRef-Package-my-app-0.1.0"
            },
            {
                "spdxElementId": "SPDXRef-Package-my-app-0.1.0",
                "relationshipType": "DEPENDS_ON",
                "relatedSpdxElement": "SPDXRef-Package-serde-1.0.188"
            },
            {
                "spdxElementId": "SPDXRef-Package-my-app-0.1.0",
                "relationshipType": "DEPENDS_ON",
                "relatedSpdxElement": "SPDXRef-Package-tokio-1.32.0"
            }
        ]
    }"#;

    #[test]
    fn test_parse_valid_spdx() {
        let graph = parse(SAMPLE_SPDX).unwrap();
        assert_eq!(graph.node_count(), 3);
    }

    #[test]
    fn test_workspace_members_detected() {
        let graph = parse(SAMPLE_SPDX).unwrap();
        let users = graph.find_users("serde");
        assert_eq!(users.len(), 1);
        assert_eq!(users[0].name, "my-app");
        assert!(users[0].is_workspace_member);
    }

    #[test]
    fn test_dependency_edges() {
        let graph = parse(SAMPLE_SPDX).unwrap();

        // my-app depends on both serde and tokio
        let serde_users = graph.find_users("serde");
        assert_eq!(serde_users.len(), 1);

        let tokio_users = graph.find_users("tokio");
        assert_eq!(tokio_users.len(), 1);
    }

    #[test]
    fn test_parse_invalid_json() {
        let result = parse("not valid json");
        assert!(result.is_err());
        let err = result.unwrap_err();
        assert!(err.to_string().contains("failed to parse SPDX"));
    }

    #[test]
    fn test_parse_missing_version() {
        let content = r#"{
            "spdxVersion": "SPDX-2.3",
            "SPDXID": "SPDXRef-DOCUMENT",
            "name": "test",
            "dataLicense": "CC0-1.0",
            "documentNamespace": "https://example.com",
            "packages": [
                {
                    "SPDXID": "SPDXRef-Package-unknown-pkg",
                    "name": "unknown-pkg",
                    "downloadLocation": "NOASSERTION"
                }
            ],
            "relationships": [
                {
                    "spdxElementId": "SPDXRef-DOCUMENT",
                    "relationshipType": "DESCRIBES",
                    "relatedSpdxElement": "SPDXRef-Package-unknown-pkg"
                }
            ]
        }"#;

        let graph = parse(content).unwrap();
        assert_eq!(graph.node_count(), 1);

        // Should use "0.0.0" as default version
        let users = graph.find_users("unknown-pkg");
        assert_eq!(users.len(), 1);
        assert_eq!(users[0].version, "0.0.0");
    }

    #[test]
    fn test_parse_no_describes_relationship() {
        let content = r#"{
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
            "relationships": []
        }"#;

        let graph = parse(content).unwrap();
        assert_eq!(graph.node_count(), 1);

        // No workspace members since no DESCRIBES relationship
        let users = graph.find_users("app");
        assert!(users.is_empty());
    }

    #[test]
    fn test_parse_transitive_deps() {
        let content = r#"{
            "spdxVersion": "SPDX-2.3",
            "SPDXID": "SPDXRef-DOCUMENT",
            "name": "test",
            "dataLicense": "CC0-1.0",
            "documentNamespace": "https://example.com",
            "packages": [
                {
                    "SPDXID": "SPDXRef-app",
                    "name": "app",
                    "versionInfo": "1.0.0",
                    "downloadLocation": "NOASSERTION"
                },
                {
                    "SPDXID": "SPDXRef-mid",
                    "name": "mid",
                    "versionInfo": "1.0.0",
                    "downloadLocation": "NOASSERTION"
                },
                {
                    "SPDXID": "SPDXRef-leaf",
                    "name": "leaf",
                    "versionInfo": "1.0.0",
                    "downloadLocation": "NOASSERTION"
                }
            ],
            "relationships": [
                {
                    "spdxElementId": "SPDXRef-DOCUMENT",
                    "relationshipType": "DESCRIBES",
                    "relatedSpdxElement": "SPDXRef-app"
                },
                {
                    "spdxElementId": "SPDXRef-app",
                    "relationshipType": "DEPENDS_ON",
                    "relatedSpdxElement": "SPDXRef-mid"
                },
                {
                    "spdxElementId": "SPDXRef-mid",
                    "relationshipType": "DEPENDS_ON",
                    "relatedSpdxElement": "SPDXRef-leaf"
                }
            ]
        }"#;

        let graph = parse(content).unwrap();
        let users = graph.find_users("leaf");
        assert_eq!(users.len(), 1);
        assert_eq!(users[0].name, "app");

        // Should show the chain: app -> mid -> leaf
        assert_eq!(users[0].children.len(), 1);
        assert_eq!(users[0].children[0].name, "mid");
        assert_eq!(users[0].children[0].children.len(), 1);
        assert_eq!(users[0].children[0].children[0].name, "leaf");
    }

    #[test]
    fn test_parse_ignores_unknown_relationship_types() {
        let content = r#"{
            "spdxVersion": "SPDX-2.3",
            "SPDXID": "SPDXRef-DOCUMENT",
            "name": "test",
            "dataLicense": "CC0-1.0",
            "documentNamespace": "https://example.com",
            "packages": [
                {
                    "SPDXID": "SPDXRef-app",
                    "name": "app",
                    "versionInfo": "1.0.0",
                    "downloadLocation": "NOASSERTION"
                },
                {
                    "SPDXID": "SPDXRef-lib",
                    "name": "lib",
                    "versionInfo": "1.0.0",
                    "downloadLocation": "NOASSERTION"
                }
            ],
            "relationships": [
                {
                    "spdxElementId": "SPDXRef-DOCUMENT",
                    "relationshipType": "DESCRIBES",
                    "relatedSpdxElement": "SPDXRef-app"
                },
                {
                    "spdxElementId": "SPDXRef-app",
                    "relationshipType": "CONTAINS",
                    "relatedSpdxElement": "SPDXRef-lib"
                }
            ]
        }"#;

        let graph = parse(content).unwrap();
        // CONTAINS should not create a dependency edge
        let users = graph.find_users("lib");
        assert!(users.is_empty());
    }

    #[test]
    fn test_parse_orphan_relationship() {
        let content = r#"{
            "spdxVersion": "SPDX-2.3",
            "SPDXID": "SPDXRef-DOCUMENT",
            "name": "test",
            "dataLicense": "CC0-1.0",
            "documentNamespace": "https://example.com",
            "packages": [
                {
                    "SPDXID": "SPDXRef-app",
                    "name": "app",
                    "versionInfo": "1.0.0",
                    "downloadLocation": "NOASSERTION"
                }
            ],
            "relationships": [
                {
                    "spdxElementId": "SPDXRef-DOCUMENT",
                    "relationshipType": "DESCRIBES",
                    "relatedSpdxElement": "SPDXRef-app"
                },
                {
                    "spdxElementId": "SPDXRef-app",
                    "relationshipType": "DEPENDS_ON",
                    "relatedSpdxElement": "SPDXRef-nonexistent"
                }
            ]
        }"#;

        // Should parse successfully, just ignoring the orphan edge
        let graph = parse(content).unwrap();
        assert_eq!(graph.node_count(), 1);
    }
}
