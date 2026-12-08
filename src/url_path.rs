//! URL のパスと、ファイルの絶対パスを変換する(ADR 0004)。ファイルもネットワークも扱わない。

use std::path::{Path, PathBuf};

use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, percent_decode_str, utf8_percent_encode};

/// URL のパスで、`%20` のようにエンコードする ASCII 文字の集合。
/// 英数字以外をすべてエンコードし、パスに使う `/` などは残す。ASCII 以外(日本語など)は常にエンコードされる。
const ENCODE_IN_URL_PATH: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'/')
    .remove(b'.')
    .remove(b'-')
    .remove(b'_')
    .remove(b'~');

/// ファイルの絶対パスを、そのファイルを指す URL のパスにする。
#[must_use]
pub fn url_path_of(path: &Path) -> String {
    utf8_percent_encode(&path.to_string_lossy(), ENCODE_IN_URL_PATH).to_string()
}

/// URL のパスを、ファイルの絶対パスに戻す。`url_path_of` の逆。
///
/// UTF-8 として読めない部分は `�` に置き換える。そのようなファイルは見つからないので、404 になる。
#[must_use]
pub fn path_of(url_path: &str) -> PathBuf {
    PathBuf::from(&*percent_decode_str(url_path).decode_utf8_lossy())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_path_of_percent_encodes_space_and_non_ascii() {
        assert_eq!(url_path_of(Path::new("/a b/名.md")), "/a%20b/%E5%90%8D.md");
    }

    #[test]
    fn path_of_decodes_percent_encoded_path() {
        assert_eq!(path_of("/a%20b/%E5%90%8D.md"), Path::new("/a b/名.md"));
    }

    #[test]
    fn path_of_reverses_url_path_of() {
        let path = Path::new("/docs/#1 & 100%.md");
        assert_eq!(path_of(&url_path_of(path)), path);
    }
}
