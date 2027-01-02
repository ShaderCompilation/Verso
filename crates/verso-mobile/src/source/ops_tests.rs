//! Original file operations: provider checks, collisions, descendants, partial
//! failures, Undo and preserved reading data.

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::os::fd::IntoRawFd;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use verso_core::library::source as core_source;
use verso_core::store::BookState;

use super::*;
use crate::library::tests::{TestWaker, test_app, wait_event};
use crate::{App, Library, LibraryEvent, MobileError};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../verso/tests/fixtures").join(name)
}

fn fixture_size(name: &str) -> u64 {
    std::fs::metadata(fixture(name)).unwrap().len()
}

fn full() -> DocumentCapabilities {
    DocumentCapabilities { can_create_folder: true, can_rename: true, can_move: true, can_delete: true }
}

fn none() -> DocumentCapabilities {
    DocumentCapabilities::default()
}

#[derive(Clone)]
struct Node {
    name: String,
    folder: bool,
    caps: DocumentCapabilities,
    content: Option<&'static str>,
    size: Option<u64>,
    modified_ms: Option<u64>,
    mime_type: Option<String>,
}

struct State {
    roots: HashMap<String, String>,
    nodes: HashMap<String, Node>,
    children: HashMap<String, Vec<String>>,
    next: u64,
    path_ids: bool,
    fail_moves: HashSet<String>,
    fail_after_move: HashSet<String>,
    fail_move_impostors: HashSet<String>,
    mutations: usize,
    fail_listing_after: Option<usize>,
    hold_create: Option<std::sync::mpsc::Receiver<()>>,
    new_caps: DocumentCapabilities,
}

struct FakeProvider {
    state: Mutex<State>,
}

impl FakeProvider {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new(State {
                roots: HashMap::new(),
                nodes: HashMap::new(),
                children: HashMap::new(),
                next: 1,
                path_ids: false,
                fail_moves: HashSet::new(),
                fail_after_move: HashSet::new(),
                fail_move_impostors: HashSet::new(),
                mutations: 0,
                fail_listing_after: None,
                hold_create: None,
                new_caps: full(),
            }),
        })
    }

    fn uri(key: &str) -> String {
        format!("content://books/tree/{key}")
    }

    fn add_root(&self, key: &str, caps: DocumentCapabilities) -> String {
        let mut state = self.state.lock().unwrap();
        let id = format!("root-{key}");
        state.nodes.insert(
            id.clone(),
            Node {
                name: key.to_owned(),
                folder: true,
                caps,
                content: None,
                size: None,
                modified_ms: None,
                mime_type: None,
            },
        );
        state.children.insert(id.clone(), Vec::new());
        state.roots.insert(Self::uri(key), id.clone());
        id
    }

    fn make_id(state: &mut State, prefix: &str) -> String {
        let id = format!("{prefix}{}", state.next);
        state.next += 1;
        id
    }

    fn add_folder(&self, parent: &str, name: &str, caps: DocumentCapabilities) -> String {
        let mut state = self.state.lock().unwrap();
        let id = Self::make_id(&mut state, "f");
        state.nodes.insert(
            id.clone(),
            Node {
                name: name.to_owned(),
                folder: true,
                caps,
                content: None,
                size: None,
                modified_ms: None,
                mime_type: None,
            },
        );
        state.children.insert(id.clone(), Vec::new());
        state.children.get_mut(parent).unwrap().push(id.clone());
        id
    }

    fn add_book(&self, parent: &str, name: &str, content: &'static str, caps: DocumentCapabilities) -> String {
        let mut state = self.state.lock().unwrap();
        let id = Self::make_id(&mut state, "b");
        state.nodes.insert(
            id.clone(),
            Node {
                name: name.to_owned(),
                folder: false,
                caps,
                content: Some(content),
                size: Some(fixture_size(content)),
                modified_ms: Some(500),
                mime_type: Some("application/epub+zip".into()),
            },
        );
        state.children.get_mut(parent).unwrap().push(id.clone());
        id
    }

    fn set_path_ids(&self, value: bool) {
        self.state.lock().unwrap().path_ids = value;
    }

    fn fail_move(&self, name: &str) {
        self.state.lock().unwrap().fail_moves.insert(name.to_owned());
    }

    fn fail_move_after(&self, name: &str) {
        self.state.lock().unwrap().fail_after_move.insert(name.to_owned());
    }

    fn fail_move_with_impostor(&self, name: &str) {
        let mut state = self.state.lock().unwrap();
        state.fail_moves.insert(name.to_owned());
        state.fail_move_impostors.insert(name.to_owned());
    }

    fn add_root_at(&self, key: &str, id: &str) {
        self.state.lock().unwrap().roots.insert(Self::uri(key), id.to_owned());
    }

    fn set_content_at(&self, key: &str, segments: &[&str], content: &'static str) {
        let id = self.id_at(key, segments).unwrap();
        self.state.lock().unwrap().nodes.get_mut(&id).unwrap().content = Some(content);
    }

    fn set_modified_at(&self, key: &str, segments: &[&str], modified: Option<u64>) {
        let id = self.id_at(key, segments).unwrap();
        self.state.lock().unwrap().nodes.get_mut(&id).unwrap().modified_ms = modified;
    }

    fn duplicate_child(&self, parent_id: &str, child_id: &str) {
        self.state.lock().unwrap().children.get_mut(parent_id).unwrap().push(child_id.to_owned());
    }

    fn add_many_books(&self, parent_id: &str, count: usize) {
        let size = fixture_size("reader.epub");
        let mut state = self.state.lock().unwrap();
        for index in 0..count {
            let id = Self::make_id(&mut state, "many");
            state.nodes.insert(
                id.clone(),
                Node {
                    name: format!("book-{index}.epub"),
                    folder: false,
                    caps: full(),
                    content: None,
                    size: Some(size),
                    modified_ms: Some(500),
                    mime_type: Some("application/epub+zip".into()),
                },
            );
            state.children.get_mut(parent_id).unwrap().push(id);
        }
    }

    fn mutations(&self) -> usize {
        self.state.lock().unwrap().mutations
    }

    fn documents(&self, key: &str) -> Vec<LinkedDocument> {
        fn walk(state: &State, id: &str, folders: &mut Vec<String>, out: &mut Vec<LinkedDocument>) {
            for child in state.children.get(id).cloned().unwrap_or_default() {
                let node = &state.nodes[&child];
                if node.folder {
                    folders.push(node.name.clone());
                    walk(state, &child, folders, out);
                    folders.pop();
                } else {
                    out.push(LinkedDocument {
                        id: child.clone(),
                        folders: folders.clone(),
                        name: node.name.clone(),
                        size: node.size,
                        modified_ms: node.modified_ms,
                        mime_type: node.mime_type.clone(),
                    });
                }
            }
        }
        let state = self.state.lock().unwrap();
        let root = &state.roots[&Self::uri(key)];
        let mut folders = Vec::new();
        let mut out = Vec::new();
        walk(&state, root, &mut folders, &mut out);
        out
    }

    fn node_at(&self, key: &str, segments: &[&str]) -> Option<(String, bool)> {
        let state = self.state.lock().unwrap();
        let mut current = state.roots[&Self::uri(key)].clone();
        for segment in segments {
            let child =
                state.children.get(&current)?.iter().find(|child| state.nodes[*child].name == *segment)?.clone();
            current = child;
        }
        Some((current.clone(), state.nodes[&current].folder))
    }

    fn has(&self, key: &str, segments: &[&str]) -> bool {
        self.node_at(key, segments).is_some()
    }

    fn id_at(&self, key: &str, segments: &[&str]) -> Option<String> {
        self.node_at(key, segments).map(|(id, _)| id)
    }
}

fn find_parent(children: &HashMap<String, Vec<String>>, id: &str) -> Option<String> {
    children.iter().find_map(|(parent, list)| list.contains(&id.to_owned()).then(|| parent.clone()))
}

