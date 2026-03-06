// Copyright (c) Microsoft Corporation.
// Licensed under the MIT License.

//! `CycloneDX` 1.4+ JSON format parser.
//!
//! Parses `CycloneDX` Software Bill of Materials documents to extract
//! dependency relationships and build a [`DependencyGraph`].

use serde::Deserialize;

use crate::error::WhoError;
use crate::graph::{make_crate_id, CrateNode, DependencyGraph};

/// Root `CycloneDX` BOM structure.
#[derive(Deserialize)]
struct CycloneDxBom {
    #[allow(dead_code)]
    #[serde(rename = "bomFormat")]
    bom_format: String,

    metadata: Option<CdxMetadata>,
    components: Option<Vec<CdxComponent>>,
    dependencies: Option<Vec<CdxDependency>>,
}

/// `CycloneDX` metadata section.
#[derive(Deserialize)]
struct CdxMetadata {
    component: Option<CdxComponent>,
}

/// A `CycloneDX` component entry.
#[derive(Deserialize)]
struct CdxComponent {
    /// Component name.
    name: String,

    /// Component version.
    version: Option<String>,

    /// BOM reference identifier used in dependency relationships.
    #[serde(rename = "bom-ref")]
    bom_ref: Option<String>,
}

/// A `CycloneDX` dependency relationship.
#[derive(Deserialize)]
struct CdxDependency {
    /// Reference to the source component.
    #[serde(rename = "ref")]
    dep_ref: String,

    /// List of components this depends on.
    #[serde(rename = "dependsOn")]
    depends_on: Option<Vec<String>>,
}

impl CdxComponent {
    /// Returns the identifier for this component to use as a graph node ID.
    ///
    /// Prefers `bom-ref` if available, otherwise generates from name and version.
    fn crate_id(&self) -> String {
        let version = self.version.as_deref().unwrap_or("0.0.0");
        self.bom_ref
            .clone()
            .unwrap_or_else(|| make_crate_id(&self.name, version))
    }

    /// Returns the version string, defaulting to "0.0.0".
    fn version_str(&self) -> &str {
        self.version.as_deref().unwrap_or("0.0.0")
    }
}

