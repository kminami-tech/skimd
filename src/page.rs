//! Markdown を、ブラウザに見せる HTML のページにする。ファイルもネットワークも扱わない。

use std::path::{Path, PathBuf};

use askama::Template;
use pulldown_cmark::{BlockQuoteKind, CodeBlockKind, Event, Options, Tag, TagEnd};

use crate::url_path::url_path_of;

// CSS と JS は、エディタで扱いやすいように別のファイルに書き、コンパイル時に埋め込む。
// `templates/page.html` から定数として参照する。
const PAGE_CSS: &str = include_str!("../static/page.css");
const LIVE_RELOAD_JS: &str = include_str!("../static/live-reload.js");
const MERMAID_INIT_JS: &str = include_str!("../static/mermaid-init.js");

/// Markdown を HTML の断片に変換する。
#[must_use]
pub fn markdown_to_html(markdown: &str) -> String {
    // フロントマターはメタデータのブロックとして読み、push_html が出力しないので隠れる。
    // GFM は `> [!NOTE]` のような注意書きを読むために立てる
    let options = Options::ENABLE_TABLES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_FOOTNOTES
        | Options::ENABLE_YAML_STYLE_METADATA_BLOCKS
        | Options::ENABLE_GFM;
    // Mermaid のコードブロックは、Mermaid が図に描き直せるように `<pre class="mermaid">` で出す。
    // 終わりのイベントはどの言語でも同じ形なので、Mermaid の中にいるかを覚えておく。
    let mut in_mermaid = false;
    let parser = pulldown_cmark::Parser::new_ext(markdown, options).map(|event| match event {
        Event::Start(Tag::CodeBlock(CodeBlockKind::Fenced(lang))) if &*lang == "mermaid" => {
            in_mermaid = true;
            Event::Html(r#"<pre class="mermaid">"#.into())
        }
        Event::End(TagEnd::CodeBlock) if in_mermaid => {
            in_mermaid = false;
            Event::Html("</pre>\n".into())
        }
        // 注意書きは、github-markdown-css が色を付けられるように、GitHub と同じ HTML にする
        Event::Start(Tag::BlockQuote(Some(kind))) => {
            let (class, title) = alert_class_and_title(kind);
            Event::Html(
                format!(
                    "<div class=\"markdown-alert markdown-alert-{class}\">\n<p class=\"markdown-alert-title\">{title}</p>\n"
                )
                .into(),
            )
        }
        Event::End(TagEnd::BlockQuote(Some(_))) => Event::Html("</div>\n".into()),
        _ => event,
    });
    let mut html_output = String::new();
    pulldown_cmark::html::push_html(&mut html_output, parser);
    html_output
}

/// 注意書きの種類ごとの、CSS のクラス名の後半と、見出しの文字。
fn alert_class_and_title(kind: BlockQuoteKind) -> (&'static str, &'static str) {
    match kind {
        BlockQuoteKind::Note => ("note", "Note"),
        BlockQuoteKind::Tip => ("tip", "Tip"),
        BlockQuoteKind::Important => ("important", "Important"),
        BlockQuoteKind::Warning => ("warning", "Warning"),
        BlockQuoteKind::Caution => ("caution", "Caution"),
    }
}

/// ファイル一覧のテンプレート。`templates/file_list.html` で HTML にする。
#[derive(Template)]
#[template(path = "file_list.html")]
struct FileListTemplate {
    links: Vec<FileLink>,
}

/// ファイル一覧の 1 項目。
struct FileLink {
    href: String,
    name: String,
    current: bool,
}

/// ページ全体のテンプレート。`templates/page.html` で HTML にする。
///
/// 文字列は借りるだけなので、`'a` で「借りた文字列より長く生きない」と書く。
#[derive(Template)]
#[template(path = "page.html")]
struct PageTemplate<'a> {
    file_name: &'a str,
    file_list: &'a str,
    html: &'a str,
}

/// ファイル一覧の HTML を作る。
///
/// `files` はルートからの相対パス。`current`(開いているファイルの絶対パス)と同じ項目を目立たせる。
#[must_use]
pub fn render_file_list(root: &Path, files: &[PathBuf], current: &Path) -> String {
    let links = files
        .iter()
        .map(|file| {
            let path = root.join(file);
            FileLink {
                href: url_path_of(&path),
                name: file.to_string_lossy().into_owned(),
                current: path == current,
            }
        })
        .collect();
    render(&FileListTemplate { links })
}

/// ファイル一覧と HTML の断片を、ページ全体で包む。タイトルには `file_name` を使う。
#[must_use]
pub fn render_page(file_name: &str, file_list: &str, html: &str) -> String {
    render(&PageTemplate {
        file_name,
        file_list,
        html,
    })
}

