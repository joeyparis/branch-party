use crate::{Error, Result, RepoState};
use git2::{
    BranchType, Repository, StatusOptions, ObjectType, Signature,
    build::CheckoutBuilder,
};
use std::path::{Path, PathBuf};
use tracing::{debug, info, warn};

pub struct GitRepo {
    repo: Repository,
    repo_path: PathBuf,
}

impl GitRepo {
    /// Open a git repository, finding the root if needed
    pub fn open<P: AsRef<Path>>(path: P) -> Result<Self> {
        let path = path.as_ref();
        
        // Try to find the repository root
        let repo = Repository::discover(path)
            .or_else(|_| Repository::open(path))
            .map_err(|_| Error::repository_not_found(path.display().to_string()))?;
            
        let repo_path = repo.workdir()
            .ok_or_else(|| Error::config("Repository has no working directory".to_string()))?
            .to_path_buf();

        debug!("Opened git repository at: {}", repo_path.display());
        
        Ok(Self { repo, repo_path })
    }

    /// Get the repository working directory path
    pub fn path(&self) -> &Path {
        &self.repo_path
    }

    /// Get the current repository state
    pub fn get_state(&self) -> Result<RepoState> {
        let head = self.repo.head()
            .map_err(|e| Error::config(format!("Could not get HEAD: {}", e)))?;
            
        let current_branch = if head.is_branch() {
            head.shorthand().unwrap_or("HEAD").to_string()
        } else {
            format!("HEAD detached at {}", head.target().unwrap().to_string()[..8].to_string())
        };

        let commit_hash = head.target()
            .ok_or_else(|| Error::config("HEAD has no target".to_string()))?
            .to_string();

        // Check working tree status
        let mut opts = StatusOptions::new();
        opts.include_untracked(true)
            .include_ignored(false);
            
        let statuses = self.repo.statuses(Some(&mut opts))?;
        
        let is_clean = statuses.is_empty();
        let uncommitted_changes: Vec<String> = statuses
            .iter()
            .filter_map(|entry| entry.path().map(|s| s.to_string()))
            .collect();

        let branch_exists = self.branch_exists(&current_branch)?;

        Ok(RepoState::new(
            current_branch,
            is_clean,
            uncommitted_changes,
            branch_exists,
            commit_hash,
        ))
    }

    /// Check if the working tree is clean
    pub fn ensure_clean_working_tree(&self, allow_dirty: bool) -> Result<()> {
        if !allow_dirty {
            let state = self.get_state()?;
            if !state.is_clean {
                return Err(Error::DirtyWorkingTree);
            }
        }
        Ok(())
    }

    /// Get the current branch name
    pub fn current_branch(&self) -> Result<String> {
        let head = self.repo.head()?;
        if head.is_branch() {
            Ok(head.shorthand().unwrap_or("HEAD").to_string())
        } else {
            Ok("HEAD".to_string())
        }
    }

    /// Check if a branch exists (local or remote)
    pub fn branch_exists(&self, name: &str) -> Result<bool> {
        // Check local branches
        if self.repo.find_branch(name, BranchType::Local).is_ok() {
            return Ok(true);
        }

        // Check remote branches
        let branches = self.repo.branches(Some(BranchType::Remote))?;
        for branch_result in branches {
            let (branch, _) = branch_result?;
            if let Some(branch_name) = branch.name()? {
                if branch_name.ends_with(&format!("/{}", name)) {
                    return Ok(true);
                }
            }
        }

        Ok(false)
    }

    /// Get the commit ID for a branch
    pub fn get_commit_id(&self, branch_name: &str) -> Result<String> {
        // Try local branch first
        if let Ok(branch) = self.repo.find_branch(branch_name, BranchType::Local) {
            if let Some(oid) = branch.get().target() {
                return Ok(oid.to_string());
            }
        }

        // Try remote branches
        let branches = self.repo.branches(Some(BranchType::Remote))?;
        for branch_result in branches {
            let (branch, _) = branch_result?;
            if let Some(name) = branch.name()? {
                if name.ends_with(&format!("/{}", branch_name)) {
                    if let Some(oid) = branch.get().target() {
                        return Ok(oid.to_string());
                    }
                }
            }
        }

        Err(Error::branch_not_found(branch_name))
    }

    /// Checkout a branch, creating it if needed from base
    pub fn checkout_branch(&self, name: &str, create_from: Option<&str>) -> Result<()> {
        info!("Checking out branch: {}", name);

        // Try to checkout existing branch
        if let Ok(branch) = self.repo.find_branch(name, BranchType::Local) {
            let obj = branch.get().peel(ObjectType::Commit)?;
            self.repo.checkout_tree(&obj, Some(CheckoutBuilder::default().force()))?;
            self.repo.set_head(&format!("refs/heads/{}", name))?;
            debug!("Checked out existing branch: {}", name);
            return Ok(());
        }

        // Create new branch if create_from is specified
        if let Some(base_branch) = create_from {
            let base_commit = if let Ok(branch) = self.repo.find_branch(base_branch, BranchType::Local) {
                branch.get().peel_to_commit()?
            } else {
                // Try to find in remote
                let reference = self.repo.find_reference(&format!("refs/remotes/origin/{}", base_branch))?;
                reference.peel_to_commit()?
            };

            let new_branch = self.repo.branch(name, &base_commit, false)?;
            let obj = new_branch.get().peel(ObjectType::Commit)?;
            self.repo.checkout_tree(&obj, Some(CheckoutBuilder::default().force()))?;
            self.repo.set_head(&format!("refs/heads/{}", name))?;
            info!("Created and checked out new branch: {} from {}", name, base_branch);
            return Ok(());
        }

        Err(Error::branch_not_found(name))
    }

