//! Where MTX's data lives at run time.
//!
//! Snapshots and scenarios are MTX's files. MTX has no licence file and this repository is
//! public, so none of them is copied here: they are read from a checkout of MTX at the pinned
//! revision, named by `BOTSHOT_MTX_ROOT`, or else from the checkout cargo made when it fetched
//! the pin.

use std::path::{Path, PathBuf};

use crate::MTX_REV;

use super::catalog::CATALOG;

/// The variable naming a checkout of MTX at [`MTX_REV`].
pub const MTX_ROOT_VAR: &str = "BOTSHOT_MTX_ROOT";

/// A checkout of MTX holding every file the catalogue reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MtxData {
    root: PathBuf,
}

/// MTX's data could not be found, or a file the catalogue needs is missing from it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataError(pub String);

impl std::fmt::Display for DataError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for DataError {}

impl MtxData {
    /// `BOTSHOT_MTX_ROOT` if it is set, otherwise cargo's own checkout of the pinned revision.
    pub fn locate() -> Result<Self, DataError> {
        if let Some(root) = std::env::var_os(MTX_ROOT_VAR) {
            return Self::at(Path::new(&root));
        }
        let Some(checkouts) = cargo_home().map(|home| home.join("git/checkouts")) else {
            return Err(DataError(format!(
                "{MTX_ROOT_VAR} is not set and there is no cargo home to look in"
            )));
        };
        // Cargo names a checkout after the first seven characters of its revision, under a
        // directory per repository URL hash.
        let short = &MTX_REV[..7];
        let found = std::fs::read_dir(&checkouts)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|entry| {
                entry
                    .file_name()
                    .to_string_lossy()
                    .starts_with("machine-trading-")
            })
            .map(|entry| entry.path().join(short))
            .find(|path| path.is_dir());
        match found {
            Some(root) => Self::at(&root),
            None => Err(DataError(format!(
                "{MTX_ROOT_VAR} is not set and cargo has no checkout of MTX at {short} under {}",
                checkouts.display()
            ))),
        }
    }

    /// The checkout at `root`, once every file the catalogue reads is found in it.
    pub fn at(root: &Path) -> Result<Self, DataError> {
        let data = Self {
            root: root.to_path_buf(),
        };
        for entry in CATALOG {
            for path in [data.scenario(entry.scenario), data.snapshot(entry.snapshot)] {
                if !path.exists() {
                    return Err(DataError(format!(
                        "{} is not a checkout of MTX at {MTX_REV}: {} is missing",
                        root.display(),
                        path.display()
                    )));
                }
            }
        }
        Ok(data)
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub(crate) fn scenario(&self, relative: &str) -> PathBuf {
        self.root.join(relative)
    }

    pub(crate) fn snapshot(&self, name: &str) -> PathBuf {
        self.root.join("snapshots").join(name)
    }
}

fn cargo_home() -> Option<PathBuf> {
    std::env::var_os("CARGO_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".cargo")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_directory_without_mtx_files_is_refused_with_the_missing_path() {
        let empty = std::env::temp_dir().join(format!("botshot-no-mtx-{}", std::process::id()));
        std::fs::create_dir_all(&empty).unwrap();
        let error = MtxData::at(&empty).unwrap_err();
        std::fs::remove_dir_all(&empty).unwrap();
        assert!(error.0.contains("is missing"), "{error}");
        assert!(error.0.contains(CATALOG[0].scenario), "{error}");
    }
}
