//! ブラウザから届いたリクエストに答える。
//!
//! URL は先頭の 1 段で役割を分け、その後ろにファイルの絶対パスを続ける(ADR 0011)。
//!
//! | URL | 返すもの |
//! | --- | --- |
//! | `/view/` + パス | `.md` のプレビュー |
//! | `/files/` + パス | ファイルそのもの(画像など) |
//! | `/events/` + パス | そのファイルの変更の通知(SSE) |
//! | `/assets/` + ファイル名 | 埋め込んだ CSS と JS のライブラリ(ADR 0012) |

use std::{
    convert::Infallible,
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

use axum::{
    Router,
    extract::{self, State},
    http::{StatusCode, header},
    response::{
        Html, IntoResponse, Redirect, Response,
        sse::{Event, KeepAlive, Sse},
    },
    routing::get,
};
use tokio_stream::{Stream, StreamExt, wrappers::UnboundedReceiverStream};

use crate::{
    page::{markdown_to_html, render_file_list, render_page},
    root::{is_markdown, markdown_files},
    url_path::url_path_of,
};

/// `port` で動くサーバーで、`path` のファイルのプレビューを開く URL。`path` は絶対パスで渡す。
#[must_use]
pub fn url(port: u16, path: &Path) -> String {
    format!("http://127.0.0.1:{port}/view{}", url_path_of(path))
}

/// プレビューを配信するサーバー(ADR 0009)。
pub struct Server {
    listener: std::net::TcpListener,
    port: u16,
}

impl Server {
    /// `127.0.0.1` の、OS が選んだ空きポートで待ち受けを始める。
    ///
    /// # Errors
    ///
    /// 待ち受けを始められないときにエラーを返す。
    pub fn bind() -> anyhow::Result<Self> {
        let listener = std::net::TcpListener::bind("127.0.0.1:0")?;
        // tokio に渡すには、ノンブロッキングにしておく必要がある
        listener.set_nonblocking(true)?;
        let port = listener.local_addr()?.port();
        Ok(Self { listener, port })
    }

    /// OS が選んだポート。
    #[must_use]
    pub fn port(&self) -> u16 {
        self.port
    }

    /// リクエストに答え続ける。サーバーが止まるまで戻らない。
    ///
    /// `root` は、ルートを canonicalize したもの。
    ///
    /// # Errors
    ///
    /// 非同期のランタイムを作れないときや、待ち受けが失敗したときにエラーを返す。
    pub fn serve(self, root: &Path) -> anyhow::Result<()> {
        let app = app(root.to_path_buf());
        tokio::runtime::Runtime::new()?.block_on(async {
            let listener = tokio::net::TcpListener::from_std(self.listener)?;
            axum::serve(listener, app).await
        })?;
        Ok(())
    }
}

/// URL とハンドラーの対応。`root` は、ルートを canonicalize したもの。
fn app(root: PathBuf) -> Router {
    Router::new()
        .route("/view/{*path}", get(view))
        .route("/files/{*path}", get(file))
        .route("/events/{*path}", get(events))
        .route("/assets/{name}", get(asset))
        .with_state(Arc::new(root))
}

/// ルーターが取り出したパス(URL の先頭の 1 段より後ろ)を、絶対パスにする。
/// パーセントエンコードは axum が戻しているが、先頭の `/` は含まれないので足す。
fn absolute(path: &str) -> PathBuf {
    Path::new("/").join(path)
}

// ponytail: 以下のハンドラーは、ファイルの読み書きを非同期の中でそのまま行う。タブ数枚なら詰まらない。
// 遅いファイルで詰まるようなら spawn_blocking に移す

/// `.md` のプレビューを返す。ルートの外の `.md` も返す(ADR 0006)。
///
/// `.md` 以外は `/files/` にリダイレクトする。プレビューの中の `![](img.png)` は、
/// ブラウザが `/view/` の下に解決するため(ADR 0011)。
async fn view(
    State(root): State<Arc<PathBuf>>,
    extract::Path(path): extract::Path<String>,
) -> Response {
    let path = absolute(&path);
    // canonicalize でシンボリックリンクと `..` を解決し、実際のパスで判定する
    match path.canonicalize() {
        Ok(real_path) if is_markdown(&real_path) => preview(&root, &real_path).into_response(),
        // 保存の途中でファイルが消えていても、エラーページからライブリロードを続けられるようにする
        Err(_) if is_markdown(&path) => preview(&root, &path).into_response(),
        _ => Redirect::temporary(&format!("/files{}", url_path_of(&path))).into_response(),
    }
}

/// ファイルそのものを返す。ルートの外は画像だけ返す(ADR 0006)。
async fn file(
    State(root): State<Arc<PathBuf>>,
    extract::Path(path): extract::Path<String>,
) -> Result<impl IntoResponse, StatusCode> {
    // canonicalize でシンボリックリンクと `..` を解決し、実際のパスで判定する
    let real_path = absolute(&path)
        .canonicalize()
        .map_err(|_| StatusCode::NOT_FOUND)?;
    let content_type = content_type_of(&real_path);
    if !real_path.starts_with(&*root) && !content_type.starts_with("image/") {
        return Err(StatusCode::NOT_FOUND);
    }
    let body = fs::read(&real_path).map_err(|_| StatusCode::NOT_FOUND)?;
    Ok(([(header::CONTENT_TYPE, content_type)], body))
}

/// SSE でつなぎ、`.md` のファイルが変わるたびに `change` イベントを送る(ADR 0009)。
///
/// `.md` でないファイルや、見張れないファイル(親のディレクトリがないなど)には 404 を返す。
async fn events(
    extract::Path(path): extract::Path<String>,
) -> Result<Sse<impl Stream<Item = Result<Event, Infallible>>>, StatusCode> {
    let path = absolute(&path);
    if !is_markdown(&path) {
        return Err(StatusCode::NOT_FOUND);
    }
    let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
    let watcher = watch(&path, move || {
        // 受け手がいない(接続が切れた)ときは送れないが、見張りもすぐ drop されるので放っておく
        let _ = tx.send(());
    })
    .map_err(|_| StatusCode::NOT_FOUND)?;
    let stream = UnboundedReceiverStream::new(rx).map(move |()| {
        // 接続が切れて stream が drop されるまで、見張りを生かしておく。
        // data のないイベントはブラウザが無視するので、使わない文字列を入れておく
        let _ = &watcher;
        Ok(Event::default().event("change").data("changed"))
    });
    Ok(Sse::new(stream).keep_alive(KeepAlive::default()))
}

/// `static/vendor/` のファイルを、ファイル名と Content-Type と一緒に埋め込む。
macro_rules! vendor {
    ($name:literal, $content_type:literal) => {
        (
            $name,
            $content_type,
            include_bytes!(concat!("../static/vendor/", $name)).as_slice(),
        )
    };
}

/// `/assets/` から返すライブラリの配布物(ADR 0012)。ファイル名にバージョンを入れてある。
const ASSETS: &[(&str, &str, &[u8])] = &[
    vendor!(
        "github-markdown-css-5.9.0.min.css",
        "text/css; charset=utf-8"
    ),
    vendor!(
        "highlight.js-11.12.0-github.min.css",
        "text/css; charset=utf-8"
    ),
    vendor!(
        "highlight.js-11.12.0-github-dark.min.css",
        "text/css; charset=utf-8"
    ),
    vendor!(
        "highlight.js-11.12.0.min.js",
        "text/javascript; charset=utf-8"
    ),
    vendor!("mermaid-12.4.1.min.js", "text/javascript; charset=utf-8"),
    vendor!("htmx-2.0.11.min.js", "text/javascript; charset=utf-8"),
    vendor!(
        "htmx-ext-sse-2.2.4.min.js",
        "text/javascript; charset=utf-8"
    ),
];

/// 埋め込んだライブラリを返す。ファイル名にバージョンが入っていて中身が変わらないので、ブラウザに長くキャッシュさせる。
async fn asset(
    extract::Path(name): extract::Path<String>,
) -> Result<impl IntoResponse, StatusCode> {
    let (_, content_type, body) = ASSETS
        .iter()
        .find(|(asset_name, ..)| *asset_name == name)
        .ok_or(StatusCode::NOT_FOUND)?;
    Ok((
        [
            (header::CONTENT_TYPE, *content_type),
            (header::CACHE_CONTROL, "public, max-age=31536000, immutable"),
        ],
        *body,
    ))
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
/// エラーページも変更の通知につなぐので、ファイルが戻れば表示も戻る。
fn preview(root: &Path, path: &Path) -> (StatusCode, Html<String>) {
    let file_list = render_file_list(root, &markdown_files(root), path);
    match fs::read_to_string(path) {
        Ok(content) => (
            StatusCode::OK,
            Html(render_page(path, &file_list, &markdown_to_html(&content))),
        ),
        Err(_) => (
            StatusCode::NOT_FOUND,
            Html(render_page(
                path,
                &file_list,
                "<p>ファイルが見つかりません。</p>",
            )),
        ),
    }
}

/// `path` のファイルが変わるたびに `on_change` を呼ぶ見張りを返す。見張りを drop すると止まる。
///
/// 保存し直し(消して作り直す)でも見失わないように、ファイルではなく親のディレクトリを見張る。
fn watch(
    path: &Path,
    on_change: impl Fn() + Send + 'static,
) -> notify::Result<notify::RecommendedWatcher> {
    use notify::Watcher;

    let path = path.to_path_buf();
    let dir = path.parent().unwrap_or(Path::new("/")).to_path_buf();
    // ponytail: inotify が働かないファイルシステム(WSL2 の /mnt/c など)では届かない。
    // 困ったら notify::PollWatcher に切り替える(ADR 0009)
    let mut watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
        // 読んだだけの通知は捨てる。捨てないと、通知 → ページを読み直す → 読んだ通知、と止まらなくなる
        if let Ok(event) = event
            && !event.kind.is_access()
            && event.paths.contains(&path)
        {
            on_change();
        }
    })?;
    watcher.watch(&dir, notify::RecursiveMode::NonRecursive)?;
    Ok(watcher)
}