fn rekey_subtree(state: &mut State, old_root: &str) -> String {
    fn collect(state: &State, id: &str, out: &mut Vec<String>) {
        out.push(id.to_owned());
        for child in state.children.get(id).cloned().unwrap_or_default() {
            collect(state, &child, out);
        }
    }
    let mut old_ids = Vec::new();
    collect(state, old_root, &mut old_ids);
    let mut map = HashMap::new();
    for old in &old_ids {
        let id = FakeProvider::make_id(state, "p");
        map.insert(old.clone(), id);
    }
    for old in &old_ids {
        let node = state.nodes.remove(old).expect("node");
        state.nodes.insert(map[old].clone(), node);
    }
    for old in &old_ids {
        if let Some(list) = state.children.remove(old) {
            let mapped: Vec<String> = list.iter().map(|child| map[child].clone()).collect();
            state.children.insert(map[old].clone(), mapped);
        }
    }
    map[old_root].clone()
}

impl BookSource for FakeProvider {
    fn open_book(&self, _: String, id: String) -> i32 {
        let state = self.state.lock().unwrap();
        let Some(node) = state.nodes.get(&id) else { return -libc::ENOENT };
        let Some(content) = node.content else { return -libc::ENOENT };
        File::open(fixture(content)).map_or(-libc::ENOENT, IntoRawFd::into_raw_fd)
    }

    fn modified_ms(&self, _: String, id: String) -> Option<u64> {
        self.state.lock().unwrap().nodes.get(&id).and_then(|node| node.modified_ms)
    }

    fn root_document(&self, tree_uri: String) -> ProviderDocumentReply {
        let state = self.state.lock().unwrap();
        let Some(root) = state.roots.get(&tree_uri) else {
            return ProviderDocumentReply { document: None, problem: Some(ProviderProblem::Missing) };
        };
        let node = &state.nodes[root];
        ProviderDocumentReply { document: Some(document(root, node)), problem: None }
    }

    fn document_children(&self, _: String, document_id: String) -> ProviderListing {
        let state = self.state.lock().unwrap();
        if state.fail_listing_after == Some(state.mutations) {
            return ProviderListing { documents: vec![], problem: Some(ProviderProblem::Partial) };
        }
        let Some(node) = state.nodes.get(&document_id) else {
            return ProviderListing { documents: Vec::new(), problem: Some(ProviderProblem::Missing) };
        };
        if !node.folder {
            return ProviderListing { documents: Vec::new(), problem: Some(ProviderProblem::Unavailable) };
        }
        let documents = state
            .children
            .get(&document_id)
            .cloned()
            .unwrap_or_default()
            .iter()
            .map(|id| document(id, &state.nodes[id]))
            .collect();
        ProviderListing { documents, problem: None }
    }

    fn create_folder(&self, _: String, parent_id: String, name: String) -> ProviderMutation {
        let mut state = self.state.lock().unwrap();
        if !state.nodes.get(&parent_id).is_some_and(|node| node.folder && node.caps.can_create_folder) {
            return ProviderMutation { document_id: None, problem: Some(ProviderProblem::Unsupported) };
        }
        let caps = state.new_caps;
        let id = Self::make_id(&mut state, "f");
        state.nodes.insert(
            id.clone(),
            Node { name, folder: true, caps, content: None, size: None, modified_ms: None, mime_type: None },
        );
        state.children.insert(id.clone(), Vec::new());
        state.children.get_mut(&parent_id).unwrap().push(id.clone());
        state.mutations += 1;
        if let Some(wait) = state.hold_create.take() {
            drop(state);
            let _ = wait.recv_timeout(Duration::from_secs(10));
        }
        ProviderMutation { document_id: Some(id), problem: None }
    }

    fn rename_document(&self, _: String, document_id: String, name: String) -> ProviderMutation {
        let mut state = self.state.lock().unwrap();
        let Some(node) = state.nodes.get_mut(&document_id) else {
            return ProviderMutation { document_id: None, problem: Some(ProviderProblem::Missing) };
        };
        if !node.caps.can_rename {
            return ProviderMutation { document_id: None, problem: Some(ProviderProblem::Unsupported) };
        }
        node.name = name;
        state.mutations += 1;
        if state.path_ids {
            let parent = find_parent(&state.children, &document_id);
            let new_id = rekey_subtree(&mut state, &document_id);
            if let Some(parent) = parent
                && let Some(list) = state.children.get_mut(&parent)
                && let Some(slot) = list.iter_mut().find(|id| **id == document_id)
            {
                *slot = new_id.clone();
            }
            ProviderMutation { document_id: Some(new_id), problem: None }
        } else {
            ProviderMutation { document_id: Some(document_id), problem: None }
        }
    }

    fn delete_original_book(&self, _: String, expected: ProviderDocument) -> ProviderMutation {
        let mut state = self.state.lock().unwrap();
        assert!(!expected.folder);
        assert_eq!(expected, document(&expected.id, &state.nodes[&expected.id]));
        state.mutations += 1;
        if expected.name == "revoked.epub" {
            return ProviderMutation { document_id: None, problem: Some(ProviderProblem::Access) };
        }
        state.nodes.remove(&expected.id);
        for children in state.children.values_mut() {
            children.retain(|id| id != &expected.id);
        }
        ProviderMutation { document_id: Some(expected.id), problem: None }
    }

    fn move_document(
        &self,
        _: String,
        document_id: String,
        from_parent_id: String,
        to_parent_id: String,
    ) -> ProviderMutation {
        let mut state = self.state.lock().unwrap();
        let Some(node) = state.nodes.get(&document_id).cloned() else {
            return ProviderMutation { document_id: None, problem: Some(ProviderProblem::Missing) };
        };
        state.mutations += 1;
        if state.fail_moves.contains(&node.name) {
            if state.fail_move_impostors.contains(&node.name) {
                let id = Self::make_id(&mut state, "impostor");
                state.nodes.insert(
                    id.clone(),
                    Node {
                        name: node.name.clone(),
                        folder: node.folder,
                        caps: node.caps,
                        content: if node.folder { None } else { Some("library2.epub") },
                        size: node.size,
                        modified_ms: node.modified_ms,
                        mime_type: node.mime_type.clone(),
                    },
                );
                if node.folder {
                    state.children.insert(id.clone(), Vec::new());
                }
                if let Some(children) = state.children.get_mut(&to_parent_id) {
                    children.push(id);
                }
            }
            return ProviderMutation { document_id: None, problem: Some(ProviderProblem::Unavailable) };
        }
        if !node.caps.can_move {
            return ProviderMutation { document_id: None, problem: Some(ProviderProblem::Unsupported) };
        }
        if !state.nodes.get(&to_parent_id).is_some_and(|parent| parent.folder && parent.caps.can_create_folder) {
            return ProviderMutation { document_id: None, problem: Some(ProviderProblem::Unsupported) };
        }
        if let Some(list) = state.children.get_mut(&from_parent_id) {
            list.retain(|id| id != &document_id);
        }
        let new_id = if state.path_ids { rekey_subtree(&mut state, &document_id) } else { document_id.clone() };
        state.children.get_mut(&to_parent_id).unwrap().push(new_id.clone());
        // Android's storage provider updates a folder's modified time when it moves.
        if node.folder {
            let moved = state.nodes.get_mut(&new_id).expect("moved folder");
            moved.modified_ms = Some(moved.modified_ms.unwrap_or(0) + 100);
        }
        let fail_after = state.fail_after_move.contains(&node.name);
        ProviderMutation {
            document_id: (!fail_after).then_some(new_id),
            problem: fail_after.then_some(ProviderProblem::Unavailable),
        }
    }
}

fn document(id: &str, node: &Node) -> ProviderDocument {
    ProviderDocument {
        id: id.to_owned(),
        name: node.name.clone(),
        folder: node.folder,
        size: if node.folder { None } else { node.size },
        modified_ms: node.modified_ms,
        mime_type: node.mime_type.clone(),
        capabilities: node.caps,
    }
}

fn listing(key: &str, provider: &FakeProvider) -> LinkedListing {
    LinkedListing {
        directories: vec![vec![]],
        folder: LinkedFolder { uri: FakeProvider::uri(key), authority: "books".into(), label: key.into() },
        complete: true,
        documents: provider.documents(key),
    }
}

