//! Markdown のドキュメントを、ブラウザで手早くプレビューする CLI。

use std::{
    fs,
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

use clap::Parser;
use pulldown_cmark::Options;

/// Markdown のドキュメントを、ブラウザで手早くプレビューする
#[derive(Parser, Debug)]
#[command(version, about)]
pub struct Cli {
    /// プレビューする Markdown ファイル
    pub path: PathBuf,
}

/// CLI の本体。ドキュメントをブラウザでプレビューする。
///
/// # Errors
///
/// ドキュメントのファイルが存在しないときや、サーバーを起動できないときにエラーを返す。
///
/// # Panics
///
/// Content-Type に ASCII 以外の文字が入っているとパニックする。
/// 自分で書いた定数しか入らないので、実際には起きない。
pub fn run(cli: &Cli) -> anyhow::Result<()> {
    if !cli.path.is_file() {
        let filename = cli.path.display();
        return Err(anyhow::anyhow!("{filename} not found"));
    }

    // サーバーを作る
    let server = tiny_http::Server::http("127.0.0.1:0").map_err(|e| anyhow::anyhow!(e))?;

    // OS が選んだポートを含む URL
    let url = format!("http://{}/", server.server_addr());

    println!("{url}");

    if let Err(e) = webbrowser::open(&url) {
        eprintln!("failed to open browser: {e}. Open {url} manually.");
    }

    for request in server.incoming_requests() {
        let Response {
            status,
            content_type,
            body,
        } = handle_request(&cli.path, request.url());

        let response = tiny_http::Response::from_data(body)
            .with_status_code(status)
            .with_header(tiny_http::Header::from_bytes("Content-Type", content_type).unwrap());

        if let Err(e) = request.respond(response) {
            eprintln!("{e}");
        }
    }

    Ok(())
}

/// Markdown を HTML の断片に変換する。
#[must_use]
pub fn markdown_to_html(markdown: &str) -> String {
    let options =
        Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
    let parser = pulldown_cmark::Parser::new_ext(markdown, options);
    let mut html_output = String::new();
    pulldown_cmark::html::push_html(&mut html_output, parser);
    html_output
}

/// ライブリロードのスクリプト。1 秒ごとに更新時刻を問い合わせ、変わっていたら再読み込みする。
///
/// JS の `{}` を `{{}}` と書かずに済むように、`format!` の外の定数にしている。
const LIVE_RELOAD_SCRIPT: &str = r#"<script>
let lastMtime = null;
setInterval(async () => {
  try {
    const res = await fetch("/__skimd/mtime");
    const mtime = await res.text();
    if (lastMtime !== null && mtime !== lastMtime) location.reload();
    lastMtime = mtime;
  } catch {
    // サーバーが止まっているときは、次の問い合わせを待つ
  }
}, 1000);
</script>"#;

/// HTML の断片をページ全体で包む。タイトルには `file_name` を使う。
#[must_use]
pub fn render_page(file_name: &str, html: &str) -> String {
    format!(
        r#"<!doctype html>
<html>
<head>
<meta charset="utf-8">
<meta name="color-scheme" content="light dark">
<title>{file_name}</title>
<link rel="stylesheet" href="https://cdnjs.cloudflare.com/ajax/libs/github-markdown-css/5.9.0/github-markdown.min.css" integrity="sha512-Ouq1+UcR9ENXndFyd/YA9i+ETLJmX3WoaMBF/nDzdqJbipKGL/SAbkO+qjDoxfD/dhZs4ZqgR9vXkolrK77xmQ==" crossorigin="anonymous" referrerpolicy="no-referrer">
<style>
.markdown-body {{
  box-sizing: border-box;
  min-width: 200px;
  max-width: 980px;
  margin: 0 auto;
  padding: 45px;
}}
@media (max-width: 767px) {{
  .markdown-body {{ padding: 15px; }}
}}
</style>
</head>
<body>
<article class="markdown-body">
{html}
</article>
{LIVE_RELOAD_SCRIPT}
</body>
</html>"#
    )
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
/// - `/`: ドキュメントのプレビュー
/// - `/__skimd/mtime`: ドキュメントの更新時刻(ライブリロード用)
/// - それ以外: ドキュメントのディレクトリからの相対パスにあるファイル(画像など)。
///   ディレクトリの外にあるファイルは、画像だけ返す(ADR 0003)
///
/// ファイルを読めないときや、返してはいけないファイルのときは 404 を返す。
#[must_use]
pub fn handle_request(doc_path: &Path, url_path: &str) -> Response {
    if url_path == "/" {
        return preview(doc_path);
    }

    // canonicalize でシンボリックリンクと `..` を解決し、実際のパスで判定する
    let Ok(doc) = doc_path.canonicalize() else {
        return not_found();
    };

    if url_path == "/__skimd/mtime" {
        return mtime(&doc);
    }

    let dir = doc.parent().unwrap_or(Path::new("/"));

    let Ok(path) = dir.join(url_path.trim_start_matches('/')).canonicalize() else {
        return not_found();
    };
    let content_type = content_type_of(&path);
    if !path.starts_with(dir) && !content_type.starts_with("image/") {
        return not_found();
    }

    let Ok(body) = fs::read(&path) else {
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

/// ドキュメントのプレビューを返す。
///
/// 読めないとき(消えた、書き込み途中で UTF-8 が壊れているなど)は、404 のエラーページを返す。
/// エラーページにもライブリロードのスクリプトが入るので、ファイルが戻れば表示も戻る。
fn preview(doc_path: &Path) -> Response {
    let filename = doc_path.file_name().unwrap_or_default().to_string_lossy();
    let Ok(content) = fs::read_to_string(doc_path) else {
        return Response {
            status: 404,
            content_type: "text/html; charset=utf-8",
            body: render_page(&filename, "<p>ファイルが見つかりません。</p>").into_bytes(),
        };
    };
    let html = markdown_to_html(&content);
    Response {
        status: 200,
        content_type: "text/html; charset=utf-8",
        body: render_page(&filename, &html).into_bytes(),
    }
}

/// ドキュメントの更新時刻を、UNIX エポックからのナノ秒の数字(文字列)で返す。
fn mtime(doc_path: &Path) -> Response {
    let Some(nanos) = modified_nanos(doc_path) else {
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
    use super::*;

    #[test]
    fn markdown_to_html_converts_heading1_to_h1() {
        assert_eq!(markdown_to_html("# Hello"), "<h1>Hello</h1>\n");
    }

    #[test]
    fn cli_definition_is_valid() {
        use clap::CommandFactory;
        Cli::command().debug_assert();
    }

    #[test]
    fn markdown_to_html_converts_table_to_table() {
        let markdown = "\
          | a | b |\n\
          |---|---|\n\
          | 1 | 2 |\n";
        assert!(markdown_to_html(markdown).contains("<table>"));
    }

    #[test]
    fn markdown_to_html_converts_strikethrough_to_del() {
        assert!(markdown_to_html("~~old~~").contains("<del>old</del>"));
    }

    #[test]
    fn markdown_to_html_converts_task_list_to_checkbox() {
        assert!(markdown_to_html("- [x] done").contains(r#"type="checkbox""#));
    }

    #[test]
    fn render_page_uses_title_as_page_title() {
        let page = render_page("doc.md", "<h1>Hi</h1>");

        assert!(page.contains("<title>doc.md</title>"));
    }

    #[test]
    fn render_page_starts_with_doctype() {
        assert!(render_page("doc.md", "").starts_with("<!doctype html>"));
    }

    #[test]
    fn render_page_declares_utf8() {
        assert!(render_page("doc.md", "").contains(r#"<meta charset="utf-8">"#));
    }

    #[test]
    fn render_page_links_github_markdown_css() {
        assert!(render_page("doc.md", "").contains("github-markdown-css/5.9.0/"));
    }

    #[test]
    fn render_page_wraps_body_in_markdown_body() {
        let page = render_page("doc.md", "<h1>Hi</h1>");
        assert!(page.contains("<article class=\"markdown-body\">\n<h1>Hi</h1>\n</article>"));
    }

    #[test]
    fn handle_request_root_returns_preview() {
        let doc = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/doc.md");
        let response = handle_request(&doc, "/");
        assert_eq!(response.status, 200);
        assert!(
            String::from_utf8(response.body)
                .unwrap()
                .contains("<h1>Hello</h1>")
        );
    }

    #[test]
    fn handle_request_returns_404_when_document_is_missing() {
        let doc = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/no-such-file.md");
        assert_eq!(handle_request(&doc, "/").status, 404);
    }

    #[test]
    fn handle_request_returns_image_next_to_document() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
        let response = handle_request(&dir.join("doc.md"), "/img.png");
        assert_eq!(response.status, 200);
        assert_eq!(response.content_type, "image/png");
        assert_eq!(response.body, fs::read(dir.join("img.png")).unwrap());
    }

    #[test]
    fn handle_request_rejects_non_image_outside_document_directory() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
        let response = handle_request(&dir.join("doc.md"), "/../cli.rs");
        assert_eq!(response.status, 404);
    }

    #[test]
    fn handle_request_returns_image_outside_document_directory() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
        let response = handle_request(&dir.join("sub/doc.md"), "/../img.png");
        assert_eq!(response.status, 200);
        assert_eq!(response.content_type, "image/png");
    }

    #[test]
    fn handle_request_judges_symlink_by_its_target() {
        // sub/evil.png は tests/cli.rs を指すシンボリックリンク
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
        let response = handle_request(&dir.join("sub/doc.md"), "/evil.png");
        assert_eq!(response.status, 404);
    }

    #[test]
    fn render_page_supports_dark_mode() {
        assert!(
            render_page("doc.md", "")
                .contains(r#"<meta name="color-scheme" content="light dark">"#)
        );
    }

    #[test]
    fn render_page_polls_mtime_for_live_reload() {
        assert!(render_page("doc.md", "").contains("/__skimd/mtime"));
    }

    #[test]
    fn handle_request_mtime_changes_when_document_is_modified() {
        let doc = std::env::temp_dir().join("skimd-mtime-test.md");
        fs::write(&doc, "# Hello").unwrap();
        let set_modified = |time| {
            fs::File::options()
                .write(true)
                .open(&doc)
                .unwrap()
                .set_modified(time)
                .unwrap();
        };

        // 1 秒以内の 2 回の保存も見分けられるように、1 ミリ秒だけずらす
        set_modified(UNIX_EPOCH);
        let before = handle_request(&doc, "/__skimd/mtime");
        set_modified(UNIX_EPOCH + std::time::Duration::from_millis(1));
        let after = handle_request(&doc, "/__skimd/mtime");

        assert_eq!(after.status, 200);
        assert_ne!(before.body, after.body);
    }

    #[test]
    fn handle_request_returns_error_page_that_keeps_polling_when_document_is_missing() {
        let doc = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/no-such-file.md");
        let response = handle_request(&doc, "/");
        assert_eq!(response.status, 404);
        assert!(
            String::from_utf8(response.body)
                .unwrap()
                .contains("/__skimd/mtime")
        );
    }
}
