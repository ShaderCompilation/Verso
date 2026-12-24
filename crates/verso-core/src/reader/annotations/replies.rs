//! Saving, and applying the service's and the book thread's replies.

use super::*;

impl Annotations {
    pub fn save(&mut self) {
        self.pending = true;
        self.changed = true;
        self.unread_saves += 1;
        self.quiet = false;
        if let Some(w) = &self.service {
            w.send(worker::Command::Save(self.collection.clone()));
        }
    }
    /// A closing reader needn't finish hashing the book; see `Worker::stop_loading`.
    pub fn stop_loading(&self) {
        if let Some(w) = &self.service {
            w.stop_loading();
        }
    }
    pub fn flush(&self) -> anyhow::Result<()> {
        if let Some(w) = &self.service {
            w.flush()?;
        }
        Ok(())
    }
    /// Applies the annotations worker's replies in order: None when there
    /// were none, else what to tell the reader.
    pub fn drain(&mut self, generation: u64, worker: &Worker) -> Option<Vec<Notice>> {
        let replies: Vec<_> = self.service.as_ref().map(|w| w.drain().collect()).unwrap_or_default();
        if replies.is_empty() {
            return None;
        }
        Some(replies.into_iter().filter_map(|reply| self.apply(reply, generation, &mut |c| worker.send(c))).collect())
    }
    /// Applies one ordered service reply; returns what to tell the reader.
    /// Each error lives in its own field, so a later successful save (including
    /// a retry completed by a flush) clears only the save error.
    pub fn apply(&mut self, reply: worker::Reply, generation: u64, send: &mut dyn FnMut(Command)) -> Option<Notice> {
        match reply {
            worker::Reply::Loaded(Ok((c, fingerprint))) => {
                if let Some(w) = &mut self.service {
                    w.book.fingerprint = fingerprint;
                }
                self.collection = c;
                self.ready = true;
                self.load_error = None;
                self.resolve_with(generation, send);
                None
            }
            worker::Reply::Loaded(Err(e)) => {
                self.load_error = Some(e.clone());
                Some(Notice::LoadFailed(e))
            }
            worker::Reply::Saved(result) => {
                self.pending = false;
                self.unread_saves = self.unread_saves.saturating_sub(1);
                let quiet = std::mem::take(&mut self.quiet);
                match result {
                    Ok(()) => {
                        self.saved = true;
                        // The last save holds every edit before it.
                        self.changed = self.unread_saves > 0;
                        let retried = self.save_error.take().is_some();
                        (retried || !quiet).then_some(if retried { Notice::SavedAfterRetry } else { Notice::Saved })
                    }
                    Err(e) => {
                        self.save_error = Some(e.clone());
                        Some(Notice::SaveFailed(e))
                    }
                }
            }
            worker::Reply::Preview(id, result) if id == self.import_id && self.importing => {
                match result {
                    Ok(p) => {
                        let fingerprint = self.fingerprint();
                        send(Command::Resolve {
                            generation,
                            revision: id,
                            records: p.records.clone(),
                            fingerprint,
                            preview: true,
                        });
                        self.preview = Some(p);
                    }
                    Err(e) => {
                        self.importing = false;
                        self.import_error = Some(ImportError::Failed(e));
                    }
                }
                None
            }
            worker::Reply::Preview(..) => None,
            worker::Reply::Koreader(result) => {
                self.koreader = Some(result);
                None
            }
            worker::Reply::Exported(result) => {
                // No notice: the app shows `export_result` where the list is
                // (on the Kindle a toast would cover the details buttons), and
                // export takes well under a second.
                self.exporting = false;
                self.export_result = Some(result);
                None
            }
        }
    }
    pub fn receive(&mut self, reply: Reply) -> bool {
        if let Reply::Resolved { revision, entries, openings, preview, painted, .. } = reply {
            if preview {
                if revision == self.import_id && self.importing {
                    // Imported page bookmarks store the opening words at their
                    // position, so later checks work as for Verso's own.
                    if let Some(p) = &mut self.preview {
                        for (i, opening) in openings {
                            if let Some(a) = p.records.get_mut(i).filter(|a| a.kind == Kind::Bookmark) {
                                a.range = opening.range;
                                a.quotation = opening.text;
                            }
                        }
                    }
                    self.preview_resolved = entries;
                    self.importing = false;
                    return true;
                }
            } else if revision == self.revision {
                self.resolved = entries;
                self.painted = painted;
                self.resolving = false;
                self.place_imported(openings);
                return true;
            }
        }
        false
    }
}
