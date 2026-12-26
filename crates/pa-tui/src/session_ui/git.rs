//! The attached session's git label: the cwd's branch read on a blocking worker by the
//! activity poll, delivered back to the run loop, and folded into the tray.

use super::{AgentView, SessionUi};
use crate::git_branch::{read_git_label, GitLabel};

/// One background git-label read for the attached session: `session` names the attach it was
/// issued for (a late read from the previous session never repaints the tray) and `label` is
/// `None` outside a repository.
pub(crate) struct GitUpdate {
    pub session: String,
    pub label: Option<GitLabel>,
}

impl SessionUi {
    /// Ask a blocking worker for the attached session's git label. The read never blocks the
    /// loop: the update lands on `git_updates` and the run loop folds it in.
    pub(crate) fn spawn_git_refresh(&mut self) {
        if self.session_closed {
            return;
        }
        let cwd = self.session_cwd.clone();
        let session = self.active_session_id.clone();
        let tx = self.git_updates.clone();
        tokio::spawn(async move {
            let label = tokio::task::spawn_blocking(move || read_git_label(&cwd))
                .await
                .ok()
                .flatten();
            let _ = tx.send(GitUpdate { session, label });
        });
    }

    /// Fold a landed git label into the tray: a read from another attach is dropped, and an
    /// unchanged label leaves the frame clean.
    pub(crate) fn apply_git_update(&mut self, update: GitUpdate, view: &mut AgentView) {
        if update.session != self.active_session_id {
            return;
        }
        let label = update.label.map(|label| label.text().to_string());
        if view.chrome.git_branch != label {
            view.chrome.git_branch = label;
            self.dirty = true;
        }
    }
}