fn until(what: &str, done: impl Fn() -> bool) {
    let asked = Instant::now();
    while !done() {
        assert!(asked.elapsed() < Duration::from_secs(10), "never: {what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn reconcile_many(library: &Library, provider: &FakeProvider, keys: &[&str]) {
    let request = library.reconcile_links(keys.iter().map(|key| listing(key, provider)).collect(), false).unwrap();
    let events = wait_event(
        library,
        |event| matches!(event, LibraryEvent::Linked { request_id, .. } | LibraryEvent::ImportFailed { request_id, .. } if *request_id == request),
    );
    assert!(
        events.iter().any(|event| matches!(event, LibraryEvent::Linked { request_id, .. } if *request_id == request)),
        "{events:?}"
    );
    until("books read", || {
        !library.worker().current().books.iter().any(|book| book.available && book.metadata_pending)
    });
}

fn reconcile(library: &Library, provider: &FakeProvider, key: &str) {
    reconcile_many(library, provider, &[key]);
}

fn operation(
    library: &Library,
    start: impl FnOnce() -> Result<u64, MobileError>,
) -> (Option<LinkedFileChange>, Option<LinkedFileError>) {
    let request = start().unwrap();
    let events = wait_event(
        library,
        |event| matches!(event, LibraryEvent::LinkedFileEdited { request_id, .. } if *request_id == request),
    );
    events
        .into_iter()
        .find_map(|event| match event {
            LibraryEvent::LinkedFileEdited { request_id, change, error } if request_id == request => {
                Some((change, error))
            }
            _ => None,
        })
        .unwrap()
}

fn setup(provider: Arc<FakeProvider>) -> (tempfile::TempDir, Arc<App>, Arc<Library>) {
    let (dir, app) = test_app(TestWaker::new());
    app.set_book_source(Some(provider)).unwrap();
    let library = app.library().unwrap();
    (dir, app, library)
}

fn linked_index(app: &App) -> verso_core::library::LibraryIndex {
    app.store.library()
}

fn root_display(app: &App) -> String {
    let index = linked_index(app);
    if let Some(book) = index.books.iter().find(|book| core_source::is_linked(&book.path)) {
        return core_source::folder(&book.path).expect("linked folder").0.to_string_lossy().into_owned();
    }
    let folder = index.empty_folders.iter().find(|path| core_source::is_linked(path)).expect("linked folder");
    folder.parent().expect("root").to_string_lossy().into_owned()
}

#[test]
fn create_folder_keeps_empty_folders_visible_and_refuses_collisions() {
    let provider = FakeProvider::new();
    let root = provider.add_root("a", full());
    provider.add_folder(&root, "Café", full());
    provider.add_book(&root, "seed.epub", "reader.epub", full());
    let (_dir, app, library) = setup(provider.clone());
    reconcile(&library, &provider, "a");
    let root_path = root_display(&app);

    let (change, error) = operation(&library, || library.create_linked_folder(root_path.clone(), "To read".into()));
    assert_eq!(error, None);
    let change = change.unwrap();
    assert_eq!(change.undo, None);
    assert_eq!(change.edits.len(), 1);
    assert!(provider.has("a", &["To read"]));
    let index = linked_index(&app);
    assert!(
        index.empty_folders.iter().any(|path| path.ends_with("To read")),
        "new empty folder stays in the library: {:?}",
        index.empty_folders
    );

    // The same folded name, in another case and Unicode form, is a collision.
    let before = provider.mutations();
    for name in ["to READ", "To read", "Cafe\u{301}"] {
        let (change, error) = operation(&library, || library.create_linked_folder(root_path.clone(), name.into()));
        assert_eq!(change, None);
        assert!(matches!(error, Some(LinkedFileError::AlreadyExists)), "{name}: {error:?}");
    }
    assert_eq!(provider.mutations(), before);

    // Invalid names never reach the provider.
    let (_, error) = operation(&library, || library.create_linked_folder(root_path.clone(), "bad/name".into()));
    assert!(matches!(error, Some(LinkedFileError::InvalidName)));
    let (_, error) = operation(&library, || library.create_linked_folder(root_path.clone(), ".hidden".into()));
    assert!(matches!(error, Some(LinkedFileError::InvalidName)));

    // A nested empty folder still shows its parent by the hierarchy.
    let parent = index.empty_folders.iter().find(|p| p.ends_with("To read")).unwrap().to_string_lossy().into_owned();
    let (change, error) = operation(&library, || library.create_linked_folder(parent, "Inside".into()));
    assert_eq!(error, None);
    assert_eq!(change.unwrap().edits.len(), 1);
    assert!(provider.has("a", &["To read", "Inside"]));
    let index = linked_index(&app);
    assert!(index.empty_folders.iter().any(|p| p.ends_with("To read/Inside")));
    assert!(!index.empty_folders.iter().any(|p| p.ends_with("To read")), "derived parent marker is dropped");
}

#[test]
fn rename_folder_reconciles_changed_ids_keeps_reading_data_and_undoes() {
    let provider = FakeProvider::new();
    let root = provider.add_root("a", full());
    let old = provider.add_folder(&root, "Old", full());
    let sub = provider.add_folder(&old, "Sub", full());
    provider.add_book(&sub, "reader.epub", "reader.epub", full());
    provider.add_folder(&root, "Café", full());
    let (_dir, app, library) = setup(provider.clone());
    reconcile(&library, &provider, "a");
    let index = linked_index(&app);
    assert_eq!(index.books.len(), 1);
    let before = index.books[0].clone();
    assert!(before.path.to_string_lossy().contains("Old/Sub/reader.epub"));
    app.store.save_book(&before.id, &BookState { progress: 4200, last_opened: 40, ..Default::default() }).unwrap();
    let old_path = root_display(&app) + "/Old";
    let old_id = before.id.clone();
    let old_annotation = before.annotation_id.clone();

    let mutations = provider.mutations();
    for name in ["Café", "Cafe\u{301}", "CAFÉ"] {
        let (change, error) = operation(&library, || library.rename_linked_folder(old_path.clone(), name.into()));
        assert_eq!(change, None);
        assert!(matches!(error, Some(LinkedFileError::AlreadyExists)), "{name}: {error:?}");
    }
    assert_eq!(provider.mutations(), mutations);
    assert!(provider.has("a", &["Old", "Sub", "reader.epub"]));

    // The provider here gives moved/renamed folders and their children new IDs.
    provider.set_path_ids(true);
    let (change, error) = operation(&library, || library.rename_linked_folder(old_path.clone(), "New".into()));
    assert_eq!(error, None);
    let change = change.unwrap();
    assert_eq!(change.edits.len(), 1);
    assert!(change.undo.is_some());
    assert!(provider.has("a", &["New", "Sub", "reader.epub"]));
    assert!(!provider.has("a", &["Old"]));
    let index = linked_index(&app);
    let book = index.books.iter().find(|book| book.id == old_id).unwrap();
    assert!(book.available && book.path.to_string_lossy().contains("New/Sub/reader.epub"), "{book:?}");
    assert_eq!(book.annotation_id, old_annotation);
    assert_eq!(app.store.book(&old_id).progress, 4200);
    let opened = core_source::open(&book.path).unwrap();
    assert!(opened.size().unwrap() > 0);

    // Undo renames it back, with fresh provider IDs again.
    let undo_id = change.undo.unwrap();
    let (undo, error) = operation(&library, || library.undo_linked_file_action(undo_id));
    assert_eq!(error, None);
    let undo = undo.unwrap();
    assert_eq!(undo.edits.len(), 1);
    assert_eq!(undo.undo, None);
    assert!(provider.has("a", &["Old", "Sub", "reader.epub"]));
    let index = linked_index(&app);
    let book = index.books.iter().find(|book| book.id == old_id).unwrap();
    assert!(book.available && book.path.to_string_lossy().contains("Old/Sub/reader.epub"));
    assert_eq!(book.annotation_id, old_annotation);
    assert_eq!(app.store.book(&old_id).progress, 4200);
}

#[test]
fn move_batch_reconciles_partial_failure_and_undoes_only_what_moved() {
    let provider = FakeProvider::new();
    let root = provider.add_root("a", full());
    let a = provider.add_folder(&root, "A", full());
    let sub = provider.add_folder(&a, "Sub", full());
    provider.add_book(&sub, "a.epub", "reader.epub", full());
    provider.add_book(&root, "loose.epub", "library2.epub", full());
    let (_dir, app, library) = setup(provider.clone());
    reconcile(&library, &provider, "a");
    let root_path = root_display(&app);
    let (_, error) = operation(&library, || library.create_linked_folder(root_path.clone(), "Dest".into()));
    assert_eq!(error, None);
    assert!(provider.has("a", &["Dest"]));

    let index = linked_index(&app);
    let book_a = index.books.iter().find(|b| b.path.to_string_lossy().ends_with("a.epub")).unwrap().clone();
    let book_loose = index.books.iter().find(|b| b.path.to_string_lossy().ends_with("loose.epub")).unwrap().clone();
    app.store.save_book(&book_a.id, &BookState { progress: 3100, last_opened: 31, ..Default::default() }).unwrap();
    app.store.save_book(&book_loose.id, &BookState { progress: 6200, last_opened: 62, ..Default::default() }).unwrap();

    // The second provider call fails without moving; the first moves and its IDs change.
    provider.set_path_ids(true);
    provider.fail_move("loose.epub");
    let dest_path = format!("{root_path}/Dest");
    let items = vec![
        LinkedFileTarget::Folder { path: format!("{root_path}/A") },
        LinkedFileTarget::Book { id: book_loose.id.clone() },
    ];
    let (change, error) = operation(&library, || library.move_linked_items(items, dest_path.clone()));
    assert_eq!(error, None);
    let change = change.unwrap();
    assert_eq!(change.edits.len(), 1);
    assert_eq!(change.failures.len(), 1);
    assert_eq!(change.failures[0].error, LinkedFileError::Failed { message: "the provider is unavailable".into() });
    let undo_id = change.undo.unwrap();
    assert!(provider.has("a", &["Dest", "A", "Sub", "a.epub"]));
    assert!(provider.has("a", &["loose.epub"]));
    let index = linked_index(&app);
    let moved_a = index.books.iter().find(|b| b.id == book_a.id).unwrap();
    assert!(moved_a.available && moved_a.path.to_string_lossy().contains("Dest/A/Sub/a.epub"), "{moved_a:?}");
    assert_eq!(moved_a.annotation_id, book_a.annotation_id);
    let stayed = index.books.iter().find(|b| b.id == book_loose.id).unwrap();
    assert!(stayed.available && stayed.path.to_string_lossy().ends_with("loose.epub"));
    assert_eq!(app.store.book(&book_a.id).progress, 3100);
    assert_eq!(app.store.book(&book_loose.id).progress, 6200);
    assert!(!linked_index(&app).empty_folders.iter().any(|p| p.ends_with("Dest")), "destination no longer empty");

    let (undo, error) = operation(&library, || library.undo_linked_file_action(undo_id));
    assert_eq!(error, None);
    let undo = undo.unwrap();
    assert_eq!(undo.edits.len(), 1);
    assert!(provider.has("a", &["A", "Sub", "a.epub"]));
    assert!(provider.has("a", &["loose.epub"]));
    let index = linked_index(&app);
    let back = index.books.iter().find(|b| b.id == book_a.id).unwrap();
    assert!(back.available && back.path.to_string_lossy().contains("/A/Sub/a.epub"));
    assert_eq!(app.store.book(&book_a.id).progress, 3100);
    assert!(
        linked_index(&app).empty_folders.iter().any(|p| p.ends_with("Dest")),
        "undo leaves the emptied folder visible"
    );
}

#[test]
fn a_provider_error_after_moving_still_reconciles_the_actual_result() {
    let provider = FakeProvider::new();
    let root = provider.add_root("a", full());
    provider.add_book(&root, "reader.epub", "reader.epub", full());
    let (_dir, app, library) = setup(provider.clone());
    reconcile(&library, &provider, "a");
    let root_path = root_display(&app);
    operation(&library, || library.create_linked_folder(root_path.clone(), "Dest".into()));
    let index = linked_index(&app);
    let book = index.books[0].clone();
    app.store.save_book(&book.id, &BookState { progress: 7400, last_opened: 74, ..Default::default() }).unwrap();
    provider.set_path_ids(true);
    provider.fail_move_after("reader.epub");
    let (change, error) = operation(&library, || {
        library.move_linked_items(vec![LinkedFileTarget::Book { id: book.id.clone() }], format!("{root_path}/Dest"))
    });
    assert_eq!(error, None);
    let change = change.unwrap();
    assert_eq!(change.edits.len(), 1);
    assert!(change.failures.is_empty());
    assert!(provider.has("a", &["Dest", "reader.epub"]));
    let index = linked_index(&app);
    let moved = index.books.iter().find(|b| b.id == book.id).unwrap();
    assert!(moved.available && moved.path.to_string_lossy().contains("Dest/reader.epub"), "{moved:?}");
    assert_eq!(moved.annotation_id, book.annotation_id);
    assert_eq!(app.store.book(&book.id).progress, 7400);

    // Its Undo also reconciles IDs the provider changed during that move.
    let (undo, error) = operation(&library, || library.undo_linked_file_action(change.undo.unwrap()));
    assert_eq!(error, None);
    assert_eq!(undo.unwrap().edits.len(), 1);
    assert!(provider.has("a", &["reader.epub"]));
    let index = linked_index(&app);
    let back = index.books.iter().find(|b| b.id == book.id).unwrap();
    assert!(back.available && back.path == book.path);
    assert_eq!(back.annotation_id, book.annotation_id);
    assert_eq!(app.store.book(&book.id).progress, 7400);
}

#[test]
fn empty_folder_rename_and_move_stay_visible_and_undo() {
    let provider = FakeProvider::new();
    let root = provider.add_root("a", full());
    let parent = provider.add_folder(&root, "Parent", full());
    provider.add_book(&parent, "seed.epub", "reader.epub", full());
    let (_dir, app, library) = setup(provider.clone());
    reconcile(&library, &provider, "a");
    let root_path = root_display(&app);
    let (_, error) = operation(&library, || library.create_linked_folder(root_path.clone(), "Empty".into()));
    assert_eq!(error, None);
    assert!(linked_index(&app).empty_folders.iter().any(|p| p.ends_with("Empty")));
    let (_, error) = operation(&library, || library.create_linked_folder(format!("{root_path}/Empty"), "Inner".into()));
    assert_eq!(error, None);
    let index = linked_index(&app);
    assert!(index.empty_folders.iter().any(|p| p.ends_with("Empty/Inner")));

    let (change, error) =
        operation(&library, || library.rename_linked_folder(format!("{root_path}/Empty"), "Empty2".into()));
    assert_eq!(error, None);
    assert_eq!(change.unwrap().edits.len(), 1);
    assert!(provider.has("a", &["Empty2", "Inner"]));
    let index = linked_index(&app);
    assert!(index.empty_folders.iter().any(|p| p.ends_with("Empty2/Inner")));
    assert!(!index.empty_folders.iter().any(|p| p.ends_with("Empty")));

    let (change, error) = operation(&library, || {
        library.move_linked_items(
            vec![LinkedFileTarget::Folder { path: format!("{root_path}/Empty2") }],
            format!("{root_path}/Parent"),
        )
    });
    assert_eq!(error, None);
    assert_eq!(change.unwrap().edits.len(), 1);
    assert!(provider.has("a", &["Parent", "Empty2", "Inner"]));
    let index = linked_index(&app);
    assert!(index.empty_folders.iter().any(|p| p.ends_with("Parent/Empty2/Inner")));
    assert!(!index.empty_folders.iter().any(|p| p == Path::new(&format!("{root_path}/Empty2"))));
}

#[test]
fn read_only_folders_refuse_create_rename_and_move_without_mutations() {
    let provider = FakeProvider::new();
    let root = provider.add_root("a", none());
    provider.add_folder(&root, "Dest", none());
    provider.add_folder(&root, "Locked", none());
    provider.add_book(&root, "seed.epub", "reader.epub", full());
    let (_dir, app, library) = setup(provider.clone());
    reconcile(&library, &provider, "a");
    let root_path = root_display(&app);
    let book = linked_index(&app).books[0].clone();
    let before = provider.mutations();

    let (change, error) = operation(&library, || library.create_linked_folder(root_path.clone(), "New".into()));
    assert_eq!((change, error), (None, Some(LinkedFileError::Unsupported)));
    let (change, error) =
        operation(&library, || library.rename_linked_folder(format!("{root_path}/Locked"), "Other".into()));
    assert_eq!((change, error), (None, Some(LinkedFileError::Unsupported)));
    let (change, error) = operation(&library, || {
        library.move_linked_items(
            vec![LinkedFileTarget::Folder { path: format!("{root_path}/Locked") }],
            format!("{root_path}/Dest"),
        )
    });
    assert_eq!((change, error), (None, Some(LinkedFileError::Unsupported)));
    let (change, error) = operation(&library, || {
        library.move_linked_items(vec![LinkedFileTarget::Book { id: book.id.clone() }], format!("{root_path}/Dest"))
    });
    assert_eq!((change, error), (None, Some(LinkedFileError::Unsupported)));
    assert_eq!(provider.mutations(), before);
}

#[test]
fn moves_between_chosen_folders_are_unsupported() {
    let provider = FakeProvider::new();
    let a = provider.add_root("a", full());
    provider.add_folder(&a, "Inner", full());
    provider.add_book(&a, "a.epub", "reader.epub", full());
    let b = provider.add_root("b", full());
    provider.add_book(&b, "b.epub", "library2.epub", full());
    let (_dir, app, library) = setup(provider.clone());
    reconcile_many(&library, &provider, &["a", "b"]);
    let index = linked_index(&app);
    let book = index.books.iter().find(|b| b.path.to_string_lossy().ends_with("a.epub")).unwrap().clone();
    let root_a = core_source::folder(&book.path).unwrap().0.to_string_lossy().into_owned();
    let book_b = index.books.iter().find(|b| b.path.to_string_lossy().ends_with("b.epub")).unwrap().clone();
    let root_b = core_source::folder(&book_b.path).unwrap().0.to_string_lossy().into_owned();
    assert_ne!(root_a, root_b);
    let before = provider.mutations();

    let (change, error) = operation(&library, || {
        library.move_linked_items(vec![LinkedFileTarget::Book { id: book.id.clone() }], root_b.clone())
    });
    assert_eq!((change, error), (None, Some(LinkedFileError::Unsupported)));
    let (change, error) = operation(&library, || {
        library.move_linked_items(vec![LinkedFileTarget::Folder { path: format!("{root_a}/Inner") }], root_b.clone())
    });
    assert_eq!((change, error), (None, Some(LinkedFileError::Unsupported)));
    assert_eq!(provider.mutations(), before);
    let index = linked_index(&app);
    assert_eq!(index.books.iter().find(|b| b.id == book.id).unwrap().path, book.path);
    assert_eq!(index.books.iter().find(|b| b.id == book_b.id).unwrap().path, book_b.path);
}

#[test]
fn failed_move_never_claims_a_same_name_impostor_at_destination() {
    let provider = FakeProvider::new();
    let root = provider.add_root("a", full());
    provider.add_folder(&root, "Dest", full());
    provider.add_book(&root, "decoy.epub", "reader.epub", full());
    let (_dir, app, library) = setup(provider.clone());
    reconcile(&library, &provider, "a");
    let root_path = root_display(&app);
    let book = linked_index(&app).books[0].clone();
    app.store.save_book(&book.id, &BookState { progress: 5555, last_opened: 55, ..Default::default() }).unwrap();
    let original_doc = provider.id_at("a", &["decoy.epub"]).unwrap();
    provider.fail_move_with_impostor("decoy.epub");

    let (change, error) = operation(&library, || {
        library.move_linked_items(vec![LinkedFileTarget::Book { id: book.id.clone() }], format!("{root_path}/Dest"))
    });
    assert_eq!(change, None);
    assert_eq!(error, Some(LinkedFileError::Failed { message: "the provider is unavailable".into() }));
    assert_eq!(provider.id_at("a", &["decoy.epub"]), Some(original_doc.clone()));
    assert!(provider.has("a", &["Dest", "decoy.epub"]), "the impostor exists at the destination");
    assert_ne!(provider.id_at("a", &["Dest", "decoy.epub"]), Some(original_doc));
    let index = linked_index(&app);
    let book_after = index.books.iter().find(|b| b.id == book.id).unwrap();
    assert!(book_after.available && book_after.path == book.path);
    assert_eq!(book_after.annotation_id, book.annotation_id);
    assert_eq!(app.store.book(&book.id).progress, 5555);
    assert!(!index.books.iter().any(|b| b.available && b.path.to_string_lossy().contains("Dest/decoy.epub")));
}

#[test]
fn descendants_need_the_old_fingerprint_even_when_ids_are_stable() {
    for change_ids in [false, true] {
        descendant_with_new_bytes(change_ids);
    }
}

fn descendant_with_new_bytes(change_ids: bool) {
    let provider = FakeProvider::new();
    let root = provider.add_root("a", full());
    let old = provider.add_folder(&root, "Old", full());
    provider.add_book(&old, "reader.epub", "reader.epub", full());
    let (_dir, app, library) = setup(provider.clone());
    reconcile(&library, &provider, "a");
    let root_path = root_display(&app);
    let book = linked_index(&app).books[0].clone();
    app.store.save_book(&book.id, &BookState { progress: 8800, last_opened: 88, ..Default::default() }).unwrap();

    // The provider silently swaps bytes at the same name and timestamp.
    provider.set_path_ids(change_ids);
    provider.set_content_at("a", &["Old", "reader.epub"], "images.epub");
    let (change, error) =
        operation(&library, || library.rename_linked_folder(format!("{root_path}/Old"), "New".into()));
    assert_eq!(error, None);
    assert_eq!(change.unwrap().edits.len(), 1);
    assert!(provider.has("a", &["New", "reader.epub"]));
    let index = linked_index(&app);
    let old_entry = index.books.iter().find(|b| b.id == book.id).unwrap();
    assert!(!old_entry.available);
    assert!(index.books.iter().all(|b| !(b.available && b.path.to_string_lossy().contains("New/reader.epub"))));
    assert_eq!(app.store.book(&book.id).progress, 8800);
}

#[test]
fn undo_is_stale_after_target_metadata_changes() {
    let provider = FakeProvider::new();
    let root = provider.add_root("a", full());
    provider.add_folder(&root, "Dest", full());
    provider.add_book(&root, "seed.epub", "reader.epub", full());
    let (_dir, app, library) = setup(provider.clone());
    reconcile(&library, &provider, "a");
    let root_path = root_display(&app);
    let book = linked_index(&app).books[0].clone();
    let (change, error) = operation(&library, || {
        library.move_linked_items(vec![LinkedFileTarget::Book { id: book.id.clone() }], format!("{root_path}/Dest"))
    });
    assert_eq!(error, None);
    let undo_id = change.unwrap().undo.unwrap();
    provider.set_modified_at("a", &["Dest", "seed.epub"], Some(900));
    let before = provider.mutations();
    let (change, error) = operation(&library, || library.undo_linked_file_action(undo_id));
    assert_eq!(change, None);
    assert_eq!(error, Some(LinkedFileError::Stale));
    assert_eq!(provider.mutations(), before);
    assert!(provider.has("a", &["Dest", "seed.epub"]));
    assert!(!provider.has("a", &["seed.epub"]));
}

#[test]
fn overlapping_batch_targets_are_refused_before_mutation() {
    let provider = FakeProvider::new();
    let root = provider.add_root("a", full());
    let folder = provider.add_folder(&root, "A", full());
    provider.add_folder(&root, "Dest", full());
    provider.add_book(&folder, "a.epub", "reader.epub", full());
    let (_dir, app, library) = setup(provider.clone());
    reconcile(&library, &provider, "a");
    let root_path = root_display(&app);
    let book = linked_index(&app).books[0].clone();
    let before = provider.mutations();
    let (change, error) = operation(&library, || {
        library.move_linked_items(
            vec![
                LinkedFileTarget::Folder { path: format!("{root_path}/A") },
                LinkedFileTarget::Book { id: book.id.clone() },
            ],
            format!("{root_path}/Dest"),
        )
    });
    assert_eq!(change, None);
    assert!(matches!(error, Some(LinkedFileError::Failed { .. })));
    assert_eq!(provider.mutations(), before);
    assert!(provider.has("a", &["A", "a.epub"]));
    assert_eq!(linked_index(&app).books.iter().find(|b| b.id == book.id).unwrap().path, book.path);
}

#[test]
fn chosen_roots_including_nested_grants_are_protected() {
    let provider = FakeProvider::new();
    let root = provider.add_root("a", full());
    let container = provider.add_folder(&root, "Container", full());
    provider.add_folder(&container, "NestedRoot", full());
    provider.add_folder(&root, "Dest", full());
    provider.add_book(&root, "seed.epub", "reader.epub", full());
    let nested = provider.id_at("a", &["Container", "NestedRoot"]).unwrap();
    provider.add_root_at("b", &nested);
    let (_dir, app, library) = setup(provider.clone());
    reconcile(&library, &provider, "a");
    let folder_request = library
        .add_linked_folder(LinkedFolder { uri: FakeProvider::uri("b"), authority: "books".into(), label: "b".into() })
        .unwrap();
    wait_event(
        &library,
        |event| matches!(event, LibraryEvent::LinkedFolderSaved { request_id, .. } if *request_id == folder_request),
    );
    let root_path = root_display(&app);
    let before = provider.mutations();

    for (label, start) in [
        (
            "rename ancestor",
            Box::new({
                let library = library.clone();
                let path = format!("{root_path}/Container");
                move || library.rename_linked_folder(path.clone(), "Other".into())
            }) as Box<dyn FnOnce() -> Result<u64, MobileError>>,
        ),
        (
            "move ancestor",
            Box::new({
                let library = library.clone();
                let path = format!("{root_path}/Container");
                let dest = format!("{root_path}/Dest");
                move || library.move_linked_items(vec![LinkedFileTarget::Folder { path: path.clone() }], dest.clone())
            }),
        ),
        (
            "move nested root",
            Box::new({
                let library = library.clone();
                let path = format!("{root_path}/Container/NestedRoot");
                let dest = format!("{root_path}/Dest");
                move || library.move_linked_items(vec![LinkedFileTarget::Folder { path: path.clone() }], dest.clone())
            }),
        ),
        (
            "rename nested root",
            Box::new({
                let library = library.clone();
                let path = format!("{root_path}/Container/NestedRoot");
                move || library.rename_linked_folder(path.clone(), "Other".into())
            }),
        ),
    ] {
        let (change, error) = operation(&library, start);
        assert_eq!((change, error), (None, Some(LinkedFileError::RootProtected)), "{label}");
    }
    assert_eq!(provider.mutations(), before);
    assert!(provider.has("a", &["Container", "NestedRoot"]));
}

#[test]
fn dangerous_paths_and_unbounded_or_duplicate_provider_replies_are_refused() {
    let provider = FakeProvider::new();
    let root = provider.add_root("a", full());
    provider.add_folder(&root, "Old", full());
    provider.add_book(&root, "seed.epub", "reader.epub", full());
    let (_dir, app, library) = setup(provider.clone());
    reconcile(&library, &provider, "a");
    let root_path = root_display(&app);
    let before = provider.mutations();

    let (change, error) =
        operation(&library, || library.rename_linked_folder(format!("{root_path}/../Old"), "New".into()));
    assert_eq!((change, error), (None, Some(LinkedFileError::InvalidName)));
    let (change, error) =
        operation(&library, || library.create_linked_folder(format!("{root_path}/Old/."), "New".into()));
    assert_eq!((change, error), (None, Some(LinkedFileError::InvalidName)));
    let (_, error) = operation(&library, || library.create_linked_folder(root_path.clone(), "New.SDR".into()));
    assert_eq!(error, Some(LinkedFileError::InvalidName));
    let (_, error) = operation(&library, || library.rename_linked_folder(format!("{root_path}/Old"), "New.Sdr".into()));
    assert_eq!(error, Some(LinkedFileError::InvalidName));
    let deep = format!("{root_path}/{}", vec!["a"; 64].join("/"));
    let (change, error) = operation(&library, || library.create_linked_folder(deep, "New".into()));
    assert_eq!((change, error), (None, Some(LinkedFileError::InvalidName)));
    assert_eq!(provider.mutations(), before);

    let mut parent = root.clone();
    for _ in 0..63 {
        parent = provider.add_folder(&parent, "a", full());
    }
    let old = provider.id_at("a", &["Old"]).unwrap();
    provider.add_folder(&old, "nested", full());
    let destination = format!("{root_path}/{}", vec!["a"; 63].join("/"));
    let (_, error) = operation(&library, || {
        library.move_linked_items(vec![LinkedFileTarget::Folder { path: format!("{root_path}/Old") }], destination)
    });
    assert_eq!(error, Some(LinkedFileError::Unverifiable));
    assert_eq!(provider.mutations(), before);

    let seed = provider.id_at("a", &["seed.epub"]).unwrap();
    provider.duplicate_child(&root, &seed);
    let (change, error) =
        operation(&library, || library.rename_linked_folder(format!("{root_path}/Old"), "New".into()));
    assert_eq!((change, error), (None, Some(LinkedFileError::Unverifiable)));
    assert_eq!(provider.mutations(), before);

    let many = FakeProvider::new();
    let many_root = many.add_root("a", full());
    many.add_folder(&many_root, "Old", full());
    many.add_book(&many_root, "seed.epub", "reader.epub", full());
    let (_dir2, app2, library2) = setup(many.clone());
    reconcile(&library2, &many, "a");
    let root_path2 = root_display(&app2);
    many.add_many_books(&many_root, 10_000);
    let before_many = many.mutations();
    let (change, error) =
        operation(&library2, || library2.rename_linked_folder(format!("{root_path2}/Old"), "New".into()));
    assert_eq!((change, error), (None, Some(LinkedFileError::Unverifiable)));
    assert_eq!(many.mutations(), before_many);
}

#[test]
fn capability_checks_roots_nesting_collisions_and_stale_undo_fail_safely() {
    let provider = FakeProvider::new();
    let root = provider.add_root("a", full());
    provider.add_folder(&root, "Locked", none());
    let dest = provider.add_folder(&root, "Dest", full());
    let outer = provider.add_folder(&root, "Outer", full());
    provider.add_folder(&outer, "Inner", full());
    provider.add_book(&root, "loose.epub", "reader.epub", full());
    provider.add_book(&dest, "exists.epub", "reader.epub", full());
    let (_dir, app, library) = setup(provider.clone());
    reconcile(&library, &provider, "a");
    let root_path = root_display(&app);
    let index = linked_index(&app);
    let book = index.books.iter().find(|b| b.path.to_string_lossy().ends_with("loose.epub")).unwrap().clone();

    let before = provider.mutations();
    let (_, error) = operation(&library, || library.rename_linked_folder(root_path.clone(), "Nope".into()));
    assert_eq!(error, Some(LinkedFileError::RootProtected));
    let (_, error) = operation(&library, || {
        library
            .move_linked_items(vec![LinkedFileTarget::Folder { path: root_path.clone() }], format!("{root_path}/Dest"))
    });
    assert_eq!(error, Some(LinkedFileError::RootProtected));
    let (_, error) =
        operation(&library, || library.rename_linked_folder(format!("{root_path}/Locked"), "Other".into()));
    assert_eq!(error, Some(LinkedFileError::Unsupported));
    let (_, error) = operation(&library, || {
        library.move_linked_items(
            vec![LinkedFileTarget::Folder { path: format!("{root_path}/Locked") }],
            format!("{root_path}/Dest"),
        )
    });
    assert_eq!(error, Some(LinkedFileError::Unsupported));
    let (_, error) = operation(&library, || {
        library.move_linked_items(
            vec![LinkedFileTarget::Folder { path: format!("{root_path}/Outer") }],
            format!("{root_path}/Outer/Inner"),
        )
    });
    assert_eq!(error, Some(LinkedFileError::InsideItself));
    // A collision with a folder already in the destination.
    provider.add_folder(&dest, "Outer", full());
    let (_, error) = operation(&library, || {
        library.move_linked_items(
            vec![LinkedFileTarget::Folder { path: format!("{root_path}/Outer") }],
            format!("{root_path}/Dest"),
        )
    });
    assert_eq!(error, Some(LinkedFileError::AlreadyExists));
    let (_, error) = operation(&library, || {
        library.move_linked_items(vec![LinkedFileTarget::Book { id: book.id.clone() }], root_path.clone())
    });
    assert_eq!(error, Some(LinkedFileError::AlreadyHere));
    let (_, error) = operation(&library, || {
        library.move_linked_items(vec![LinkedFileTarget::Book { id: book.id.clone() }], "/books".into())
    });
    assert_eq!(error, Some(LinkedFileError::NotLinked));
    assert_eq!(provider.mutations(), before, "refused operations change nothing");

    // A successful rename, then a colliding name makes Undo refuse to overwrite.
    let (change, error) =
        operation(&library, || library.rename_linked_folder(format!("{root_path}/Dest"), "Dest2".into()));
    assert_eq!(error, None);
    let undo_id = change.unwrap().undo.unwrap();
    let root_id = provider.id_at("a", &[]).unwrap();
    provider.add_folder(&root_id, "Dest", full());
    let mutations = provider.mutations();
    let (change, error) = operation(&library, || library.undo_linked_file_action(undo_id));
    assert_eq!(change, None);
    assert_eq!(error, Some(LinkedFileError::AlreadyExists));
    assert_eq!(provider.mutations(), mutations);
    assert!(provider.has("a", &["Dest2"]));
    assert!(provider.has("a", &["Dest"]));
    // The recipe was consumed once; the next Undo is stale and changes nothing.
    let (change, error) = operation(&library, || library.undo_linked_file_action(undo_id));
    assert_eq!((change, error), (None, None));
}

#[test]
fn delete_preview_counts_every_folder_but_never_authorizes_recursive_deletion() {
    let provider = FakeProvider::new();
    let root = provider.add_root("a", full());
    let folder = provider.add_folder(&root, "Books", full());
    let sub = provider.add_folder(&folder, "Sub", full());
    provider.add_folder(&folder, "Empty", full());
    provider.add_book(&sub, "one.epub", "reader.epub", full());
    let (_dir, app, library) = setup(provider.clone());
    reconcile(&library, &provider, "a");
    let path = root_display(&app);
    let target = LinkedFileTarget::Folder { path: format!("{path}/Books") };
    let preview = |items| operation(&library, || library.preview_linked_delete(items));
    assert_eq!(preview(vec![LinkedFileTarget::Folder { path }]).1, Some(LinkedFileError::RootProtected));
    let counts = preview(vec![target.clone()]).0.unwrap().preview.unwrap();
    assert_eq!(counts, LinkedDeletePreview { books: 1, folders: 3, confirmation: None });
    let book = LinkedFileTarget::Book { id: linked_index(&app).books[0].id.clone() };
    assert_eq!(preview(vec![book, target.clone()]).1, Some(LinkedFileError::Unverifiable));
    for name in [".secret", "one.sdr", "unlisted.bin"] {
        let extra = if name.ends_with(".sdr") {
            provider.add_folder(&sub, name, full())
        } else {
            provider.add_book(&sub, name, "reader.epub", full())
        };
        assert_eq!(preview(vec![target.clone()]).1, Some(LinkedFileError::Unverifiable));
        provider.state.lock().unwrap().children.get_mut(&sub).unwrap().retain(|id| id != &extra);
    }
    provider.state.lock().unwrap().children.get_mut(&sub).unwrap().clear();
    assert_eq!(preview(vec![target]).1, Some(LinkedFileError::Unverifiable));
    assert_eq!(provider.mutations(), 0);
}

#[test]
fn deleting_the_last_book_keeps_its_parent_even_with_a_sidecar() {
    for nested in [false, true] {
        let provider = FakeProvider::new();
        let root = provider.add_root("a", full());
        let parent = if nested { provider.add_folder(&root, "Shelf", full()) } else { root };
        provider.add_book(&parent, "one.epub", "reader.epub", full());
        provider.add_folder(&parent, "one.sdr", full());
        let (_dir, app, library) = setup(provider.clone());
        reconcile(&library, &provider, "a");
        let book = linked_index(&app).books.remove(0);
        let folder = core_source::folder(&book.path).unwrap().1;
        let item = LinkedFileTarget::Book { id: book.id };
        let preview = operation(&library, || library.preview_linked_delete(vec![item])).0.unwrap();
        let token = preview.preview.unwrap().confirmation.unwrap();
        assert_eq!(operation(&library, || library.confirm_linked_delete(token)).1, None);
        assert!(linked_index(&app).empty_folders.contains(&folder));
    }
}

#[test]
fn delete_confirm_rechecks_content_and_only_clears_verified_successes() {
    let provider = FakeProvider::new();
    let root = provider.add_root("a", full());
    for name in ["one.epub", "revoked.epub", "replaced.epub"] {
        provider.add_book(&root, name, "reader.epub", full());
    }
    let (_dir, app, library) = setup(provider.clone());
    reconcile(&library, &provider, "a");
    let index = linked_index(&app);
    assert_eq!(index.books.len(), 3);
    let items = index
        .books
        .iter()
        .map(|book| {
            app.store.save_book(&book.id, &BookState { progress: 4200, ..Default::default() }).unwrap();
            LinkedFileTarget::Book { id: book.id.clone() }
        })
        .collect();
    let (change, error) = operation(&library, || library.preview_linked_delete(items));
    assert_eq!(error, None);
    let token = change.unwrap().preview.unwrap().confirmation.unwrap();
    provider.add_book(&root, "new.epub", "reader.epub", full());
    provider.add_folder(&root, "one.sdr", full());
    provider.set_content_at("a", &["replaced.epub"], "library2.epub");
    let confirm = || operation(&library, || library.confirm_linked_delete(token));
    let (change, error) = confirm();
    assert_eq!(error, None);
    let result = change.unwrap();
    assert_eq!(result.deleted_ids.len(), 1);
    assert_eq!(result.failures.len(), 2);
    assert!(result.failures.iter().any(|f| f.error == LinkedFileError::Access));
    assert!(result.failures.iter().any(|f| f.error == LinkedFileError::Unverifiable));
    for book in &index.books {
        let deleted = book.path.ends_with("one.epub");
        assert_eq!(result.deleted_ids.contains(&book.id), deleted);
        assert_eq!(app.store.book(&book.id).progress, if deleted { 0 } else { 4200 });
        assert_eq!(linked_index(&app).books.iter().any(|b| b.id == book.id), !deleted);
    }
    assert!(provider.has("a", &["new.epub"]) && provider.has("a", &["one.sdr"]));
    assert_eq!(confirm().1, Some(LinkedFileError::Stale));
    assert_eq!(provider.mutations(), 2);
}

#[test]
fn interrupted_mutation_requires_a_new_complete_scan_after_return() {
    let provider = FakeProvider::new();
    let root = provider.add_root("a", full());
    provider.add_book(&root, "reader.epub", "reader.epub", full());
    let (_dir, app, library) = setup(provider.clone());
    reconcile(&library, &provider, "a");
    let (release, wait) = std::sync::mpsc::channel();
    provider.state.lock().unwrap().hold_create = Some(wait);
    let path = root_display(&app);
    let request = library.create_linked_folder(path.clone(), "first".into()).unwrap();
    until("mutation started", || provider.mutations() == 1);
    library.stop_linking().unwrap();
    wait_event(
        &library,
        |e| matches!(e,LibraryEvent::LinkedFileEdited{request_id,error:Some(_),..} if *request_id==request),
    );
    let next = || operation(&library, || library.create_linked_folder(path.clone(), "second".into())).1;
    assert_eq!(next(), Some(LinkedFileError::Unverifiable));
    library.begin_linked_scan();
    release.send(()).unwrap();
    wait_event(&library, |e| matches!(e, LibraryEvent::LinkedRescan));
    reconcile(&library, &provider, "a");
    assert_eq!(next(), Some(LinkedFileError::Unverifiable));
    library.begin_linked_scan();
    reconcile(&library, &provider, "a");
    assert_eq!(next(), None);
    assert_eq!(provider.mutations(), 2);
}

#[test]
fn recovery_ends_with_a_scan_whose_only_failures_are_files_that_are_no_books() {
    let provider = FakeProvider::new();
    let root = provider.add_root("a", full());
    provider.add_book(&root, "reader.epub", "reader.epub", full());
    let cover = provider.add_book(&root, "cover.jpg", "russian.txt", full());
    provider.state.lock().unwrap().nodes.get_mut(&cover).unwrap().mime_type = Some("image/jpeg".into());
    let (_dir, app, library) = setup(provider.clone());
    reconcile(&library, &provider, "a");
    let (release, wait) = std::sync::mpsc::channel();
    provider.state.lock().unwrap().hold_create = Some(wait);
    let path = root_display(&app);
    let request = library.create_linked_folder(path.clone(), "first".into()).unwrap();
    until("mutation started", || provider.mutations() == 1);
    library.stop_linking().unwrap();
    wait_event(
        &library,
        |e| matches!(e,LibraryEvent::LinkedFileEdited{request_id,error:Some(_),..} if *request_id==request),
    );
    release.send(()).unwrap();
    wait_event(&library, |e| matches!(e, LibraryEvent::LinkedRescan));
    let next = || operation(&library, || library.create_linked_folder(path.clone(), "second".into())).1;

    // A document the provider gave no ID leaves the listing in doubt.
    let mut nameless = listing("a", &provider);
    nameless.documents.push(LinkedDocument { id: String::new(), ..nameless.documents[0].clone() });
    library.begin_linked_scan();
    let request = library.reconcile_links(vec![nameless], false).unwrap();
    wait_event(&library, |e| matches!(e, LibraryEvent::Linked { request_id, .. } if *request_id == request));
    assert_eq!(next(), Some(LinkedFileError::Unverifiable));

    // So does a file the provider doesn't let us read.
    let late = provider.add_book(&root, "late.epub", "reader.epub", full());
    {
        let mut state = provider.state.lock().unwrap();
        let node = state.nodes.get_mut(&late).unwrap();
        (node.content, node.modified_ms) = (None, None);
    }
    library.begin_linked_scan();
    reconcile(&library, &provider, "a");
    assert_eq!(next(), Some(LinkedFileError::Unverifiable));

    provider.state.lock().unwrap().children.get_mut(&root).unwrap().retain(|id| *id != late);
    library.begin_linked_scan();
    reconcile(&library, &provider, "a");
    assert_eq!(next(), None);
    assert_eq!(provider.mutations(), 2);
}

#[test]
fn failed_relist_keeps_verified_moves_and_invalidates_only_uncertain_books() {
    let provider = FakeProvider::new();
    let root = provider.add_root("a", full());
    provider.add_folder(&root, "Dest", full());
    provider.add_book(&root, "one.epub", "reader.epub", full());
    provider.add_book(&root, "two.epub", "library2.epub", full());
    let (_dir, app, library) = setup(provider.clone());
    reconcile(&library, &provider, "a");
    let books = linked_index(&app).books;
    let items = books.iter().map(|b| LinkedFileTarget::Book { id: b.id.clone() }).collect();
    provider.state.lock().unwrap().fail_listing_after = Some(2);
    let (change, error) =
        operation(&library, || library.move_linked_items(items, format!("{}/Dest", root_display(&app))));
    assert_eq!(error, None);
    let change = change.unwrap();
    assert_eq!(change.edits.len(), 1);
    assert_eq!(change.failures.len(), 1);
    let moved = linked_index(&app).books.into_iter().find(|b| b.id == books[0].id).unwrap();
    assert!(moved.path.parent().unwrap().ends_with("Dest"));
    assert!(core_source::open(&moved.path).is_ok());
    assert!(core_source::open(&books[1].path).is_err());
}

#[test]
fn undo_refuses_replaced_bytes_at_the_same_id_size_and_date() {
    let provider = FakeProvider::new();
    let root = provider.add_root("a", full());
    provider.add_folder(&root, "Dest", full());
    provider.add_book(&root, "one.epub", "reader.epub", full());
    let (_dir, app, library) = setup(provider.clone());
    reconcile(&library, &provider, "a");
    let items = vec![LinkedFileTarget::Book { id: linked_index(&app).books[0].id.clone() }];
    let (change, _) = operation(&library, || library.move_linked_items(items, format!("{}/Dest", root_display(&app))));
    let undo = change.unwrap().undo.unwrap();
    provider.set_content_at("a", &["Dest", "one.epub"], "images.epub");
    let (_, error) = operation(&library, || library.undo_linked_file_action(undo));
    assert_eq!(error, Some(LinkedFileError::Stale));
    assert_eq!(provider.mutations(), 1);
}

#[test]
fn a_folder_audiobook_stays_as_it_is_and_a_single_file_one_is_a_book_like_any() {
    let provider = FakeProvider::new();
    let root = provider.add_root("a", full());
    let shelf = provider.add_folder(&root, "Shelf", full());
    let dune = provider.add_folder(&shelf, "Dune", full());
    for name in ["1.mp3", "2.mp3", "text.epub"] {
        provider.add_book(&dune, name, "reader.epub", full());
    }
    provider.add_book(&shelf, "Whole.m4b", "reader.epub", full());
    provider.add_folder(&root, "Other", full());
    let (_dir, app, library) = setup(provider.clone());
    reconcile(&library, &provider, "a");
    let find = |name: &str| {
        let books = linked_index(&app).books;
        books.into_iter().find(|b| b.available && b.path.file_name().unwrap() == name)
    };
    until("the audiobook", || find("Dune").is_some());
    let path = root_display(&app);
    let item = |name: &str| LinkedFileTarget::Book { id: find(name).unwrap().id };
    let to = |item, folder: &str| {
        let destination = format!("{path}/{folder}");
        operation(&library, || library.move_linked_items(vec![item], destination))
    };
    for folder in ["Shelf", "Shelf/Dune"] {
        let target = LinkedFileTarget::Folder { path: format!("{path}/{folder}") };
        let refused = Some(LinkedFileError::Unsupported);
        assert_eq!(operation(&library, || library.preview_linked_delete(vec![target.clone()])).1, refused);
        assert_eq!(to(target, "Other").1, refused);
        assert_eq!(
            operation(&library, || library.rename_linked_folder(format!("{path}/{folder}"), "New".into())).1,
            refused
        );
    }
    assert_eq!(
        operation(&library, || library.preview_linked_delete(vec![item("Dune")])).1,
        Some(LinkedFileError::Unsupported)
    );
    assert_eq!(to(item("Dune"), "Other").1, Some(LinkedFileError::Unsupported));
    assert_eq!(provider.mutations(), 0);

    // The text leaves it a folder of tracks, not an empty one.
    assert_eq!(to(item("text.epub"), "Other").1, None);
    assert!(!linked_index(&app).empty_folders.iter().any(|folder| core_source::is_linked(folder)));
    let whole = item("Whole.m4b");
    assert_eq!(to(whole.clone(), "Other").1, None);
    assert_eq!(item("Whole.m4b"), whole);
    let preview = operation(&library, || library.preview_linked_delete(vec![whole])).0.unwrap();
    let token = preview.preview.unwrap().confirmation.unwrap();
    assert_eq!(operation(&library, || library.confirm_linked_delete(token)).1, None);
    assert!(!provider.has("a", &["Other", "Whole.m4b"]) && find("Dune").is_some());
}
