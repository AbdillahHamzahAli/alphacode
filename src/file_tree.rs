use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};

pub struct FileTree {
    root: PathBuf,
    expanded: BTreeSet<PathBuf>,
    children: HashMap<PathBuf, Vec<Entry>>,
}

struct Entry {
    path: PathBuf,
    is_dir: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub path: PathBuf,
    pub depth: usize,
    pub is_dir: bool,
    pub expanded: bool,
}

impl FileTree {
    pub fn new(root: PathBuf) -> Self {
        let children = HashMap::from([(root.clone(), read_entries(&root))]);
        Self {
            root,
            expanded: BTreeSet::new(),
            children,
        }
    }

    pub fn rows(&self) -> Vec<Row> {
        let mut rows = Vec::new();
        self.push_rows(&self.root, 0, &mut rows);
        rows
    }

    fn push_rows(&self, dir: &Path, depth: usize, rows: &mut Vec<Row>) {
        for entry in self.children.get(dir).into_iter().flatten() {
            let expanded = self.expanded.contains(&entry.path);
            rows.push(Row {
                path: entry.path.clone(),
                depth,
                is_dir: entry.is_dir,
                expanded,
            });
            if expanded {
                self.push_rows(&entry.path, depth + 1, rows);
            }
        }
    }

    pub fn toggle(&mut self, dir: &Path) {
        if !self.expanded.remove(dir) {
            self.expanded.insert(dir.to_path_buf());
            self.children
                .entry(dir.to_path_buf())
                .or_insert_with(|| read_entries(dir));
        }
    }

    pub fn refresh(&mut self) {
        self.children.retain(|dir, _| dir.is_dir());
        self.expanded.retain(|dir| self.children.contains_key(dir));
        for (dir, entries) in &mut self.children {
            *entries = read_entries(dir);
        }
    }
}

fn read_entries(dir: &Path) -> Vec<Entry> {
    let Ok(read_dir) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut entries: Vec<Entry> = read_dir
        .filter_map(Result::ok)
        .filter(|entry| entry.file_name() != ".git")
        .map(|entry| {
            let path = entry.path();
            Entry {
                is_dir: path.is_dir(),
                path,
            }
        })
        .collect();
    entries.sort_by_cached_key(|entry| {
        let name = entry.path.file_name().unwrap_or_default();
        (!entry.is_dir, name.to_string_lossy().to_lowercase())
    });
    entries
}

#[cfg(test)]
pub mod tests {
    use std::fs;

    use super::*;

    pub struct TempDir(pub PathBuf);

    impl TempDir {
        pub fn new(name: &str, files: &[&str]) -> Self {
            let root =
                std::env::temp_dir().join(format!("alphacode-{name}-{}", std::process::id()));
            for file in files {
                let path = root.join(file);
                if file.ends_with('/') {
                    fs::create_dir_all(path).unwrap();
                } else {
                    fs::create_dir_all(path.parent().unwrap()).unwrap();
                    fs::write(path, *file).unwrap();
                }
            }
            Self(root)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).ok();
        }
    }

    fn visible(tree: &FileTree) -> Vec<(String, usize)> {
        tree.rows()
            .into_iter()
            .map(|row| {
                let name = row.path.strip_prefix(&tree.root).unwrap();
                (name.to_string_lossy().into_owned(), row.depth)
            })
            .collect()
    }

    fn entries(names: &[(&str, usize)]) -> Vec<(String, usize)> {
        names
            .iter()
            .map(|(name, depth)| (name.to_string(), *depth))
            .collect()
    }

    #[test]
    fn lists_directories_first_then_names_case_insensitively_without_git() {
        let dir = TempDir::new(
            "sort",
            &["b.txt", "A.txt", "Zeta/", "alpha/", ".git/HEAD", "C"],
        );
        let tree = FileTree::new(dir.0.clone());
        assert_eq!(
            visible(&tree),
            entries(&[
                ("alpha", 0),
                ("Zeta", 0),
                ("A.txt", 0),
                ("b.txt", 0),
                ("C", 0)
            ])
        );
        let rows = tree.rows();
        assert!(rows[0].is_dir && !rows[0].expanded);
        assert!(!rows[2].is_dir);
    }

    #[test]
    fn shows_children_only_of_expanded_directories() {
        let dir = TempDir::new(
            "expand",
            &["src/main.rs", "src/ui/view.rs", "docs/guide.md", "top.txt"],
        );
        let mut tree = FileTree::new(dir.0.clone());
        assert_eq!(
            visible(&tree),
            entries(&[("docs", 0), ("src", 0), ("top.txt", 0)])
        );

        tree.toggle(&dir.0.join("src"));
        tree.toggle(&dir.0.join("src/ui"));
        assert_eq!(
            visible(&tree),
            entries(&[
                ("docs", 0),
                ("src", 0),
                ("src/ui", 1),
                ("src/ui/view.rs", 2),
                ("src/main.rs", 1),
                ("top.txt", 0)
            ])
        );
        assert!(tree.rows()[1].expanded);
    }

    #[test]
    fn toggle_collapses_an_expanded_directory() {
        let dir = TempDir::new("collapse", &["src/main.rs", "top.txt"]);
        let mut tree = FileTree::new(dir.0.clone());
        tree.toggle(&dir.0.join("src"));
        tree.toggle(&dir.0.join("src"));
        assert_eq!(visible(&tree), entries(&[("src", 0), ("top.txt", 0)]));
        assert!(!tree.rows()[0].expanded);
    }

    #[test]
    fn refresh_picks_up_new_files_and_drops_vanished_directories() {
        let dir = TempDir::new("refresh", &["src/main.rs", "old/file.txt"]);
        let mut tree = FileTree::new(dir.0.clone());
        tree.toggle(&dir.0.join("src"));
        tree.toggle(&dir.0.join("old"));

        fs::write(dir.0.join("src/lib.rs"), "").unwrap();
        fs::write(dir.0.join("new.txt"), "").unwrap();
        fs::remove_dir_all(dir.0.join("old")).unwrap();
        tree.refresh();

        assert_eq!(
            visible(&tree),
            entries(&[
                ("src", 0),
                ("src/lib.rs", 1),
                ("src/main.rs", 1),
                ("new.txt", 0)
            ])
        );

        fs::create_dir_all(dir.0.join("old")).unwrap();
        tree.refresh();
        assert_eq!(tree.rows()[0].path, dir.0.join("old"));
        assert!(!tree.rows()[0].expanded);
    }

    #[cfg(unix)]
    #[test]
    fn unreadable_directory_shows_as_empty() {
        use std::os::unix::fs::PermissionsExt;

        let dir = TempDir::new("unreadable", &["locked/secret.txt", "a.txt"]);
        let locked = dir.0.join("locked");
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
        let mut tree = FileTree::new(dir.0.clone());
        tree.toggle(&locked);
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();

        assert_eq!(visible(&tree), entries(&[("locked", 0), ("a.txt", 0)]));
        assert!(tree.rows()[0].expanded);
    }
}
