// Copyright (c) Microsoft Corporation.
// Licensed under the MIT License.

//! Error types for `cargo-who`.

use thiserror::Error;

/// Errors that can occur during `cargo-who` operation.
#[derive(Error, Debug)]
pub enum WhoError {
    /// Failed to read a file from disk.
    #[error("failed to read file: {0}")]
    Io(#[from] std::io::Error),

    /// Failed to parse an SBOM document.
    #[error("failed to parse SBOM: {0}")]
    SbomParse(String),

    /// No SBOM files were found in the project directory.
    #[error("no SBOM files found in the project directory")]
    NoSbomFound,

    /// Failed to get cargo metadata.
    #[error("failed to get cargo metadata: {0}")]
    Metadata(#[from] cargo_metadata::Error),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_io_error_display() {
        let err = WhoError::Io(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "file not found",
        ));
        assert!(err.to_string().contains("file not found"));
    }

    #[test]
    fn test_sbom_parse_error_display() {
        let err = WhoError::SbomParse("invalid JSON".into());
        assert!(err.to_string().contains("invalid JSON"));
    }

    #[test]
    fn test_no_sbom_found_display() {
        let err = WhoError::NoSbomFound;
        assert!(err.to_string().contains("no SBOM files found"));
    }
}
