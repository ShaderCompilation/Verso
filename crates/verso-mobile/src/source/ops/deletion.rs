//! Original deletion has a read-only preview and one-shot confirmation.
//! DocumentsContract cannot condition deletion on a directory being empty.
//! Count folders, but never issue a confirmation for a selection containing one.

use super::*;
use crate::source::LinkedDeletePreview;
use verso_core::library::PathChange;

pub(in crate::source) struct DeletePlan {
    chosen: LinkedFolder,
    books: Vec<Original>,
}

#[derive(PartialEq)]
struct Original {
    id: String,
    path: PathBuf,
    parent: String,
    entry: ProviderDocument,
    fingerprint: String,
}

struct Check<'a> {
    links: &'a Links,
    index: &'a LibraryIndex,
    directory: &'a Directory,
    source: &'a Provider,
    chosen: &'a LinkedFolder,
    root: ProviderDocument,
    protected: HashSet<String>,
}

impl<'a> Check<'a> {
    fn new(
        links: &'a Links,
        index: &'a LibraryIndex,
        directory: &'a Directory,
        source: &'a Provider,
        chosen: &'a LinkedFolder,
    ) -> OpResult<Self> {
        let root = root_document(source, chosen)?;
        let protected = chosen_root_ids(source, directory, &chosen.uri)?;
        Ok(Self { links, index, directory, source, chosen, root, protected })
    }

    fn original(&self, id: &str) -> OpResult<Original> {
        let (book, route, parent, entry) =
            find_book_target(self.links, self.directory, self.index, self.source, self.chosen, &self.root, id)?;
        self.verify(&book, &route, &entry)?;
        Ok(Original { id: book.id, path: book.path, parent: parent.id, entry, fingerprint: book.fingerprint })
    }

    fn verify(&self, book: &Book, route: &Route, entry: &ProviderDocument) -> OpResult<()> {
        ensure_not_protected_root(self.source, &self.chosen.uri, entry, &self.protected, 0)?;
        if !entry.capabilities.can_delete {
            return Err(LinkedFileError::Unsupported);
        }
        if !safe_folder_segment(&entry.name)
            || normalized_mime(entry.mime_type.as_deref()).is_none()
            || book.fingerprint.is_empty()
            || route.authority != self.chosen.authority
            || self.links.stale.lock_unpoisoned().contains(&book.path)
            || provider_fingerprint(self.source, &self.chosen.uri, &entry.id).as_ref() != Some(&book.fingerprint)
        {
            return Err(LinkedFileError::Unverifiable);
        }
        Ok(())
    }

    fn delete(&self, expected: &Original) -> OpResult<()> {
        // Remove matches a path prefix. A malformed index must never let a
        // confirmed book take another book's progress with it.
        if self.index.books.iter().any(|book| book.path.starts_with(&expected.path) && book.id != expected.id)
            || self.original(&expected.id)? != *expected
        {
            return Err(LinkedFileError::Stale);
        }
        let entry = expected.entry.clone();
        let uncertain = |error| {
            self.links.mark_changed(&expected.path);
            self.source.rescan();
            error
        };
        let reply = self
            .source
            .mutate(&self.chosen.uri, move |s, uri| s.delete_original_book(uri, entry))
            .map_err(uncertain)?;
        if let Some(problem) = reply.problem {
            return Err(uncertain(provider_error(problem)));
        }
        let remaining = list_children(self.source, &self.chosen.uri, &expected.parent).map_err(uncertain)?;
        if reply.document_id.as_ref() != Some(&expected.entry.id)
            || remaining.iter().any(|doc| doc.id == expected.entry.id)
        {
            return Err(uncertain(LinkedFileError::Unverifiable));
        }
        Ok(())
    }
}

