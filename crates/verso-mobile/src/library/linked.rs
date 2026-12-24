//! Book import and linked folders: the calls the import thread answers.

use std::fs::File;
use std::os::fd::FromRawFd;

use verso_core::library::source;

use super::Library;
use super::jobs::ImportJob;
use crate::error::MobileError;
use crate::source::{FileAction, LinkedFileTarget, LinkedFolder, LinkedListing};

#[uniffi::export]
impl Library {
    /// Copies a book from an owned Android file descriptor into the books
    /// folder. The descriptor is closed when the worker finishes (or errors).
    pub fn import(&self, fd: i32, display_name: String, mime_type: Option<String>) -> Result<u64, MobileError> {
        // Owned before anything can fail, so a closed library still closes it.
        // SAFETY: Kotlin passes an owned, open file descriptor.
        let file = (fd >= 0).then(|| unsafe { File::from_raw_fd(fd) });
        self.guarded("Library::import", || {
            let Some(file) = file else {
                return Err(MobileError::InvalidFile { message: "negative descriptor".into() });
            };
            let request_id = self.next_request();
            self.import_jobs.send(ImportJob::Import { request_id, file, display_name, mime_type })?;
            Ok(request_id)
        })
    }

    /// Marks the start of a new provider walk. A complete listing from a
    /// walk already in flight cannot resolve an interrupted mutation.
    pub fn begin_linked_scan(&self) {
        self.links.begin_scan();
    }

    pub fn linked_folders(&self) -> Result<Vec<LinkedFolder>, MobileError> {
        self.guarded("Library::linked_folders", || self.links.folders())
    }

    /// The path Folders shows the chosen folder `uri` under, its group's key.
    pub fn linked_folder_root(&self, uri: String) -> Result<String, MobileError> {
        self.guarded("Library::linked_folder_root", || Ok(self.links.root_of(&uri).to_string_lossy().into_owned()))
    }

    /// The available linked book that shows the provider document `authority`/`document_id`,
    /// answered on the import thread since it may read `linked.json`.
    pub fn linked_book_for(&self, authority: String, document_id: String) -> Result<u64, MobileError> {
        self.guarded("Library::linked_book_for", || {
            let request_id = self.next_request();
            self.import_jobs.send(ImportJob::LinkedBook { request_id, authority, document_id })?;
            Ok(request_id)
        })
    }

    /// Whether book `book_id` can be opened now: a linked book's lost folder or changed
    /// file is checked on the import thread, away from the bridge dispatcher.
    pub fn check_linked_book(&self, book_id: String) -> Result<u64, MobileError> {
        self.guarded("Library::check_linked_book", || {
            let request_id = self.next_request();
            self.import_jobs.send(ImportJob::CheckLinkedBook { request_id, book_id })?;
            Ok(request_id)
        })
    }

    /// A finger went down on book `book_id`: starts opening its file, for the
    /// reader to take if this becomes a tap. Never waits, and does nothing for
    /// a book that isn't in a chosen folder in the phone's own storage.
    /// `press` is the caller's number for it, never used twice.
    pub fn open_early(&self, book_id: String, press: u64) -> Result<(), MobileError> {
        self.guarded("Library::open_early", || {
            let index = self.current_index().ok_or(MobileError::NotReady)?;
            let book = index.books.iter().find(|book| book.available && book.id == book_id);
            if let Some(book) = book.filter(|book| self.links.opens_early(&book.path)) {
                // Without it the book opens the usual way.
                if let Err(e) = source::open_early(&book.path, press) {
                    log::debug!("not opening a pressed book early: {e}");
                }
            }
            Ok(())
        })
    }

    /// Press `press` was no tap: closes its file, unless the reader took it.
    pub fn cancel_early(&self, press: u64) {
        source::cancel_early(press);
    }

    /// Saves a chosen folder before its first listing so every list includes it at once.
    pub fn add_linked_folder(&self, folder: LinkedFolder) -> Result<u64, MobileError> {
        self.guarded("Library::add_linked_folder", || {
            let request_id = self.next_request();
            self.import_jobs.send(ImportJob::AddLinkedFolder { request_id, folder })?;
            Ok(request_id)
        })
    }

    /// The chosen folders book `id` is in, to list them again when it changed.
    /// None for a book that isn't linked.
    pub fn linked_folders_of(&self, id: String) -> Result<Vec<LinkedFolder>, MobileError> {
        self.guarded("Library::linked_folders_of", || {
            let index = self.current_index().ok_or(MobileError::NotReady)?;
            let book = index.books.iter().find(|book| book.id == id);
            Ok(book.map(|book| self.links.folders_of(&book.path)).unwrap_or_default())
        })
    }

