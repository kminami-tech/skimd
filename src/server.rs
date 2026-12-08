//! ブラウザから届いたリクエストに答える。

use std::{fs, path::Path, time::UNIX_EPOCH};

use crate::{
    page::{markdown_to_html, render_file_list, render_page},
    root::{is_markdown, markdown_files},
    url_path::{path_of, url_path_of},
};

/// プレビューを配信するサーバー。
///
/// `tiny_http` をこのモジュールの外に見せないために包んでいる(ADR 0002)。
pub struct Server {
    inner: tiny_http::Server,
}

impl Server {
    /// `127.0.0.1` の、OS が選んだ空きポートで待ち受けを始める。
    ///
    /// # Errors
    ///
    /// 待ち受けを始められないときにエラーを返す。
    pub fn bind() -> anyhow::Result<Self> {
        let inner = tiny_http::Server::http("127.0.0.1:0").map_err(|e| anyhow::anyhow!(e))?;
        Ok(Self { inner })
    }

    /// `path` のファイルをブラウザで開く URL。OS が選んだポートを含む。
    /// `path` は絶対パスで渡す。
    #[must_use]
    pub fn url(&self, path: &Path) -> String {
        format!("http://{}{}", self.inner.server_addr(), url_path_of(path))
    }

    /// 届いたリクエストに、1 つずつ答え続ける。サーバーが止まるまで戻らない。
    ///
    /// `root` は、ルートを canonicalize したもの。
    ///
    /// # Panics
    ///
    /// Content-Type に ASCII 以外の文字が入っているとパニックする。
    /// 自分で書いた定数しか入らないので、実際には起きない。
    pub fn serve(&self, root: &Path) {
        for request in self.inner.incoming_requests() {
            let Response {
                status,
                content_type,
                body,
            } = handle_request(root, request.url());

            let response = tiny_http::Response::from_data(body)
                .with_status_code(status)
                .with_header(tiny_http::Header::from_bytes("Content-Type", content_type).unwrap());

            if let Err(e) = request.respond(response) {
                eprintln!("{e}");
            }
        }
    }
}

/// ブラウザに返すレスポンス。
pub struct Response {
    /// HTTP のステータスコード。200 は成功。
    pub status: u16,
    /// 中身の種類。`image/png` など。
    pub content_type: &'static str,
    /// 返す中身。画像も返せるように、文字列ではなくバイト列にしている。
    pub body: Vec<u8>,
}

/// ブラウザから届いた URL のパスに応じて、レスポンスを作る。
///
/// URL のパスは、ファイルの絶対パスそのもの(ADR 0004)。
///
/// - `.md` のファイル: そのファイルのプレビュー。ルートの配下の `.md` の一覧を、左に付ける
/// - `/__skimd/mtime` + ファイルのパス: そのファイルの更新時刻(ライブリロード用)
/// - それ以外のファイル: ファイルの中身(画像など)
///
/// `root`(ルートを canonicalize したもの)の外にあるファイルは、画像と `.md` だけ返す(ADR 0006)。
/// ファイルを読めないときや、返してはいけないファイルのときは 404 を返す。
#[must_use]
pub fn handle_request(root: &Path, url_path: &str) -> Response {
    let (url_path, wants_mtime) = match url_path.strip_prefix("/__skimd/mtime") {
        Some(rest) => (rest, true),
        None => (url_path, false),
    };
    let path = path_of(url_path);

    // canonicalize でシンボリックリンクと `..` を解決し、実際のパスで判定する
    let Ok(real_path) = path.canonicalize() else {
        // 保存の途中でファイルが消えていても、エラーページからライブリロードを続けられるようにする
        return if !wants_mtime && is_markdown(&path) {
            preview(root, &path)
        } else {
            not_found()
        };
    };
    let content_type = content_type_of(&real_path);
    let is_markdown = is_markdown(&real_path);
    if !real_path.starts_with(root) && !is_markdown && !content_type.starts_with("image/") {
        return not_found();
    }

    if wants_mtime {
        return mtime(&real_path);
    }
    if is_markdown {
        return preview(root, &real_path);
    }

    let Ok(body) = fs::read(&real_path) else {
        return not_found();
    };

    Response {
        status: 200,
        content_type,
        body,
    }
}

fn content_type_of(path: &Path) -> &'static str {
    match path.extension().and_then(|ext| ext.to_str()) {
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        Some("svg") => "image/svg+xml",
        _ => "application/octet-stream",
    }
}

/// Markdown のファイルのプレビューを返す。ルートの配下の `.md` の一覧を付ける。
///
/// 読めないとき(消えた、書き込み途中で UTF-8 が壊れているなど)は、404 のエラーページを返す。
/// エラーページにもライブリロードのスクリプトが入るので、ファイルが戻れば表示も戻る。
fn preview(root: &Path, path: &Path) -> Response {
    let filename = path.file_name().unwrap_or_default().to_string_lossy();
    let file_list = render_file_list(root, &markdown_files(root), path);
    let Ok(content) = fs::read_to_string(path) else {
        return Response {
            status: 404,
            content_type: "text/html; charset=utf-8",
            body: render_page(&filename, &file_list, "<p>ファイルが見つかりません。</p>")
                .into_bytes(),
        };
    };
    let html = markdown_to_html(&content);
    Response {
        status: 200,
        content_type: "text/html; charset=utf-8",
        body: render_page(&filename, &file_list, &html).into_bytes(),
    }
}