    /// Create or reset a party branch to the base branch
    pub fn create_or_reset_party_branch(&self, party_name: &str, base_branch: &str) -> Result<String> {
        let party_branch_name = format!("party/{}", party_name);
        info!("Creating/resetting party branch: {} from {}", party_branch_name, base_branch);

        // Get base commit
        let base_commit = if let Ok(branch) = self.repo.find_branch(base_branch, BranchType::Local) {
            branch.get().peel_to_commit()?
        } else {
            // Try remote
            let reference = self.repo.find_reference(&format!("refs/remotes/origin/{}", base_branch))?;
            reference.peel_to_commit()?
        };

        // Delete existing party branch if it exists
        if let Ok(mut branch) = self.repo.find_branch(&party_branch_name, BranchType::Local) {
            warn!("Deleting existing party branch: {}", party_branch_name);
            branch.delete()?;
        }

        // Create new party branch
        let party_branch = self.repo.branch(&party_branch_name, &base_commit, false)?;
        
        // Checkout the party branch
        let obj = party_branch.get().peel(ObjectType::Commit)?;
        self.repo.checkout_tree(&obj, Some(CheckoutBuilder::default().force()))?;
        self.repo.set_head(&format!("refs/heads/{}", party_branch_name))?;

        info!("Successfully created party branch: {}", party_branch_name);
        Ok(party_branch_name)
    }

    /// Merge a source branch into the current branch
    pub fn merge_branch(&self, source_branch: &str) -> Result<MergeResult> {
        info!("Merging branch: {} into current branch", source_branch);

        // Get source commit
        let source_commit = if let Ok(branch) = self.repo.find_branch(source_branch, BranchType::Local) {
            branch.get().peel_to_commit()?
        } else {
            // Try remote
            let reference = self.repo.find_reference(&format!("refs/remotes/origin/{}", source_branch))?;
            reference.peel_to_commit()?
        };

        // Get HEAD commit
        let head_commit = self.repo.head()?.peel_to_commit()?;

        // Check if it's a fast-forward merge
        let merge_base = self.repo.merge_base(head_commit.id(), source_commit.id())?;
        let is_fast_forward = merge_base == head_commit.id();

        if is_fast_forward {
            // Fast-forward merge
            debug!("Performing fast-forward merge");
            let target_oid = source_commit.id();
            let target_obj = self.repo.find_object(target_oid, None)?;
            
            self.repo.checkout_tree(&target_obj, Some(CheckoutBuilder::default().force()))?;
            self.repo.head()?.set_target(target_oid, "Fast-forward merge")?;
            
            return Ok(MergeResult::FastForward(source_commit.id().to_string()));
        }

        // Regular merge
        debug!("Performing regular merge");
        match self.perform_merge(&head_commit, &source_commit, source_branch) {
            Ok(merge_commit_oid) => Ok(MergeResult::Merged(merge_commit_oid)),
            Err(Error::MergeConflict { .. }) => {
                info!("Merge resulted in conflicts, leaving for resolution");
                Ok(MergeResult::Conflicts)
            }
            Err(e) => Err(e),
        }
    }

    fn perform_merge(&self, head_commit: &git2::Commit, source_commit: &git2::Commit, source_branch: &str) -> Result<String> {
        // Create merge index
        let merge_index = self.repo.merge_commits(head_commit, source_commit, None)?;

        if merge_index.has_conflicts() {
            // Need to write the conflicted index to the working directory for conflict resolution
            let mut repo_index = self.repo.index()?;
            
            // Clear the current index and read from the merge result
            repo_index.clear()?;
            
            // Copy entries from merge index to repo index
            for i in 0..merge_index.len() {
                if let Some(entry) = merge_index.get(i) {
                    repo_index.add(&entry)?;
                }
            }
            
            repo_index.write()?;
            return Err(Error::merge_conflict(source_branch, "Merge conflicts detected"));
        }

        // No conflicts - proceed with the merge
        // First, write the merge result to the working directory index
        let mut repo_index = self.repo.index()?;
        repo_index.clear()?;
        
        // Copy entries from merge index to repo index
        for i in 0..merge_index.len() {
            if let Some(entry) = merge_index.get(i) {
                repo_index.add(&entry)?;
            }
        }
        
        repo_index.write()?;
        
        // Write the index as a tree
        let tree_oid = repo_index.write_tree()?;
        let tree = self.repo.find_tree(tree_oid)?;

        // Create merge commit
        let signature = self.get_signature()?;
        let message = format!("Merge branch '{}' into party branch", source_branch);
        
        let commit_oid = self.repo.commit(
            Some("HEAD"),
            &signature,
            &signature,
            &message,
            &tree,
            &[head_commit, source_commit],
        )?;

        // Update working directory to match the committed tree
        let commit_obj = self.repo.find_object(commit_oid, None)?;
        self.repo.checkout_tree(&commit_obj, Some(CheckoutBuilder::default().force()))?;

        info!("Created merge commit: {}", commit_oid);
        Ok(commit_oid.to_string())
    }

