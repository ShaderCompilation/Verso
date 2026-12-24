//! A search in the book as every reader runs it: the query, the hits so far
//! and how far the book thread got. Hits arrive in bounded batches from the
//! book thread; only the reply for the current request ID and layout
//! generation is accepted. A relayout or an interruption (sleep) leaves the
//! results stale until search is used again, which runs the query again:
//! results come back in the same order, so the app's place in them (the
//! opened hit, a list page) stays meaningful.
use crate::document::{
    SearchBatch, SearchHit, SearchStatus,
    thread::{Command, SearchRequest, Worker},
};

#[derive(Default)]
pub struct Search {
    /// The query, whitespace collapsed.
    pub query: String,
    request: Option<SearchRequest>,
    next_id: u64,
    pub hits: Vec<SearchHit>,
    /// None before the first search.
    pub status: Option<SearchStatus>,
    pub searched_pages: usize,
    pub pages: usize,
    /// The book thread's error, which ends the search.
    pub error: Option<String>,
    /// Cancelled before finishing (sleep); resumed when search is used again.
    interrupted: bool,
}

impl Search {
    /// Starts a new query from the beginning of the book.
    pub fn start(&mut self, query: &str, generation: u64, worker: &Worker) {
        self.query = query.split_whitespace().collect::<Vec<_>>().join(" ");
        self.hits.clear();
        self.error = None;
        self.searched_pages = 0;
        self.interrupted = false;
        if self.query.is_empty() {
            self.request = None;
            self.status = None;
            worker.send(Command::CancelSearch);
            return;
        }
        self.next_id += 1;
        let request = SearchRequest { generation, id: self.next_id };
        self.request = Some(request);
        self.status = Some(SearchStatus::Searching);
        worker.send(Command::Search { request, query: self.query.clone() });
    }

    /// Runs the query again after a relayout or interruption.
    pub fn refresh(&mut self, generation: u64, worker: &Worker) {
        if self.request.is_none() || !self.interrupted && !self.stale(generation) {
            return;
        }
        self.refresh_after_layout(generation, worker);
    }

    /// A search queued during layout debounce can be dropped by the worker
    /// before it receives `Layout`. Reissue after that command is queued.
    pub fn refresh_after_layout(&mut self, generation: u64, worker: &Worker) {
        if self.request.is_none() {
            return;
        }
        let query = self.query.clone();
        self.start(&query, generation, worker);
    }

    /// The results belong to another layout than `generation`.
    pub fn stale(&self, generation: u64) -> bool {
        self.request.is_some_and(|r| r.generation != generation)
    }

    pub fn running(&self) -> bool {
        self.status == Some(SearchStatus::Searching) && !self.interrupted
    }

    pub fn cancel(&mut self, worker: &Worker) {
        if self.running() {
            worker.send(Command::CancelSearch);
            self.interrupted = true;
        }
    }

    /// Clears query, hits and status without resetting `next_id`, so late
    /// replies from an earlier search in the same generation never match a
    /// new search.
    pub fn clear(&mut self) {
        self.query.clear();
        self.request = None;
        self.hits.clear();
        self.status = None;
        self.searched_pages = 0;
        self.pages = 0;
        self.error = None;
        self.interrupted = false;
    }

    /// True when the reply belongs to the current request.
    pub fn receive(&mut self, request: SearchRequest, result: Result<SearchBatch, String>) -> bool {
        if self.request != Some(request) || self.interrupted {
            return false;
        }
        match result {
            Ok(batch) => {
                self.hits.extend(batch.hits);
                self.searched_pages = batch.searched_pages;
                self.pages = batch.pages;
                self.status = Some(batch.status);
            }
            Err(message) => {
                log::warn!("search: {message}");
                self.error = Some(message);
                self.status = Some(SearchStatus::Finished);
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::{Position, TextRange};

    fn hit() -> SearchHit {
        SearchHit {
            range: TextRange { start: Position("s".into()), end: Position("e".into()) },
            page: 3,
            before: String::new(),
            matched: "Ada".into(),
            after: String::new(),
            boxes: Vec::new(),
            offset: None,
        }
    }

    #[test]
    fn a_search_accepts_only_current_replies_and_refreshes_stale_layouts() {
        let (worker, commands) = Worker::recording_stub();
        let mut search = Search::default();
        search.start("  Ada   Lovelace ", 4, &worker);
        assert_eq!(search.query, "Ada Lovelace");
        let first = match commands.try_recv().unwrap() {
            Command::Search { request, query } => {
                assert_eq!(query, "Ada Lovelace");
                request
            }
            _ => panic!("expected a search"),
        };
        let batch = |n: usize, status| SearchBatch {
            hits: (0..n).map(|_| hit()).collect(),
            searched_pages: 5,
            pages: 10,
            status,
        };
        assert!(search.receive(first, Ok(batch(2, SearchStatus::Searching))));
        assert_eq!((search.hits.len(), search.searched_pages, search.pages), (2, 5, 10));
        search.start("other", 4, &worker);
        assert!(!search.receive(first, Ok(batch(3, SearchStatus::Finished))), "obsolete request");
        assert!(search.hits.is_empty());
        let second = match commands.try_recv().unwrap() {
            Command::Search { request, .. } => request,
            _ => panic!("expected a search"),
        };
        assert!(second.id > first.id);
        search.cancel(&worker);
        assert!(matches!(commands.try_recv(), Ok(Command::CancelSearch)));
        assert!(!search.receive(second, Ok(batch(1, SearchStatus::Finished))), "cancelled before sleep");
        // Using search again resumes an interrupted or relaid-out search.
        search.refresh(4, &worker);
        let third = match commands.try_recv().unwrap() {
            Command::Search { request, .. } => request,
            _ => panic!("expected a resumed search"),
        };
        assert!(search.receive(third, Ok(batch(1, SearchStatus::Finished))));
        assert_eq!(search.status, Some(SearchStatus::Finished));
        search.refresh(4, &worker);
        assert!(commands.try_recv().is_err(), "fresh results are kept");
        search.refresh(5, &worker);
        assert!(matches!(
            commands.try_recv(),
            Ok(Command::Search { request: SearchRequest { generation: 5, .. }, .. })
        ));
        assert!(search.stale(4) && !search.stale(5));
        search.start("   ", 5, &worker);
        assert!(matches!(commands.try_recv(), Ok(Command::CancelSearch)));
        assert_eq!(search.status, None);
    }
}
