//! ルート(skimd に指定したディレクトリ)の中にある Markdown ファイルを探す。

use std::path::{Path, PathBuf};

use ignore::WalkBuilder;

/// ルートの配下にある `.md` を、ルートからの相対パスで、名前順に返す。
///
/// 次のものは除く。
/// - ignore クレートが既定で除くもの。ripgrep と同じで、`.` で始まるものと、
///   Git リポジトリの中で `.gitignore` などが無視するもの
/// - シンボリックリンク
#[must_use]
pub fn markdown_files(root: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = WalkBuilder::new(root)
        .build()
        .flatten()
        // シンボリックリンクの file_type はリンク自身のものなので、is_file にならない
        .filter(|entry| entry.file_type().is_some_and(|t| t.is_file()))
        .filter_map(|entry| entry.path().strip_prefix(root).ok().map(Path::to_path_buf))
        .filter(|path| is_markdown(path))
        .collect();
    files.sort();
    files
}

/// 拡張子が `.md` なら `true`。
#[must_use]
pub fn is_markdown(path: &Path) -> bool {
    path.extension().is_some_and(|ext| ext == "md")
}

/// ディレクトリを指定したときに、最初に開くファイル。
/// ルートの直下に `README.md` があればそれ、なければ一覧の先頭。一覧が空なら `None`。
#[must_use]
pub fn start_page(files: &[PathBuf]) -> Option<&Path> {
    files
        .iter()
        .find(|file| *file == Path::new("README.md"))
        .or(files.first())
        .map(PathBuf::as_path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markdown_files_lists_markdown_under_root_as_relative_paths() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
        assert_eq!(
            markdown_files(&root),
            [
                PathBuf::from("doc.md"),
                PathBuf::from("sub/doc.md"),
                PathBuf::from("sub/名前.md"),
            ]
        );
    }

    #[test]
    fn markdown_files_excludes_files_ignored_by_gitignore() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
        assert!(!markdown_files(&root).contains(&PathBuf::from("ignored.md")));
    }

    #[test]
    fn start_page_prefers_readme() {
        let files = [PathBuf::from("a.md"), PathBuf::from("README.md")];
        assert_eq!(start_page(&files), Some(Path::new("README.md")));
    }

    #[test]
    fn start_page_ignores_readme_in_subdirectory() {
        let files = [PathBuf::from("a.md"), PathBuf::from("sub/README.md")];
        assert_eq!(start_page(&files), Some(Path::new("a.md")));
    }

    #[test]
    fn start_page_is_none_when_there_is_no_markdown() {
        assert_eq!(start_page(&[]), None);
    }
}
