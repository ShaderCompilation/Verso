//! The table of contents hierarchy and its initial folds, shared by the
//! readers. Entries are one flat list in page order; levels may skip.

use crate::document::TocEntry;

/// Each entry's parent (the nearest earlier entry with a lower level),
/// whether any entry has it as parent, and its depth (how many parents it
/// has). Levels may skip (1 → 3).
pub fn tree(toc: &[TocEntry]) -> (Vec<Option<usize>>, Vec<bool>, Vec<usize>) {
    let mut parent = vec![None; toc.len()];
    let mut has_children = vec![false; toc.len()];
    let mut depths = vec![0; toc.len()];
    let mut stack: Vec<usize> = Vec::new();
    for (i, e) in toc.iter().enumerate() {
        while stack.last().is_some_and(|&s| toc[s].level >= e.level) {
            stack.pop();
        }
        if let Some(&p) = stack.last() {
            parent[i] = Some(p);
            has_children[p] = true;
            depths[i] = depths[p] + 1;
        }
        stack.push(i);
    }
    (parent, has_children, depths)
}

/// Which entries open unfolded in a contents list of `per_page` rows that
/// opens at `current`: a table fitting on two pages opens unfolded, a longer
/// one opens on the top level except along the path to the entry holding
/// `current` and through a lone root wrapping the whole book.
pub fn initial_open(toc: &[TocEntry], current: usize, per_page: usize) -> Vec<bool> {
    let (parent, has_children, _) = tree(toc);
    let mut open = vec![toc.len() <= 2 * per_page; toc.len()];
    let current_entry = toc.iter().rposition(|e| e.page <= current);
    let mut ancestor = current_entry.and_then(|i| parent[i]);
    while let Some(a) = ancestor {
        open[a] = true;
        ancestor = parent[a];
    }
    // A lone root (the book's own title, say) would hide everything.
    let mut level: Vec<usize> = (0..toc.len()).filter(|&i| parent[i].is_none()).collect();
    while let [only] = level[..]
        && has_children[only]
    {
        open[only] = true;
        level = (only + 1..toc.len()).filter(|&i| parent[i] == Some(only)).collect();
    }
    open
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::Position;

    fn entry(title: &str, level: usize, page: usize) -> TocEntry {
        TocEntry { title: title.into(), level, page, position: Position(title.into()), y: None }
    }

    #[test]
    fn parents_skip_levels_and_initial_folds_open_the_current_path_and_lone_root() {
        let mut toc = vec![entry("Book", 1, 0)];
        for p in 0..20 {
            toc.push(entry(&format!("Part {p}"), 2, p * 10));
            for c in 0..3 {
                toc.push(entry(&format!("Part {p} ch {c}"), 4, p * 10 + c * 3 + 1));
            }
        }
        let (parent, has_children, depths) = tree(&toc);
        assert_eq!(parent[0], None);
        assert_eq!(parent[1], Some(0));
        assert_eq!(parent[2], Some(1));
        assert_eq!(depths[2], 2, "levels 2 → 4 still nest one step");
        assert!(has_children[0] && has_children[1] && !has_children[2]);

        // Long table: the lone root and the current entry's part (Part 5, page
        // 50) open; other parts stay folded.
        let open = initial_open(&toc, 54, 10);
        let part5 = 1 + 5 * 4;
        assert!(open[0] && open[part5], "the lone root and the current part");
        assert!(open.iter().enumerate().all(|(i, &o)| o == (i == 0 || i == part5)));
        // Short table: everything opens.
        assert!(initial_open(&toc[..5], 0, 10).into_iter().all(|o| o));
    }
}
