//! ファイルの絶対パスを、URL のパスにする(ADR 0011)。URL から戻すのは axum の `Path` に任せる。ファイルもネットワークも扱わない。

use std::path::Path;

use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn url_path_of_percent_encodes_space_and_non_ascii() {
        assert_eq!(url_path_of(Path::new("/a b/名.md")), "/a%20b/%E5%90%8D.md");
    }
}