/// ファイルの更新時刻を、UNIX エポックからのナノ秒の数字(文字列)で返す。
fn mtime(path: &Path) -> Response {
    let Some(nanos) = modified_nanos(path) else {
        return not_found();
    };
    Response {
        status: 200,
        content_type: "text/plain; charset=utf-8",
        body: nanos.to_string().into_bytes(),
    }
}

/// 更新時刻を、UNIX エポックからのナノ秒で返す。取れなければ `None`。
///
/// 秒単位だと、1 秒以内に 2 回保存されたときに変更を見逃すので、ナノ秒にしている。
fn modified_nanos(path: &Path) -> Option<u128> {
    let modified = fs::metadata(path).ok()?.modified().ok()?;
    Some(modified.duration_since(UNIX_EPOCH).ok()?.as_nanos())
}

fn not_found() -> Response {
    Response {
        status: 404,
        content_type: "text/plain; charset=utf-8",
        body: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    /// テスト用のファイルがあるディレクトリ。`handle_request` に渡せるように canonicalize しておく。
    fn fixtures() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .canonicalize()
            .unwrap()
    }

    /// `root` をルートとして、`path` のファイルをリクエストする。
    fn get(root: &Path, path: &Path) -> Response {
        handle_request(root, &url_path_of(path))
    }

    fn body_text(response: Response) -> String {
        String::from_utf8(response.body).unwrap()
    }

    #[test]
    fn handle_request_returns_preview_of_document() {
        let dir = fixtures();
        let response = get(&dir, &dir.join("doc.md"));
        assert_eq!(response.status, 200);
        assert!(body_text(response).contains("<h1>Hello</h1>"));
    }

    #[test]
    fn handle_request_returns_preview_with_file_list_of_root() {
        let dir = fixtures();
        let body = body_text(get(&dir, &dir.join("doc.md")));
        assert!(body.contains(r#"<nav class="file-list">"#));
        assert!(body.contains(&format!(
            r#"href="{}""#,
            url_path_of(&dir.join("sub/doc.md"))
        )));
    }

    #[test]
    fn handle_request_returns_preview_of_markdown_in_subdirectory() {
        let dir = fixtures();
        let response = get(&dir, &dir.join("sub/doc.md"));
        assert_eq!(response.status, 200);
        assert_eq!(response.content_type, "text/html; charset=utf-8");
        assert!(body_text(response).contains("<h1>Sub</h1>"));
    }

    #[test]
    fn handle_request_returns_preview_of_markdown_outside_root() {
        let dir = fixtures();
        let response = get(&dir.join("sub"), &dir.join("doc.md"));
        assert_eq!(response.status, 200);
        assert!(body_text(response).contains("<h1>Hello</h1>"));
    }

    #[test]
    fn handle_request_decodes_percent_encoded_path() {
        let dir = fixtures();
        // `名前.md` をパーセントエンコードしたもの
        let url = format!("{}/sub/%E5%90%8D%E5%89%8D.md", url_path_of(&dir));
        let response = handle_request(&dir, &url);
        assert_eq!(response.status, 200);
        assert!(body_text(response).contains("<h1>Name</h1>"));
    }

    #[test]
    fn handle_request_returns_error_page_that_keeps_polling_when_markdown_is_missing() {
        let dir = fixtures();
        let response = get(&dir, &dir.join("no-such-file.md"));
        assert_eq!(response.status, 404);
        assert!(body_text(response).contains("/__skimd/mtime"));
    }

    #[test]
    fn handle_request_returns_image_in_root() {
        let dir = fixtures();
        let response = get(&dir, &dir.join("img.png"));
        assert_eq!(response.status, 200);
        assert_eq!(response.content_type, "image/png");
        assert_eq!(response.body, fs::read(dir.join("img.png")).unwrap());
    }

    #[test]
    fn handle_request_rejects_non_image_outside_root() {
        let dir = fixtures();
        let response = get(&dir, &dir.parent().unwrap().join("cli.rs"));
        assert_eq!(response.status, 404);
    }

    #[test]
    fn handle_request_returns_image_outside_root() {
        let dir = fixtures();
        let response = get(&dir.join("sub"), &dir.join("img.png"));
        assert_eq!(response.status, 200);
        assert_eq!(response.content_type, "image/png");
    }

    #[test]
    fn handle_request_judges_symlink_by_its_target() {
        // sub/evil.png は tests/cli.rs を指すシンボリックリンク
        let dir = fixtures().join("sub");
        let response = get(&dir, &dir.join("evil.png"));
        assert_eq!(response.status, 404);
    }

    #[test]
    fn handle_request_mtime_changes_when_markdown_is_modified() {
        let dir = std::env::temp_dir().canonicalize().unwrap();
        let doc = dir.join("skimd-mtime-test.md");
        fs::write(&doc, "# Hello").unwrap();
        let set_modified = |time| {
            fs::File::options()
                .write(true)
                .open(&doc)
                .unwrap()
                .set_modified(time)
                .unwrap();
        };
        let url = format!("/__skimd/mtime{}", url_path_of(&doc));

        // 1 秒以内の 2 回の保存も見分けられるように、1 ミリ秒だけずらす
        set_modified(UNIX_EPOCH);
        let before = handle_request(&dir, &url);
        set_modified(UNIX_EPOCH + std::time::Duration::from_millis(1));
        let after = handle_request(&dir, &url);

        assert_eq!(after.status, 200);
        assert_ne!(before.body, after.body);
    }
}
