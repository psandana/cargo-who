// Copyright (c) Microsoft Corporation.
// Licensed under the MIT License.

//! Dependency graph data structure and algorithms.
//!
//! Provides a directed graph of crate dependencies with algorithms
//! to find which workspace members use a target dependency and build
//! pruned dependency trees showing the paths.

use std::collections::{HashMap, HashSet, VecDeque};

/// Unique identifier for a crate in the dependency graph.
///
/// Format: `name@version` (e.g., `serde@1.0.188`).
pub type CrateId = String;

/// Creates a crate identifier from name and version.
#[must_use]
pub fn make_crate_id(name: &str, version: &str) -> CrateId {
    format!("{name}@{version}")
}

/// Information about a crate node in the dependency graph.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CrateNode {
    /// The crate name.
    pub name: String,
    /// The crate version string.
    pub version: String,
    /// Whether this crate is a workspace member (local crate).
    pub is_workspace_member: bool,
}

/// A dependency graph of crates.
///
/// Stores crate nodes and directed edges representing dependency relationships.
#[derive(Debug, Clone, Default)]
pub struct DependencyGraph {
    nodes: HashMap<CrateId, CrateNode>,
    edges: HashMap<CrateId, Vec<CrateId>>,
}

/// A tree node representing dependency paths to a target crate.
///
/// Used for display purposes to show the pruned dependency tree
/// from a workspace member to the target dependency.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DepTree {
    /// The crate name.
    pub name: String,
    /// The crate version string.
    pub version: String,
    /// Whether this node is the target dependency being searched for.
    pub is_target: bool,
    /// Whether this node is a workspace member.
    pub is_workspace_member: bool,
    /// Child dependencies that lead to the target.
    pub children: Vec<DepTree>,
}

impl DependencyGraph {
    /// Creates a new empty dependency graph.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a crate node to the graph.
    pub fn add_node(&mut self, id: CrateId, node: CrateNode) {
        self.nodes.insert(id, node);
    }

    /// Adds a dependency edge from one crate to another.
    pub fn add_edge(&mut self, from: &CrateId, to: CrateId) {
        self.edges.entry(from.clone()).or_default().push(to);
    }

    /// Returns the number of nodes in the graph.
    #[must_use]
    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    /// Finds all workspace members that depend on the given dependency name.
    ///
    /// Returns a list of pruned dependency trees showing paths from each
    /// workspace member to the target dependency. Results are sorted by
    /// crate name for deterministic output.
    #[must_use]
    pub fn find_users(&self, target_name: &str) -> Vec<DepTree> {
        let reachable = self.nodes_reaching_target(target_name);

        let mut results: Vec<DepTree> = self
            .nodes
            .iter()
            .filter(|(id, node)| node.is_workspace_member && reachable.contains(id.as_str()))
            .filter_map(|(id, _)| {
                self.build_pruned_tree(id, &reachable, target_name, &mut HashSet::new())
            })
            .collect();

        results.sort_by(|a, b| a.name.cmp(&b.name));
        results
    }

    /// Finds all node IDs that can transitively reach any node with the given name.
    ///
    /// Uses BFS from target nodes along reverse edges to find all ancestors.
    fn nodes_reaching_target(&self, target_name: &str) -> HashSet<String> {
        // Build reverse edge map
        let mut reverse_edges: HashMap<&str, Vec<&str>> = HashMap::new();
        for (from, tos) in &self.edges {
            for to in tos {
                reverse_edges
                    .entry(to.as_str())
                    .or_default()
                    .push(from.as_str());
            }
        }

        // Collect all target node IDs
        let targets: Vec<&str> = self
            .nodes
            .iter()
            .filter(|(_, node)| node.name == target_name)
            .map(|(id, _)| id.as_str())
            .collect();

        // BFS from targets using reverse edges
        let mut reachable: HashSet<String> = HashSet::new();
        let mut queue: VecDeque<&str> = targets.into_iter().collect();

        while let Some(node_id) = queue.pop_front() {
            if reachable.insert(node_id.to_owned()) {
                if let Some(parents) = reverse_edges.get(node_id) {
                    for parent in parents {
                        if !reachable.contains(*parent) {
                            queue.push_back(parent);
                        }
                    }
                }
            }
        }

        reachable
    }