    /// Adds the documents seen through one or more chosen folders, in batches
    /// as they are listed. `Linked` follows once they are saved, or
    /// `ImportFailed` when nothing could be. New books join by name and are
    /// read afterwards (`LinkedRead`). Documents refused before are only read
    /// again when they change, or with `retry`.
    pub fn reconcile_links(&self, listings: Vec<LinkedListing>, retry: bool) -> Result<u64, MobileError> {
        self.guarded("Library::reconcile_links", || {
            let request_id = self.next_request();
            let stops = self.links.stops();
            self.import_jobs.send(ImportJob::Link { request_id, listings, retry, stops })?;
            Ok(request_id)
        })
    }

    /// Stops reading linked documents, also those of batches still waiting.
    /// What has joined stays, and the next listing or start goes on.
    pub fn stop_linking(&self) -> Result<(), MobileError> {
        self.guarded("Library::stop_linking", || {
            self.links.stop();
            Ok(())
        })
    }

    /// Creates an empty folder named `name` below the linked folder display
    /// path `parent`. `LinkedFileEdited` follows on the import thread.
    pub fn create_linked_folder(&self, parent: String, name: String) -> Result<u64, MobileError> {
        self.guarded("Library::create_linked_folder", || {
            let request_id = self.next_request();
            self.import_jobs
                .send(ImportJob::FileAction { request_id, action: FileAction::CreateFolder { parent, name } })?;
            Ok(request_id)
        })
    }

    /// Renames the original folder at display path `folder` below a chosen
    /// folder. Chosen folder roots cannot be renamed.
    pub fn rename_linked_folder(&self, folder: String, name: String) -> Result<u64, MobileError> {
        self.guarded("Library::rename_linked_folder", || {
            let request_id = self.next_request();
            self.import_jobs
                .send(ImportJob::FileAction { request_id, action: FileAction::RenameFolder { folder, name } })?;
            Ok(request_id)
        })
    }

    /// Moves original folders and linked books to the folder at display path
    /// `destination`. Items must be in the same chosen folder.
    pub fn move_linked_items(&self, items: Vec<LinkedFileTarget>, destination: String) -> Result<u64, MobileError> {
        self.guarded("Library::move_linked_items", || {
            let request_id = self.next_request();
            self.import_jobs
                .send(ImportJob::FileAction { request_id, action: FileAction::MoveItems { items, destination } })?;
            Ok(request_id)
        })
    }

    /// Counts originals and checks every entry before offering confirmation.
    pub fn preview_linked_delete(&self, items: Vec<LinkedFileTarget>) -> Result<u64, MobileError> {
        self.guarded("Library::preview_linked_delete", || {
            let request_id = self.next_request();
            self.import_jobs.send(ImportJob::FileAction { request_id, action: FileAction::PreviewDelete { items } })?;
            Ok(request_id)
        })
    }

    /// Consumes the latest preview once. A new file action supersedes it.
    pub fn confirm_linked_delete(&self, confirmation: u64) -> Result<u64, MobileError> {
        self.guarded("Library::confirm_linked_delete", || {
            let request_id = self.next_request();
            self.import_jobs
                .send(ImportJob::FileAction { request_id, action: FileAction::ConfirmDelete { confirmation } })?;
            Ok(request_id)
        })
    }

    /// Undoes the last linked rename or move when `action_request_id` is the
    /// request id its event named. `LinkedFileEdited` follows; a stale id
    /// changes nothing and reports neither change nor error.
    pub fn undo_linked_file_action(&self, action_request_id: u64) -> Result<u64, MobileError> {
        self.guarded("Library::undo_linked_file_action", || {
            let request_id = self.next_request();
            self.import_jobs
                .send(ImportJob::FileAction { request_id, action: FileAction::Undo { action_request_id } })?;
            Ok(request_id)
        })
    }

    /// Unlinks the chosen folder `uri` without touching its files. Its books
    /// leave the library; their reading state, annotations and history stay and
    /// come back when the folder is linked again. `Unlinked` follows once saved.
    pub fn unlink_folder(&self, uri: String) -> Result<u64, MobileError> {
        self.guarded("Library::unlink_folder", || {
            let request_id = self.next_request();
            self.import_jobs.send(ImportJob::Unlink { request_id, uri })?;
            Ok(request_id)
        })
    }
}