#[cfg(test)]
mod tests {
    use std::{path::PathBuf, time::Duration};

    use axum::body::{Body, to_bytes};
    use axum::http::Request;
    use tower::ServiceExt;

    use super::*;

    /// テスト用のファイルがあるディレクトリ。ルートとして渡せるように canonicalize しておく。
    fn fixtures() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .canonicalize()
            .unwrap()
    }

    /// `root` をルートにしたサーバーに、`url` の GET を送る。
    async fn get(root: &Path, url: &str) -> axum::response::Response {
        app(root.to_path_buf())
            .oneshot(Request::get(url).body(Body::empty()).unwrap())
            .await
            .unwrap()
    }

    /// `prefix`(`/view` など)に、`path` の絶対パスを続けた URL。
    fn url(prefix: &str, path: &Path) -> String {
        format!("{prefix}{}", url_path_of(path))
    }

    async fn body_text(response: axum::response::Response) -> String {
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        String::from_utf8(bytes.to_vec()).unwrap()
    }

    fn content_type(response: &axum::response::Response) -> &str {
        response.headers()[header::CONTENT_TYPE].to_str().unwrap()
    }

    #[tokio::test]
    async fn view_returns_preview_of_document() {
        let dir = fixtures();
        let response = get(&dir, &url("/view", &dir.join("doc.md"))).await;
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(content_type(&response), "text/html; charset=utf-8");
        assert!(body_text(response).await.contains(">Hello</h1>"));
    }

    #[tokio::test]
    async fn view_returns_preview_with_file_list_of_root() {
        let dir = fixtures();
        let body = body_text(get(&dir, &url("/view", &dir.join("doc.md"))).await).await;
        assert!(body.contains(r#"<nav class="file-list">"#));
        assert!(body.contains(&format!(
            r#"href="{}""#,
            url("/view", &dir.join("sub/doc.md"))
        )));
    }

    #[tokio::test]
    async fn view_returns_preview_of_markdown_in_subdirectory() {
        let dir = fixtures();
        let response = get(&dir, &url("/view", &dir.join("sub/doc.md"))).await;
        assert_eq!(response.status(), StatusCode::OK);
        assert!(body_text(response).await.contains(">Sub</h1>"));
    }

    #[tokio::test]
    async fn view_returns_preview_of_markdown_outside_root() {
        let dir = fixtures();
        let response = get(&dir.join("sub"), &url("/view", &dir.join("doc.md"))).await;
        assert_eq!(response.status(), StatusCode::OK);
        assert!(body_text(response).await.contains(">Hello</h1>"));
    }

    #[tokio::test]
    async fn view_decodes_percent_encoded_path() {
        let dir = fixtures();
        // `名前.md` をパーセントエンコードしたもの
        let url = format!("{}/sub/%E5%90%8D%E5%89%8D.md", url("/view", &dir));
        let response = get(&dir, &url).await;
        assert_eq!(response.status(), StatusCode::OK);
        assert!(body_text(response).await.contains(">Name</h1>"));
    }

    #[tokio::test]
    async fn view_decodes_special_characters_in_path() {
        let response = get(&fixtures(), &url("/view", Path::new("/docs/#1 & 100%.md"))).await;
        assert!(
            body_text(response)
                .await
                .contains("<title>#1 &#38; 100%.md</title>")
        );
    }

    #[tokio::test]
    async fn view_returns_error_page_that_keeps_live_reload_when_markdown_is_missing() {
        let dir = fixtures();
        let response = get(&dir, &url("/view", &dir.join("no-such-file.md"))).await;
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
        assert!(body_text(response).await.contains("/events/"));
    }

    #[tokio::test]
    async fn view_redirects_non_markdown_to_files() {
        // プレビューの中の `![](img.png)` は、ブラウザが `/view/` の下に解決する
        let dir = fixtures();
        let response = get(&dir, &url("/view", &dir.join("img.png"))).await;
        assert_eq!(response.status(), StatusCode::TEMPORARY_REDIRECT);
        assert_eq!(
            response.headers()[header::LOCATION],
            url("/files", &dir.join("img.png"))
        );
    }

    #[tokio::test]
    async fn files_returns_image_in_root() {
        let dir = fixtures();
        let response = get(&dir, &url("/files", &dir.join("img.png"))).await;
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(content_type(&response), "image/png");
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        assert_eq!(body, fs::read(dir.join("img.png")).unwrap());
    }

    #[tokio::test]
    async fn files_rejects_non_image_outside_root() {
        let dir = fixtures();
        let response = get(&dir, &url("/files", &dir.parent().unwrap().join("cli.rs"))).await;
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn files_returns_image_outside_root() {
        let dir = fixtures();
        let response = get(&dir.join("sub"), &url("/files", &dir.join("img.png"))).await;
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(content_type(&response), "image/png");
    }

    #[tokio::test]
    async fn files_judges_symlink_by_its_target() {
        // sub/evil.png は tests/cli.rs を指すシンボリックリンク
        let dir = fixtures().join("sub");
        let response = get(&dir, &url("/files", &dir.join("evil.png"))).await;
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn events_sends_change_when_document_is_modified() {
        let dir = std::env::temp_dir()
            .canonicalize()
            .unwrap()
            .join("skimd-events-test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let doc = dir.join("doc.md");
        fs::write(&doc, "# Hello").unwrap();

        let response = get(&dir, &url("/events", &doc)).await;
        assert_eq!(content_type(&response), "text/event-stream");
        fs::write(&doc, "# Changed").unwrap();

        let mut stream = response.into_body().into_data_stream();
        let frame = tokio::time::timeout(Duration::from_secs(2), stream.next())
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        assert!(String::from_utf8_lossy(&frame).contains("event: change"));
    }

    #[tokio::test]
    async fn events_rejects_non_markdown() {
        let dir = fixtures();
        let response = get(&dir, &url("/events", &dir.join("img.png"))).await;
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn assets_returns_embedded_file_with_long_cache() {
        let response = get(&fixtures(), "/assets/htmx-2.0.11.min.js").await;
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(content_type(&response), "text/javascript; charset=utf-8");
        assert!(
            response.headers()[header::CACHE_CONTROL]
                .to_str()
                .unwrap()
                .contains("immutable")
        );
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("static/vendor/htmx-2.0.11.min.js");
        assert_eq!(body, fs::read(file).unwrap());
    }

    #[tokio::test]
    async fn assets_rejects_unknown_name() {
        let response = get(&fixtures(), "/assets/no-such-file.js").await;
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn assets_serves_every_file_the_page_references() {
        let dir = fixtures();
        let page = body_text(get(&dir, &url("/view", &dir.join("doc.md"))).await).await;
        let names: Vec<&str> = page
            .split("\"/assets/")
            .skip(1)
            .map(|rest| rest.split('"').next().unwrap())
            .collect();
        assert!(names.len() >= 5, "{names:?}");
        for name in names {
            let response = get(&dir, &format!("/assets/{name}")).await;
            assert_eq!(response.status(), StatusCode::OK, "{name}");
        }
    }

    /// 空のディレクトリを作り、その中の `doc.md` を見張る。知らせが来ると、受け手に `()` が届く。
    fn watch_new_doc(
        name: &str,
    ) -> (
        PathBuf,
        notify::RecommendedWatcher,
        std::sync::mpsc::Receiver<()>,
    ) {
        let dir = std::env::temp_dir().canonicalize().unwrap().join(name);
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let doc = dir.join("doc.md");
        fs::write(&doc, "# Hello").unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let watcher = watch(&doc, move || {
            let _ = tx.send(());
        })
        .unwrap();
        (doc, watcher, rx)
    }

    const NOTIFIED: Duration = Duration::from_secs(2);
    const NOT_NOTIFIED: Duration = Duration::from_millis(300);

    #[test]
    fn watch_notifies_when_file_is_modified() {
        let (doc, _watcher, rx) = watch_new_doc("skimd-watch-modify");
        fs::write(&doc, "# Changed").unwrap();
        assert!(rx.recv_timeout(NOTIFIED).is_ok());
    }

    #[test]
    fn watch_does_not_notify_when_file_is_only_read() {
        let (doc, _watcher, rx) = watch_new_doc("skimd-watch-read");
        fs::read_to_string(&doc).unwrap();
        assert!(rx.recv_timeout(NOT_NOTIFIED).is_err());
    }

    #[test]
    fn watch_does_not_notify_when_other_file_is_modified() {
        let (doc, _watcher, rx) = watch_new_doc("skimd-watch-other");
        fs::write(doc.with_file_name("other.md"), "# Other").unwrap();
        assert!(rx.recv_timeout(NOT_NOTIFIED).is_err());
    }

    #[test]
    fn watch_notifies_when_file_is_replaced() {
        // vim などは、別のファイルに書いてから名前を変えて保存する
        let (doc, _watcher, rx) = watch_new_doc("skimd-watch-replace");
        let tmp = doc.with_file_name("doc.md.tmp");
        fs::write(&tmp, "# Replaced").unwrap();
        fs::rename(&tmp, &doc).unwrap();
        assert!(rx.recv_timeout(NOTIFIED).is_ok());
    }
}