    /// Builds a pruned dependency tree showing only paths to the target.
    ///
    /// Recursively traverses the dependency graph, keeping only branches
    /// that lead to the target dependency. Uses a visited set to prevent cycles.
    fn build_pruned_tree(
        &self,
        node_id: &str,
        reachable: &HashSet<String>,
        target_name: &str,
        visited: &mut HashSet<String>,
    ) -> Option<DepTree> {
        if !reachable.contains(node_id) {
            return None;
        }

        // Prevent cycles
        if !visited.insert(node_id.to_owned()) {
            return None;
        }

        let node = self.nodes.get(node_id)?;
        let is_target = node.name == target_name;

        let children = if is_target {
            Vec::new()
        } else {
            self.edges
                .get(node_id)
                .map(|deps| {
                    deps.iter()
                        .filter_map(|dep_id| {
                            self.build_pruned_tree(dep_id, reachable, target_name, visited)
                        })
                        .collect()
                })
                .unwrap_or_default()
        };

        visited.remove(node_id);

        Some(DepTree {
            name: node.name.clone(),
            version: node.version.clone(),
            is_target,
            is_workspace_member: node.is_workspace_member,
            children,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Creates a sample dependency graph for testing.
    ///
    /// Structure:
    /// - my-app@0.1.0 (workspace) -> serde@1.0.188, reqwest@0.11.20, tokio@1.32.0
    /// - my-lib@0.2.0 (workspace) -> serde@1.0.188
    /// - reqwest@0.11.20 -> serde@1.0.188, tokio@1.32.0
    fn sample_graph() -> DependencyGraph {
        let mut graph = DependencyGraph::new();

        // Workspace members
        graph.add_node(
            "my-app@0.1.0".into(),
            CrateNode {
                name: "my-app".into(),
                version: "0.1.0".into(),
                is_workspace_member: true,
            },
        );
        graph.add_node(
            "my-lib@0.2.0".into(),
            CrateNode {
                name: "my-lib".into(),
                version: "0.2.0".into(),
                is_workspace_member: true,
            },
        );

        // External dependencies
        graph.add_node(
            "serde@1.0.188".into(),
            CrateNode {
                name: "serde".into(),
                version: "1.0.188".into(),
                is_workspace_member: false,
            },
        );
        graph.add_node(
            "reqwest@0.11.20".into(),
            CrateNode {
                name: "reqwest".into(),
                version: "0.11.20".into(),
                is_workspace_member: false,
            },
        );
        graph.add_node(
            "tokio@1.32.0".into(),
            CrateNode {
                name: "tokio".into(),
                version: "1.32.0".into(),
                is_workspace_member: false,
            },
        );

        // my-app dependencies
        graph.add_edge(&"my-app@0.1.0".into(), "serde@1.0.188".into());
        graph.add_edge(&"my-app@0.1.0".into(), "reqwest@0.11.20".into());
        graph.add_edge(&"my-app@0.1.0".into(), "tokio@1.32.0".into());

        // reqwest dependencies
        graph.add_edge(&"reqwest@0.11.20".into(), "serde@1.0.188".into());
        graph.add_edge(&"reqwest@0.11.20".into(), "tokio@1.32.0".into());

        // my-lib dependencies
        graph.add_edge(&"my-lib@0.2.0".into(), "serde@1.0.188".into());

        graph
    }

    #[test]
    fn test_make_crate_id() {
        assert_eq!(make_crate_id("serde", "1.0.188"), "serde@1.0.188");
        assert_eq!(make_crate_id("my-app", "0.1.0"), "my-app@0.1.0");
    }

    #[test]
    fn test_new_graph_is_empty() {
        let graph = DependencyGraph::new();
        assert_eq!(graph.node_count(), 0);
    }

    #[test]
    fn test_default_graph_is_empty() {
        let graph = DependencyGraph::default();
        assert_eq!(graph.node_count(), 0);
    }

    #[test]
    fn test_add_node() {
        let mut graph = DependencyGraph::new();
        graph.add_node(
            "test@1.0.0".into(),
            CrateNode {
                name: "test".into(),
                version: "1.0.0".into(),
                is_workspace_member: false,
            },
        );
        assert_eq!(graph.node_count(), 1);
    }

    #[test]
    fn test_node_count() {
        let graph = sample_graph();
        assert_eq!(graph.node_count(), 5);
    }

    #[test]
    fn test_find_users_serde() {
        let graph = sample_graph();
        let results = graph.find_users("serde");

        assert_eq!(results.len(), 2);
        // Results are sorted by name
        assert_eq!(results[0].name, "my-app");
        assert_eq!(results[1].name, "my-lib");
    }

    #[test]
    fn test_find_users_tokio() {
        let graph = sample_graph();
        let results = graph.find_users("tokio");

        // Only my-app directly/transitively depends on tokio
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].name, "my-app");
    }

    #[test]
    fn test_find_users_no_match() {
        let graph = sample_graph();
        let results = graph.find_users("nonexistent");
        assert!(results.is_empty());
    }

    #[test]
    fn test_find_users_empty_graph() {
        let graph = DependencyGraph::new();
        let results = graph.find_users("anything");
        assert!(results.is_empty());
    }

    #[test]
    fn test_pruned_tree_direct_dependency() {
        let graph = sample_graph();
        let results = graph.find_users("serde");

        // my-lib should have exactly one child: serde (direct dep)
        let my_lib = &results[1];
        assert_eq!(my_lib.name, "my-lib");
        assert_eq!(my_lib.children.len(), 1);
        assert_eq!(my_lib.children[0].name, "serde");
        assert!(my_lib.children[0].is_target);
        assert!(my_lib.children[0].children.is_empty());
    }

    #[test]
    fn test_pruned_tree_transitive_dependency() {
        let graph = sample_graph();
        let results = graph.find_users("serde");

        // my-app should have serde (direct) and reqwest -> serde (transitive)
        let my_app = &results[0];
        assert_eq!(my_app.name, "my-app");
        assert_eq!(my_app.children.len(), 2);

        // Check for direct serde dependency
        let serde_direct = my_app.children.iter().find(|c| c.name == "serde");
        assert!(serde_direct.is_some());
        assert!(serde_direct.unwrap().is_target);

        // Check for reqwest -> serde
        let reqwest = my_app.children.iter().find(|c| c.name == "reqwest");
        assert!(reqwest.is_some());
        let reqwest = reqwest.unwrap();
        assert!(!reqwest.is_target);
        assert_eq!(reqwest.children.len(), 1);
        assert_eq!(reqwest.children[0].name, "serde");
        assert!(reqwest.children[0].is_target);
    }

    #[test]
    fn test_pruned_tree_excludes_irrelevant_branches() {
        let graph = sample_graph();
        let results = graph.find_users("serde");

        let my_app = &results[0];

        // tokio should NOT appear as a child when searching for serde
        let has_tokio = my_app.children.iter().any(|c| c.name == "tokio");
        assert!(!has_tokio);
    }

    #[test]
    fn test_pruned_tree_tokio_shows_direct_and_transitive() {
        let graph = sample_graph();
        let results = graph.find_users("tokio");

        let my_app = &results[0];
        // my-app -> tokio (direct) and my-app -> reqwest -> tokio (transitive)
        assert_eq!(my_app.children.len(), 2);

        let tokio_direct = my_app.children.iter().find(|c| c.name == "tokio");
        assert!(tokio_direct.is_some());
        assert!(tokio_direct.unwrap().is_target);

        let reqwest = my_app.children.iter().find(|c| c.name == "reqwest");
        assert!(reqwest.is_some());
        assert_eq!(reqwest.unwrap().children.len(), 1);
        assert_eq!(reqwest.unwrap().children[0].name, "tokio");
    }

    #[test]
    fn test_workspace_member_flag() {
        let graph = sample_graph();
        let results = graph.find_users("serde");

        assert!(results[0].is_workspace_member);
        assert!(!results[0].children[0].is_workspace_member);
    }

    #[test]
    fn test_multiple_versions_of_same_dep() {
        let mut graph = DependencyGraph::new();

        graph.add_node(
            "app@1.0.0".into(),
            CrateNode {
                name: "app".into(),
                version: "1.0.0".into(),
                is_workspace_member: true,
            },
        );
        graph.add_node(
            "serde@1.0.0".into(),
            CrateNode {
                name: "serde".into(),
                version: "1.0.0".into(),
                is_workspace_member: false,
            },
        );
        graph.add_node(
            "serde@2.0.0".into(),
            CrateNode {
                name: "serde".into(),
                version: "2.0.0".into(),
                is_workspace_member: false,
            },
        );

        graph.add_edge(&"app@1.0.0".into(), "serde@1.0.0".into());
        graph.add_edge(&"app@1.0.0".into(), "serde@2.0.0".into());

        let results = graph.find_users("serde");
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].children.len(), 2);