pub(super) fn preview(discovery: &mut Discovery, request: u64, items: Vec<LinkedFileTarget>) -> OpResult<FileOutcome> {
    let links = &discovery.links;
    let directory = directory_of(links)?;
    let source = source_of(discovery)?;
    let index = discovery.worker.current_for_edit().map_err(failed)?;
    if items.is_empty() || items.len() > MAX_TREE_ENTRIES {
        return Err(LinkedFileError::Unverifiable);
    }
    let chosen = match &items[0] {
        LinkedFileTarget::Folder { path } => split_folder(links, &directory, path)?.0,
        LinkedFileTarget::Book { id } => {
            let book = index.books.iter().find(|b| b.id == *id).ok_or(LinkedFileError::NotFound)?;
            let uri = directory
                .routes
                .get(&book.path)
                .and_then(|route| route.grants.first())
                .ok_or(LinkedFileError::NotLinked)?;
            directory.folders.iter().find(|f| f.uri == *uri).cloned().ok_or(LinkedFileError::NotLinked)?
        }
    };
    let check = Check::new(links, &index, &directory, &source, &chosen)?;
    let mut books = Vec::new();
    let mut folders = 0;
    let mut seen = HashSet::new();
    let mut pending = Vec::new();
    for item in items {
        match item {
            LinkedFileTarget::Book { id } => {
                let original = check.original(&id)?;
                if !seen.insert(original.entry.id.clone()) {
                    return Err(LinkedFileError::Unverifiable);
                }
                books.push(original);
            }
            LinkedFileTarget::Folder { path } => {
                let (tree, rel) = split_folder(links, &directory, &path)?;
                if tree.uri != chosen.uri {
                    return Err(LinkedFileError::Unsupported);
                }
                let located = locate_folder(&source, &chosen, &check.root, &rel)?;
                pending.push((rel, located.entry.id));
            }
        }
    }
    // Match the whole listing in both directions. A provider can omit a
    // previously indexed file even when it doesn't report a partial result.
    let selected: HashSet<_> = pending.iter().map(|(rel, _)| rel.clone()).collect();
    let mut expected = HashMap::new();
    if !selected.is_empty() {
        for book in index.books.iter().filter(|book| book.available) {
            let Some(route) = directory.routes.get(&book.path) else { continue };
            let rel = &route.document.folders;
            if route.grants.first() != Some(&chosen.uri) || !(1..=rel.len()).any(|n| selected.contains(&rel[..n])) {
                continue;
            }
            if expected.insert(&route.document.id, (book, route)).is_some() || expected.len() > MAX_TREE_ENTRIES {
                return Err(LinkedFileError::Unverifiable);
            }
        }
    }
    let count = books.len() + expected.len();
    while let Some((rel, id)) = pending.pop() {
        if check.protected.contains(&id) {
            return Err(LinkedFileError::RootProtected);
        }
        if !seen.insert(id.clone()) || rel.len() > MAX_DEPTH || seen.len() > MAX_TREE_ENTRIES {
            return Err(LinkedFileError::Unverifiable);
        }
        folders += 1;
        let children = list_children(&source, &chosen.uri, &id)?;
        if seen.len() + pending.len() + children.len() > MAX_TREE_ENTRIES {
            return Err(LinkedFileError::Unverifiable);
        }
        let mut names = HashSet::new();
        for entry in children {
            if !safe_folder_segment(&entry.name) || !names.insert(name_key(&entry.name)) {
                return Err(LinkedFileError::Unverifiable);
            }
            if entry.folder {
                let mut child = rel.clone();
                child.push(entry.name);
                pending.push((child, entry.id));
                continue;
            }
            if !seen.insert(entry.id.clone()) {
                return Err(LinkedFileError::Unverifiable);
            }
            let (book, route) = expected.remove(&entry.id).ok_or(LinkedFileError::Unverifiable)?;
            if linked_doc(rel.clone(), &entry) != route.document {
                return Err(LinkedFileError::Stale);
            }
            check.verify(book, route, &entry)?;
        }
    }
    if !expected.is_empty() {
        return Err(LinkedFileError::Unverifiable);
    }
    let confirmation = (folders == 0).then_some(request);
    let preview = LinkedDeletePreview { books: count as u32, folders, confirmation };
    if let Some(token) = confirmation {
        discovery.pending_delete = Some((token, DeletePlan { chosen, books }));
    }
    Ok(FileOutcome::changed(LinkedFileChange {
        preview: Some(preview),
        deleted_ids: vec![],
        edits: vec![],
        failures: vec![],
        undo: None,
    }))
}

pub(super) fn confirm(discovery: &mut Discovery, plan: DeletePlan) -> OpResult<FileOutcome> {
    let links = discovery.links.clone();
    let mut directory = directory_of(&links)?;
    let source = source_of(discovery)?;
    let index = discovery.worker.current_for_edit().map_err(failed)?;
    let check = Check::new(&links, &index, &directory, &source, &plan.chosen)?;
    let mut failures = Vec::new();
    let mut removed = Vec::new();
    let mut changes = Vec::new();
    for book in plan.books {
        match check.delete(&book) {
            Err(error) => failures.push(failure(LinkedFileTarget::Book { id: book.id }, error)),
            Ok(()) => removed.push(book),
        }
    }
    // The parent stays visible even if the provider still lists a sidecar.
    let mut parents: HashSet<_> =
        removed.iter().filter_map(|b| core_source::folder(&b.path).map(|(_, path)| path)).collect();
    let gone: HashSet<_> = removed.iter().map(|b| &b.path).collect();
    let kept = index.books.iter().filter(|b| b.available && !gone.contains(&b.path));
    crate::source::discovery::retain_empty(&mut parents, kept, &index.empty_folders);
    changes.extend(parents.into_iter().map(PathChange::AddEmpty));
    let mut deleted_ids = Vec::new();
    for book in removed {
        Arc::make_mut(&mut directory).routes.remove(&book.path);
        deleted_ids.push(book.id);
        // Each linked file has its own version slot. Remove only that exact
        // index entry through the worker that also clears its reading state.
        changes.push(PathChange::Remove(book.path));
    }
    let mut error = None;
    if !deleted_ids.is_empty() {
        discovery.retain_queue(|path| directory.routes.contains_key(path));
        error = Discovery::persist(&links, &directory).err().map(failed);
        discovery.worker.apply_sync(changes);
    }
    Ok(FileOutcome {
        change: Some(LinkedFileChange { preview: None, deleted_ids, edits: vec![], failures, undo: None }),
        error,
    })
}
