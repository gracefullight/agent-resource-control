//! The canonical identity of a candidate, stored in the ledger's
//! `canonical_file_identity` (SRS 12.14 condition 4, SWP-012): its
//! registered root, its repository and every member directory, each with
//! the `(device, inode)` read at scan time. Revalidation and the restart
//! verifier compare the filesystem against it; any difference means the
//! path changed and nothing is deleted.
use serde::{Deserialize, Serialize};
use std::{fs, os::unix::fs::MetadataExt, path::Path};

/// One directory and the `lstat` identity it had when it was found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Node {
    pub(crate) path: String,
    pub(crate) device: u64,
    pub(crate) inode: u64,
}

/// What a node looks like now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NodeState {
    /// The same real directory at the same canonical path.
    Same,
    /// Nothing is at the path any more.
    Gone,
    /// A symlink, another inode, another device, or a path that no longer
    /// resolves to itself.
    Changed,
}

impl Node {
    pub(crate) fn state(&self) -> NodeState {
        let path = Path::new(&self.path);
        let metadata = match fs::symlink_metadata(path) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                // Gone only when the parent chain is itself unchanged.
                return match path.parent().map(fs::canonicalize) {
                    Some(Ok(parent)) if Some(parent.as_path()) == path.parent() => NodeState::Gone,
                    _ => NodeState::Changed,
                };
            }
            Err(_) => return NodeState::Changed,
        };
        let same = metadata.file_type().is_dir()
            && metadata.dev() == self.device
            && metadata.ino() == self.inode
            && fs::canonicalize(path).is_ok_and(|canonical| canonical == path);
        if same {
            NodeState::Same
        } else {
            NodeState::Changed
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct GroupIdentity {
    pub(crate) version: u32,
    pub(crate) root: Node,
    pub(crate) repository: String,
    /// The primary member first; deleted together or not at all.
    pub(crate) members: Vec<Node>,
}

pub(crate) const VERSION: u32 = 1;

impl GroupIdentity {
    pub(crate) fn encode(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }
    pub(crate) fn decode(text: &str) -> Option<Self> {
        let identity: Self = serde_json::from_str(text).ok()?;
        let root = Path::new(&identity.root.path);
        let repository = Path::new(&identity.repository);
        (identity.version == VERSION
            && !identity.members.is_empty()
            && root.is_absolute()
            && repository.starts_with(root)
            && identity.members.iter().all(|member| {
                let path = Path::new(&member.path);
                path != repository && path.starts_with(repository)
            }))
        .then_some(identity)
    }
    /// The root and every member unchanged, and every member on the root's
    /// filesystem.
    pub(crate) fn intact(&self) -> bool {
        self.root.state() == NodeState::Same
            && self.members.iter().all(|member| {
                member.device == self.root.device && member.state() == NodeState::Same
            })
    }
}
