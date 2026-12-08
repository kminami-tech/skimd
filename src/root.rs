//! ルート(skimd に指定したディレクトリ)の中にある Markdown ファイルを探す。

use std::{
    fs,
    path::{Path, PathBuf},
};

/// ルートの配下にある `.md` を、ルートからの相対パスで、名前順に返す。
///
/// - `.` で始まるファイルとディレクトリは除く(`.git` など)
/// - シンボリックリンクはたどらない。リンクがループしていても止まるようにするため
/// - 読めないディレクトリは飛ばす
// ponytail: 開くたびに配下を全部たどる。node_modules や target のような大きいディレクトリがあると遅い。
// 困ったら .gitignore に従って除く
#[must_use]
pub fn markdown_files(root: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    collect_markdown_files(root, Path::new(""), &mut files);
    files.sort();
    files
}

/// `root.join(relative)` の中を調べ、見つけた `.md` の相対パスを `files` に足す。
fn collect_markdown_files(root: &Path, relative: &Path, files: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(root.join(relative)) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        if name.to_string_lossy().starts_with('.') {
            continue;
        }
        let path = relative.join(&name);
        // DirEntry::file_type はシンボリックリンクをたどらない。リンクは dir でも file でもない
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_dir() {
            collect_markdown_files(root, &path, files);
        } else if file_type.is_file() && is_markdown(&path) {
            files.push(path);
        }
    }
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
