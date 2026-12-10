//! The project of a folder, found or made apart from the window loop: the
//! folder may be of a disk that hangs.

use crate::connections::ConnectionId;
use serde_json::Value;
use std::sync::Arc;

/// The project of the folder that `connection` asked to open.
pub struct FolderFound {
    pub connection: ConnectionId,
    /// Of its request, if it waits for the answer.
    pub request_id: Option<Value>,
    pub project: Result<String, String>,
}

pub struct ProjectFolders {
    tell: Arc<dyn Fn(FolderFound) + Send + Sync>,
}

impl ProjectFolders {
    pub fn new(tell: impl Fn(FolderFound) + Send + Sync + 'static) -> Self {
        Self { tell: Arc::new(tell) }
    }

    /// Finds the project of `folder`, or makes it, and tells it.
    pub fn find(&self, connection: ConnectionId, request_id: Option<Value>, folder: String) {
        let tell = self.tell.clone();
        std::thread::spawn(move || {
            let project = workbench_files::project_for(&workbench_files::expand(&folder));
            tell(FolderFound { connection, request_id, project });
        });
    }
}