    fn get_signature(&self) -> Result<Signature> {
        // Try to get signature from config
        if let (Ok(name), Ok(email)) = (
            self.repo.config()?.get_string("user.name"),
            self.repo.config()?.get_string("user.email"),
        ) {
            Ok(Signature::now(&name, &email)?)
        } else {
            // Fallback signature
            Ok(Signature::now("branch-party", "branch-party@local")?)
        }
    }

    /// Push a branch to origin
    pub fn push_branch(&self, branch_name: &str) -> Result<()> {
        info!("Pushing branch to origin: {}", branch_name);
        
        // Find the remote
        let mut remote = self.repo.find_remote("origin")
            .or_else(|_| self.repo.remote_anonymous("origin"))?;

        // Push the branch
        let refspec = format!("refs/heads/{}:refs/heads/{}", branch_name, branch_name);
        remote.push(&[&refspec], None)?;
        
        info!("Successfully pushed branch: {}", branch_name);
        Ok(())
    }

    /// Fetch from origin
    pub fn fetch(&self) -> Result<()> {
        info!("Fetching from origin");
        
        let mut remote = self.repo.find_remote("origin")
            .or_else(|_| self.repo.remote_anonymous("origin"))?;

        remote.fetch(&[] as &[&str], None, None)?;
        
        info!("Successfully fetched from origin");
        Ok(())
    }

    /// Get a list of local branches
    pub fn list_local_branches(&self) -> Result<Vec<String>> {
        let mut branches = Vec::new();
        let branch_iter = self.repo.branches(Some(BranchType::Local))?;
        
        for branch_result in branch_iter {
            let (branch, _) = branch_result?;
            if let Some(name) = branch.name()? {
                branches.push(name.to_string());
            }
        }
        
        Ok(branches)
    }

    /// Get a list of remote branches (without remotes/ prefix)
    pub fn list_remote_branches(&self) -> Result<Vec<String>> {
        let mut branches = Vec::new();
        let branch_iter = self.repo.branches(Some(BranchType::Remote))?;
        
        for branch_result in branch_iter {
            let (branch, _) = branch_result?;
            if let Some(name) = branch.name()? {
                // Remove the "origin/" prefix for cleaner display
                if let Some(short_name) = name.strip_prefix("origin/") {
                    branches.push(short_name.to_string());
                } else {
                    branches.push(name.to_string());
                }
            }
        }
        
        Ok(branches)
    }
}

#[derive(Debug)]
pub enum MergeResult {
    FastForward(String), // commit hash
    Merged(String),      // commit hash
    Conflicts,           // merge had conflicts
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    fn create_test_repo() -> (TempDir, GitRepo) {
        let temp_dir = TempDir::new().unwrap();
        let repo = Repository::init(temp_dir.path()).unwrap();
        
        // Configure the repository
        let mut config = repo.config().unwrap();
        config.set_str("user.name", "Test User").unwrap();
        config.set_str("user.email", "test@example.com").unwrap();
        
        // Create initial commit
        let signature = Signature::now("Test User", "test@example.com").unwrap();
        let tree_id = {
            let mut index = repo.index().unwrap();
            index.write_tree().unwrap()
        };
        let tree = repo.find_tree(tree_id).unwrap();
        
        repo.commit(
            Some("HEAD"),
            &signature,
            &signature,
            "Initial commit",
            &tree,
            &[],
        ).unwrap();

        let git_repo = GitRepo::open(temp_dir.path()).unwrap();
        (temp_dir, git_repo)
    }

    #[test]
    fn test_repo_creation_and_state() {
        let (_temp_dir, git_repo) = create_test_repo();
        
        let state = git_repo.get_state().unwrap();
        assert!(state.is_clean);
        assert_eq!(state.current_branch, "main");
    }

    #[test]
    fn test_branch_operations() {
        let (_temp_dir, git_repo) = create_test_repo();
        
        // Create a new branch
        git_repo.checkout_branch("test-branch", Some("main")).unwrap();
        
        let current = git_repo.current_branch().unwrap();
        assert_eq!(current, "test-branch");
        
        assert!(git_repo.branch_exists("test-branch").unwrap());
        assert!(git_repo.branch_exists("main").unwrap());
        assert!(!git_repo.branch_exists("nonexistent").unwrap());
    }
}