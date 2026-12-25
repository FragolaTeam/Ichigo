use std::path::{Path, PathBuf};

/// Depth-first search below `root` for a file whose name satisfies `wanted`.
///
/// Directories at most `max_depth` levels below `root` are read (the root itself is level 0),
/// and a directory is only entered when `enter` accepts its path.
pub fn find_file(
    root: &Path,
    max_depth: u8,
    enter: impl Fn(&Path) -> bool,
    wanted: impl Fn(&str) -> bool,
) -> Option<PathBuf> {
    let mut stack = vec![(root.to_path_buf(), 0u8)];
    while let Some((dir, depth)) = stack.pop() {
        if depth > max_depth {
            continue;
        }
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            // `file_type` does not follow symlinks; only pay for a `stat` when it is one.
            let kind = match entry.file_type() {
                Ok(kind) if kind.is_symlink() => path.metadata().map(|meta| meta.file_type()),
                other => other,
            };
            let Ok(kind) = kind else {
                continue;
            };
            if kind.is_file() {
                if path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(&wanted)
                {
                    return Some(path);
                }
            } else if kind.is_dir() && enter(&path) {
                stack.push((path, depth + 1));
            }
        }
    }
    None
}

/// Total size in bytes of the regular files below `path` (symbolic links are not followed).
///
/// Unreadable folders and files count as 0: this is a size to show, not a check.
pub fn dir_size(path: &Path) -> u64 {
    let Ok(entries) = std::fs::read_dir(path) else {
        return 0;
    };
    entries
        .filter_map(Result::ok)
        .map(|entry| match entry.file_type() {
            Ok(kind) if kind.is_dir() => dir_size(&entry.path()),
            Ok(kind) if kind.is_file() => entry.metadata().map(|m| m.len()).unwrap_or(0),
            _ => 0,
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    /// A scratch folder that is removed when the test ends, even if it fails.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            let dir =
                std::env::temp_dir().join(format!("ichigo-core-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).expect("scratch folder");
            Scratch(dir)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn dir_size_of_a_missing_folder_is_zero() {
        assert_eq!(dir_size(Path::new("/definitely/not/here")), 0);
    }

    #[test]
    fn dir_size_sums_nested_files() {
        let scratch = Scratch::new("sum");
        fs::create_dir_all(scratch.0.join("a/b")).expect("nested folders");
        fs::write(scratch.0.join("top"), [0u8; 10]).expect("file");
        fs::write(scratch.0.join("a/mid"), [0u8; 20]).expect("file");
        fs::write(scratch.0.join("a/b/deep"), [0u8; 30]).expect("file");
        assert_eq!(dir_size(&scratch.0), 60);
    }

    #[cfg(unix)]
    #[test]
    fn dir_size_does_not_follow_symbolic_links() {
        let scratch = Scratch::new("links");
        fs::create_dir_all(scratch.0.join("real")).expect("folder");
        fs::write(scratch.0.join("real/file"), [0u8; 100]).expect("file");
        std::os::unix::fs::symlink(scratch.0.join("real"), scratch.0.join("link")).expect("link");
        assert_eq!(dir_size(&scratch.0), 100);
    }
}
