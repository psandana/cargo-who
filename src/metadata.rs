// Copyright (c) Microsoft Corporation.
// Licensed under the MIT License.

//! Build dependency graph from `cargo metadata`.
//!
//! Uses the `cargo_metadata` crate to run `cargo metadata` and parse
//! the resolved dependency graph into our internal representation.

use std::collections::HashMap;
use std::path::Path;

use cargo_metadata::{Metadata, MetadataCommand};

use crate::error::WhoError;
use crate::graph::{make_crate_id, CrateNode, DependencyGraph};

/// Builds a dependency graph by running `cargo metadata`.
///
/// # Errors
///
/// Returns `WhoError::Metadata` if `cargo metadata` fails to execute.
pub fn build_graph(manifest_path: &Path) -> Result<DependencyGraph, WhoError> {
    let metadata = MetadataCommand::new()
        .manifest_path(manifest_path)
        .exec()
        .map_err(WhoError::Metadata)?;

    Ok(graph_from_metadata(&metadata))
}

/// Converts parsed cargo metadata into a [`DependencyGraph`].
///
/// Extracts packages and dependency relationships from the metadata's
/// resolve graph, marking workspace members appropriately.
#[must_use]
pub fn graph_from_metadata(metadata: &Metadata) -> DependencyGraph {
    let mut graph = DependencyGraph::new();

    let workspace_members: std::collections::HashSet<&cargo_metadata::PackageId> =
        metadata.workspace_members.iter().collect();

    // Build a map from PackageId to our CrateId
    let id_map: HashMap<&cargo_metadata::PackageId, String> = metadata
        .packages
        .iter()
        .map(|pkg| (&pkg.id, make_crate_id(&pkg.name, &pkg.version.to_string())))
        .collect();

    // Add all packages as nodes
    for pkg in &metadata.packages {
        let crate_id = make_crate_id(&pkg.name, &pkg.version.to_string());
        let is_ws_member = workspace_members.contains(&pkg.id);

        graph.add_node(
            crate_id,
            CrateNode {
                name: pkg.name.clone(),
                version: pkg.version.to_string(),
                is_workspace_member: is_ws_member,
            },
        );
    }

    // Add edges from the resolve graph
    if let Some(resolve) = &metadata.resolve {
        for node in &resolve.nodes {
            let Some(from_crate_id) = id_map.get(&node.id) else {
                continue;
            };

            for dep in &node.deps {
                if let Some(to_crate_id) = id_map.get(&dep.pkg) {
                    graph.add_edge(from_crate_id, to_crate_id.clone());
                }
            }
        }
    }

    graph
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_build_graph_nonexistent_manifest() {
        let result = build_graph(Path::new("/nonexistent/Cargo.toml"));
        assert!(result.is_err());
    }
}
