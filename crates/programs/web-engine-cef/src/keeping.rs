//! How what is told to a pane is kept while it does not read it. What it
//! follows in order (where a page is, what it asks, its downloads) keeps its
//! place, and once too much waits, only the last of where each page is.

use local_sockets::Keep;
use web_engine_protocol::FromEngine;

pub fn keeping(event: &FromEngine) -> Keep {
    let latest = |what: &str, page: &u64| Keep::Latest(format!("{what} {page}").into());
    let once_full = |what: &str, page: &u64| Keep::LatestOnceFull(format!("{what} {page}").into());
    match event {
        FromEngine::Pointer { page, .. } => latest("pointer", page),
        FromEngine::Tooltip { page, .. } => latest("tooltip", page),
        FromEngine::Composing { page, .. } => latest("composing", page),
        FromEngine::DownloadWentOn { id, .. } => Keep::Latest(format!("download {id}").into()),
        FromEngine::Address { page, .. } => once_full("address", page),
        FromEngine::Title { page, .. } => once_full("title", page),
        // Only that it loads again takes back that it failed.
        FromEngine::Loading { page, loading: true } | FromEngine::Failed { page, .. } => once_full("outcome", page),
        FromEngine::Loading { page, loading: false } => once_full("loaded", page),
        FromEngine::History { page, .. } => once_full("history", page),
        FromEngine::Editing { page, .. } => once_full("editing", page),
        FromEngine::Behind { .. } | FromEngine::Copied { .. } | FromEngine::Menu { .. } => Keep::UntilFull,
        // A picture waits for the one before to be read, and the rest change
        // what there is.
        FromEngine::Picture { .. }
        | FromEngine::Opened { .. }
        | FromEngine::Dialog { .. }
        | FromEngine::DialogClosed { .. }
        | FromEngine::Files { .. }
        | FromEngine::DownloadBegan { .. }
        | FromEngine::DownloadEnded { .. }
        | FromEngine::DownloadStopped { .. }
        | FromEngine::Crashed { .. }
        | FromEngine::Closed { .. } => Keep::Always,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_page_has_its_own() {
        let title = |page| keeping(&FromEngine::Title { page, title: String::new() });
        assert_eq!(title(1), Keep::LatestOnceFull("title 1".into()));
        assert_ne!(title(1), title(2));
        assert_eq!(keeping(&FromEngine::Closed { page: 1 }), Keep::Always);
        let loading = |loading| keeping(&FromEngine::Loading { page: 1, loading });
        let failed = keeping(&FromEngine::Failed { page: 1, url: String::new(), why: String::new() });
        assert_eq!(loading(true), failed);
        assert_ne!(loading(false), failed);
    }
}