        let versions: Vec<&str> = results[0]
            .children
            .iter()
            .map(|c| c.version.as_str())
            .collect();
        assert!(versions.contains(&"1.0.0"));
        assert!(versions.contains(&"2.0.0"));
    }

    #[test]
    fn test_workspace_member_not_using_target() {
        let mut graph = DependencyGraph::new();

        graph.add_node(
            "app@1.0.0".into(),
            CrateNode {
                name: "app".into(),
                version: "1.0.0".into(),
                is_workspace_member: true,
            },
        );
        graph.add_node(
            "lib@1.0.0".into(),
            CrateNode {
                name: "lib".into(),
                version: "1.0.0".into(),
                is_workspace_member: true,
            },
        );
        graph.add_node(
            "serde@1.0.0".into(),
            CrateNode {
                name: "serde".into(),
                version: "1.0.0".into(),
                is_workspace_member: false,
            },
        );

        // Only app uses serde, not lib
        graph.add_edge(&"app@1.0.0".into(), "serde@1.0.0".into());

        let results = graph.find_users("serde");
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].name, "app");
    }

    #[test]
    fn test_deep_transitive_chain() {
        let mut graph = DependencyGraph::new();

        graph.add_node(
            "app@1.0.0".into(),
            CrateNode {
                name: "app".into(),
                version: "1.0.0".into(),
                is_workspace_member: true,
            },
        );
        graph.add_node(
            "a@1.0.0".into(),
            CrateNode {
                name: "a".into(),
                version: "1.0.0".into(),
                is_workspace_member: false,
            },
        );
        graph.add_node(
            "b@1.0.0".into(),
            CrateNode {
                name: "b".into(),
                version: "1.0.0".into(),
                is_workspace_member: false,
            },
        );
        graph.add_node(
            "target@1.0.0".into(),
            CrateNode {
                name: "target".into(),
                version: "1.0.0".into(),
                is_workspace_member: false,
            },
        );

        graph.add_edge(&"app@1.0.0".into(), "a@1.0.0".into());
        graph.add_edge(&"a@1.0.0".into(), "b@1.0.0".into());
        graph.add_edge(&"b@1.0.0".into(), "target@1.0.0".into());

        let results = graph.find_users("target");
        assert_eq!(results.len(), 1);

        let app = &results[0];
        assert_eq!(app.name, "app");
        assert_eq!(app.children.len(), 1);
        assert_eq!(app.children[0].name, "a");
        assert_eq!(app.children[0].children.len(), 1);
        assert_eq!(app.children[0].children[0].name, "b");
        assert_eq!(app.children[0].children[0].children.len(), 1);
        assert_eq!(app.children[0].children[0].children[0].name, "target");
        assert!(app.children[0].children[0].children[0].is_target);
    }

    #[test]
    fn test_diamond_dependency() {
        // app -> a -> target
        // app -> b -> target
        let mut graph = DependencyGraph::new();

        graph.add_node(
            "app@1.0.0".into(),
            CrateNode {
                name: "app".into(),
                version: "1.0.0".into(),
                is_workspace_member: true,
            },
        );
        graph.add_node(
            "a@1.0.0".into(),
            CrateNode {
                name: "a".into(),
                version: "1.0.0".into(),
                is_workspace_member: false,
            },
        );
        graph.add_node(
            "b@1.0.0".into(),
            CrateNode {
                name: "b".into(),
                version: "1.0.0".into(),
                is_workspace_member: false,
            },
        );
        graph.add_node(
            "target@1.0.0".into(),
            CrateNode {
                name: "target".into(),
                version: "1.0.0".into(),
                is_workspace_member: false,
            },
        );

        graph.add_edge(&"app@1.0.0".into(), "a@1.0.0".into());
        graph.add_edge(&"app@1.0.0".into(), "b@1.0.0".into());
        graph.add_edge(&"a@1.0.0".into(), "target@1.0.0".into());
        graph.add_edge(&"b@1.0.0".into(), "target@1.0.0".into());

        let results = graph.find_users("target");
        assert_eq!(results.len(), 1);

        let app = &results[0];
        assert_eq!(app.children.len(), 2);

        // Both a and b should lead to target
        for child in &app.children {
            assert_eq!(child.children.len(), 1);
            assert_eq!(child.children[0].name, "target");
            assert!(child.children[0].is_target);
        }
    }

    #[test]
    fn test_node_with_no_edges() {
        let mut graph = DependencyGraph::new();
        graph.add_node(
            "app@1.0.0".into(),
            CrateNode {
                name: "app".into(),
                version: "1.0.0".into(),
                is_workspace_member: true,
            },
        );

        let results = graph.find_users("anything");
        assert!(results.is_empty());
    }
}
