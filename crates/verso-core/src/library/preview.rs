//! What a folder's tile shows of the books in it.
use serde::{Deserialize, Serialize};

/// What a folder tile in Collections shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FolderPreview {
    /// A 2×2 grid of four covers. Disabled for now: it isn't in `OFFERED`,
    /// so Settings doesn't show it and a saved choice reads as the default.
    Covers,
    /// Three covers, each shifted behind the one in front.
    #[default]
    Stack,
    /// The cover of the book read most recently, under a folder tab.
    Latest,
    /// The folder icon and count.
    Icon,
}
impl FolderPreview {
    /// Every mode, including disabled ones, for tests.
    pub const ALL: [FolderPreview; 4] =
        [FolderPreview::Covers, FolderPreview::Stack, FolderPreview::Latest, FolderPreview::Icon];
    /// The modes Settings offers, in its order. Covers is left out until its
    /// grid looks right on the panel; add it back
    /// here, with its label in Settings, to enable it again.
    pub const OFFERED: [FolderPreview; 3] = [FolderPreview::Stack, FolderPreview::Latest, FolderPreview::Icon];
    /// How many of a folder's preview books the tile shows: a prefix of its pick.
    pub fn slots(self) -> usize {
        match self {
            FolderPreview::Covers => 4,
            FolderPreview::Stack => 3,
            FolderPreview::Latest => 1,
            FolderPreview::Icon => 0,
        }
    }
}