/// Parses a `CycloneDX` 1.4+ JSON document into a [`DependencyGraph`].
///
/// The root component from `metadata.component` is marked as a workspace member.
/// All other components in the `components` array are external dependencies.
///
/// # Errors
///
/// Returns `WhoError::SbomParse` if the JSON cannot be deserialized.
pub fn parse(content: &str) -> Result<DependencyGraph, WhoError> {
    let bom: CycloneDxBom = serde_json::from_str(content)
        .map_err(|e| WhoError::SbomParse(format!("failed to parse CycloneDX document: {e}")))?;

    let mut graph = DependencyGraph::new();

    // Add root component as workspace member
    if let Some(metadata) = &bom.metadata {
        if let Some(component) = &metadata.component {
            graph.add_node(
                component.crate_id(),
                CrateNode {
                    name: component.name.clone(),
                    version: component.version_str().to_string(),
                    is_workspace_member: true,
                },
            );
        }
    }

    // Add all listed components as external dependencies
    if let Some(components) = &bom.components {
        for component in components {
            graph.add_node(
                component.crate_id(),
                CrateNode {
                    name: component.name.clone(),
                    version: component.version_str().to_string(),
                    is_workspace_member: false,
                },
            );
        }
    }

    // Add dependency edges
    if let Some(dependencies) = &bom.dependencies {
        for dep in dependencies {
            if let Some(targets) = &dep.depends_on {
                for target in targets {
                    graph.add_edge(&dep.dep_ref, target.clone());
                }
            }
        }
    }

    Ok(graph)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_CDX: &str = r#"{
        "bomFormat": "CycloneDX",
        "specVersion": "1.4",
        "version": 1,
        "metadata": {
            "component": {
                "type": "application",
                "name": "my-app",
                "version": "0.1.0",
                "bom-ref": "my-app@0.1.0"
            }
        },
        "components": [
            {
                "type": "library",
                "name": "serde",
                "version": "1.0.188",
                "bom-ref": "serde@1.0.188"
            },
            {
                "type": "library",
                "name": "tokio",
                "version": "1.32.0",
                "bom-ref": "tokio@1.32.0"
            }
        ],
        "dependencies": [
            {
                "ref": "my-app@0.1.0",
                "dependsOn": ["serde@1.0.188", "tokio@1.32.0"]
            },
            {
                "ref": "serde@1.0.188",
                "dependsOn": []
            }
        ]
    }"#;

    #[test]
    fn test_parse_valid_cyclonedx() {
        let graph = parse(SAMPLE_CDX).unwrap();
        assert_eq!(graph.node_count(), 3);
    }

    #[test]
    fn test_workspace_member_detected() {
        let graph = parse(SAMPLE_CDX).unwrap();
        let users = graph.find_users("serde");
        assert_eq!(users.len(), 1);
        assert_eq!(users[0].name, "my-app");
        assert!(users[0].is_workspace_member);
    }

    #[test]
    fn test_dependency_edges() {
        let graph = parse(SAMPLE_CDX).unwrap();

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
        assert!(err.to_string().contains("failed to parse CycloneDX"));
    }

    #[test]
    fn test_parse_no_metadata() {
        let content = r#"{
            "bomFormat": "CycloneDX",
            "specVersion": "1.4",
            "version": 1,
            "components": [
                {
                    "type": "library",
                    "name": "serde",
                    "version": "1.0.0",
                    "bom-ref": "serde@1.0.0"
                }
            ],
            "dependencies": []
        }"#;

        let graph = parse(content).unwrap();
        assert_eq!(graph.node_count(), 1);

        // No workspace members without metadata.component
        let users = graph.find_users("serde");
        assert!(users.is_empty());
    }

    #[test]
    fn test_parse_no_components() {
        let content = r#"{
            "bomFormat": "CycloneDX",
            "specVersion": "1.4",
            "version": 1,
            "metadata": {
                "component": {
                    "type": "application",
                    "name": "app",
                    "version": "1.0.0",
                    "bom-ref": "app@1.0.0"
                }
            }
        }"#;

        let graph = parse(content).unwrap();
        assert_eq!(graph.node_count(), 1);
    }

    #[test]
    fn test_parse_no_dependencies() {
        let content = r#"{
            "bomFormat": "CycloneDX",
            "specVersion": "1.4",
            "version": 1,
            "metadata": {
                "component": {
                    "type": "application",
                    "name": "app",
                    "version": "1.0.0",
                    "bom-ref": "app@1.0.0"
                }
            },
            "components": [
                {
                    "type": "library",
                    "name": "serde",
                    "version": "1.0.0",
                    "bom-ref": "serde@1.0.0"
                }
            ]
        }"#;

        let graph = parse(content).unwrap();
        assert_eq!(graph.node_count(), 2);

        // No dependency edges, so app shouldn't show as user of serde
        let users = graph.find_users("serde");
        assert!(users.is_empty());
    }

    #[test]
    fn test_parse_missing_version() {
        let content = r#"{
            "bomFormat": "CycloneDX",
            "specVersion": "1.4",
            "version": 1,
            "metadata": {
                "component": {
                    "type": "application",
                    "name": "app",
                    "bom-ref": "app@0.0.0"
                }
            },
            "components": [],
            "dependencies": []
        }"#;

        let graph = parse(content).unwrap();
        assert_eq!(graph.node_count(), 1);
    }

    #[test]
    fn test_parse_missing_bom_ref() {
        let content = r#"{
            "bomFormat": "CycloneDX",
            "specVersion": "1.4",
            "version": 1,
            "metadata": {
                "component": {
                    "type": "application",
                    "name": "app",
                    "version": "1.0.0"
                }
            },
            "components": [],
            "dependencies": []
        }"#;

        let graph = parse(content).unwrap();
        // Should generate bom-ref from name@version
        assert_eq!(graph.node_count(), 1);
    }

    #[test]
    fn test_parse_transitive_deps() {
        let content = r#"{
            "bomFormat": "CycloneDX",
            "specVersion": "1.4",
            "version": 1,
            "metadata": {
                "component": {
                    "type": "application",
                    "name": "app",
                    "version": "1.0.0",
                    "bom-ref": "app@1.0.0"
                }
            },
            "components": [
                {
                    "type": "library",
                    "name": "mid",
                    "version": "1.0.0",
                    "bom-ref": "mid@1.0.0"
                },
                {
                    "type": "library",
                    "name": "leaf",
                    "version": "1.0.0",
                    "bom-ref": "leaf@1.0.0"
                }
            ],
            "dependencies": [
                {
                    "ref": "app@1.0.0",
                    "dependsOn": ["mid@1.0.0"]
                },
                {
                    "ref": "mid@1.0.0",
                    "dependsOn": ["leaf@1.0.0"]
                }
            ]
        }"#;

        let graph = parse(content).unwrap();
        let users = graph.find_users("leaf");
        assert_eq!(users.len(), 1);
        assert_eq!(users[0].name, "app");
        assert_eq!(users[0].children[0].name, "mid");
        assert_eq!(users[0].children[0].children[0].name, "leaf");
    }

    #[test]
    fn test_parse_deps_without_depends_on() {
        let content = r#"{
            "bomFormat": "CycloneDX",
            "specVersion": "1.4",
            "version": 1,
            "metadata": {
                "component": {
                    "type": "application",
                    "name": "app",
                    "version": "1.0.0",
                    "bom-ref": "app@1.0.0"
                }
            },
            "components": [],
            "dependencies": [
                {
                    "ref": "app@1.0.0"
                }
            ]
        }"#;

        let graph = parse(content).unwrap();
        assert_eq!(graph.node_count(), 1);
    }

    #[test]
    fn test_component_crate_id_with_bom_ref() {
        let comp = CdxComponent {
            name: "test".into(),
            version: Some("1.0.0".into()),
            bom_ref: Some("custom-ref".into()),
        };
        assert_eq!(comp.crate_id(), "custom-ref");
    }

    #[test]
    fn test_component_crate_id_without_bom_ref() {
        let comp = CdxComponent {
            name: "test".into(),
            version: Some("1.0.0".into()),
            bom_ref: None,
        };
        assert_eq!(comp.crate_id(), "test@1.0.0");
    }

    #[test]
    fn test_component_version_str_with_version() {
        let comp = CdxComponent {
            name: "test".into(),
            version: Some("2.0.0".into()),
            bom_ref: None,
        };
        assert_eq!(comp.version_str(), "2.0.0");
    }

    #[test]
    fn test_component_version_str_without_version() {
        let comp = CdxComponent {
            name: "test".into(),
            version: None,
            bom_ref: None,
        };
        assert_eq!(comp.version_str(), "0.0.0");
    }

    #[test]
    fn test_parse_metadata_without_component() {
        let content = r#"{
            "bomFormat": "CycloneDX",
            "specVersion": "1.4",
            "version": 1,
            "metadata": {},
            "components": [],
            "dependencies": []
        }"#;

        let graph = parse(content).unwrap();
        assert_eq!(graph.node_count(), 0);
    }
}
