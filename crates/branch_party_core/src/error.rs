use thiserror::Error;

#[derive(Error, Debug)]
pub enum Error {
    #[error("Git error: {0}")]
    Git(#[from] git2::Error),

    #[error("Configuration error: {0}")]
    Config(String),

    #[error("YAML parsing error: {0}")]
    Yaml(#[from] serde_yaml::Error),

    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("Party '{party}' contains a cycle: {cycle}")]
    PartyCycle { party: String, cycle: String },

    #[error("Party '{party}' not found in configuration")]
    PartyNotFound { party: String },

    #[error("Branch '{branch}' not found")]
    BranchNotFound { branch: String },

    #[error("Repository is not clean, has uncommitted changes")]
    DirtyWorkingTree,

    #[error("Merge conflict in '{path}': {details}")]
    MergeConflict { path: String, details: String },

    #[error("Operation aborted by user")]
    UserAborted,

    #[error("Invalid conflict resolution strategy: {strategy}")]
    InvalidConflictStrategy { strategy: String },

    #[error("Repository not found at path: {path}")]
    RepositoryNotFound { path: String },
}

pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    pub fn config(msg: impl Into<String>) -> Self {
        Self::Config(msg.into())
    }

    pub fn party_cycle(party: impl Into<String>, cycle: impl Into<String>) -> Self {
        Self::PartyCycle {
            party: party.into(),
            cycle: cycle.into(),
        }
    }

    pub fn party_not_found(party: impl Into<String>) -> Self {
        Self::PartyNotFound {
            party: party.into(),
        }
    }

    pub fn branch_not_found(branch: impl Into<String>) -> Self {
        Self::BranchNotFound {
            branch: branch.into(),
        }
    }

    pub fn merge_conflict(path: impl Into<String>, details: impl Into<String>) -> Self {
        Self::MergeConflict {
            path: path.into(),
            details: details.into(),
        }
    }

    pub fn invalid_conflict_strategy(strategy: impl Into<String>) -> Self {
        Self::InvalidConflictStrategy {
            strategy: strategy.into(),
        }
    }

    pub fn repository_not_found(path: impl Into<String>) -> Self {
        Self::RepositoryNotFound {
            path: path.into(),
        }
    }
}