/// テンプレートを文字列にする。
///
/// askama が失敗するのは、埋め込む値の `Display` が失敗したときだけ。
/// ここで埋め込むのは文字列と真偽値だけで、失敗しないので、エラーは起きないものとして扱う。
fn render(template: &impl Template) -> String {
    template
        .render()
        .expect("文字列と真偽値だけを埋め込むテンプレートは失敗しない")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markdown_to_html_converts_heading1_to_h1() {
        assert_eq!(markdown_to_html("# Hello"), "<h1>Hello</h1>\n");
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
    fn markdown_to_html_hides_front_matter() {
        let html = markdown_to_html("---\ntitle: secret\n---\n# Hi\n");
        assert!(!html.contains("secret"));
        assert!(!html.contains("<hr"));
        assert!(html.contains("Hi</h1>"));
    }

    #[test]
    fn markdown_to_html_converts_footnote() {
        let html = markdown_to_html("a[^1]\n\n[^1]: note\n");
        assert!(html.contains(r##"href="#1""##));
        assert!(html.contains(r#"class="footnote-definition""#));
    }

    #[test]
    fn markdown_to_html_converts_alert_like_github() {
        let html = markdown_to_html("> [!WARNING]\n> careful\n");
        assert!(html.contains(r#"<div class="markdown-alert markdown-alert-warning">"#));
        assert!(html.contains(r#"<p class="markdown-alert-title">Warning</p>"#));
        assert!(html.contains("careful"));
        assert!(!html.contains("blockquote"));
    }

    #[test]
    fn render_page_uses_title_as_page_title() {
        let page = render_page("doc.md", "", "<h1>Hi</h1>");

        assert!(page.contains("<title>doc.md</title>"));
    }

    #[test]
    fn render_page_escapes_title() {
        assert!(render_page("<b>.md", "", "").contains("<title>&#60;b&#62;.md</title>"));
    }

    #[test]
    fn render_page_escapes_ampersand_in_title_only_once() {
        assert!(render_page("a&b<c.md", "", "").contains("<title>a&#38;b&#60;c.md</title>"));
    }

    #[test]
    fn render_page_starts_with_doctype() {
        assert!(render_page("doc.md", "", "").starts_with("<!doctype html>"));
    }

    #[test]
    fn render_page_declares_utf8() {
        assert!(render_page("doc.md", "", "").contains(r#"<meta charset="utf-8">"#));
    }

    #[test]
    fn render_page_links_github_markdown_css() {
        assert!(render_page("doc.md", "", "").contains("github-markdown-css/5.9.0/"));
    }

    #[test]
    fn render_page_wraps_body_in_markdown_body() {
        let page = render_page("doc.md", "", "<h1>Hi</h1>");
        assert!(page.contains("<article class=\"markdown-body\">\n<h1>Hi</h1>\n</article>"));
    }

    #[test]
    fn render_page_supports_dark_mode() {
        assert!(
            render_page("doc.md", "", "")
                .contains(r#"<meta name="color-scheme" content="light dark">"#)
        );
    }

    #[test]
    fn render_page_loads_highlight_js() {
        assert!(render_page("doc.md", "", "").contains("highlight.js/11.12.0/"));
    }

    #[test]
    fn render_page_loads_mermaid() {
        assert!(render_page("doc.md", "", "").contains("mermaid/12.4.1/"));
    }

    #[test]
    fn render_page_polls_mtime_for_live_reload() {
        assert!(render_page("doc.md", "", "").contains("/__skimd/mtime"));
    }

    #[test]
    fn markdown_to_html_converts_mermaid_block_to_pre_mermaid() {
        let html = markdown_to_html("```mermaid\ngraph TD\n  A --> B\n```\n");
        assert!(html.contains(r#"<pre class="mermaid">"#));
        assert!(html.contains("A --&gt; B"));
        assert!(!html.contains("</code>"));
    }

    #[test]
    fn render_page_contains_file_list() {
        let page = render_page("doc.md", r#"<nav class="file-list"></nav>"#, "");
        assert!(page.contains(r#"<nav class="file-list"></nav>"#));
    }

    #[test]
    fn render_file_list_links_each_file_by_absolute_path() {
        let files = [PathBuf::from("a.md"), PathBuf::from("sub/名.md")];
        let html = render_file_list(Path::new("/r"), &files, Path::new("/r/a.md"));
        assert!(html.contains(r#"href="/r/a.md""#));
        assert!(html.contains(r#"href="/r/sub/%E5%90%8D.md">sub/名.md</a>"#));
    }

    #[test]
    fn render_file_list_marks_only_current_file() {
        let files = [PathBuf::from("a.md"), PathBuf::from("b.md")];
        let html = render_file_list(Path::new("/r"), &files, Path::new("/r/b.md"));
        assert!(html.contains(r#"<a href="/r/b.md" aria-current="page">b.md</a>"#));
        assert_eq!(html.matches("aria-current").count(), 1);
    }

    #[test]
    fn render_file_list_escapes_file_name() {
        let files = [PathBuf::from("<b>.md")];
        let html = render_file_list(Path::new("/r"), &files, Path::new("/r/x.md"));
        assert!(html.contains(">&#60;b&#62;.md</a>"));
    }
}
