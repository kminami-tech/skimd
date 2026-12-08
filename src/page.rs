//! Markdown を、ブラウザに見せる HTML のページにする。ファイルもネットワークも扱わない。

use std::{
    fmt::Write,
    path::{Path, PathBuf},
};

use pulldown_cmark::{CodeBlockKind, Event, Options, Tag, TagEnd};

use crate::url_path::url_path_of;

// CSS と JS は、エディタで扱いやすいように別のファイルに書き、コンパイル時に埋め込む。
// `format!` の外の定数なので、中の `{}` を `{{}}` と書かなくて済む。
const PAGE_CSS: &str = include_str!("../static/page.css");
const LIVE_RELOAD_JS: &str = include_str!("../static/live-reload.js");
const MERMAID_INIT_JS: &str = include_str!("../static/mermaid-init.js");

/// Markdown を HTML の断片に変換する。
#[must_use]
pub fn markdown_to_html(markdown: &str) -> String {
    let options =
        Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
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
        _ => event,
    });
    let mut html_output = String::new();
    pulldown_cmark::html::push_html(&mut html_output, parser);
    html_output
}

/// ファイル一覧の HTML を作る。
///
/// `files` はルートからの相対パス。`current`(開いているファイルの絶対パス)と同じ項目を目立たせる。
#[must_use]
pub fn render_file_list(root: &Path, files: &[PathBuf], current: &Path) -> String {
    let mut html = String::from("<nav class=\"file-list\">\n<ul>\n");
    for file in files {
        let path = root.join(file);
        let aria_current = if path == current {
            r#" aria-current="page""#
        } else {
            ""
        };
        // href は url_path_of がエンコードするので、`"` や `<` が入ってもエスケープは要らない
        // String への書き込みは失敗しないので、結果(fmt::Result)は捨ててよい
        let _ = writeln!(
            html,
            "<li><a href=\"{}\"{aria_current}>{}</a></li>",
            url_path_of(&path),
            escape_html(&file.to_string_lossy())
        );
    }
    html.push_str("</ul>\n</nav>");
    html
}

/// ファイル一覧と HTML の断片を、ページ全体で包む。タイトルには `file_name` を使う。
#[must_use]
pub fn render_page(file_name: &str, file_list: &str, html: &str) -> String {
    let file_name = escape_html(file_name);
    format!(
        r#"<!doctype html>
<html>
<head>
<meta charset="utf-8">
<meta name="color-scheme" content="light dark">
<title>{file_name}</title>
<link rel="stylesheet" href="https://cdnjs.cloudflare.com/ajax/libs/github-markdown-css/5.9.0/github-markdown.min.css" integrity="sha512-Ouq1+UcR9ENXndFyd/YA9i+ETLJmX3WoaMBF/nDzdqJbipKGL/SAbkO+qjDoxfD/dhZs4ZqgR9vXkolrK77xmQ==" crossorigin="anonymous" referrerpolicy="no-referrer">
<link rel="stylesheet" href="https://cdnjs.cloudflare.com/ajax/libs/highlight.js/11.12.0/styles/github.min.css" integrity="sha512-0aPQyyeZrWj9sCA46UlmWgKOP0mUipLQ6OZXu8l4IcAmD2u31EPEy9VcIMvl7SoAaKe8bLXZhYoMaE/in+gcgA==" crossorigin="anonymous" referrerpolicy="no-referrer" media="(prefers-color-scheme: light)">
<link rel="stylesheet" href="https://cdnjs.cloudflare.com/ajax/libs/highlight.js/11.12.0/styles/github-dark.min.css" integrity="sha512-rO+olRTkcf304DQBxSWxln8JXCzTHlKnIdnMUwYvQa9/Jd4cQaNkItIUj6Z4nvW1dqK0SKXLbn9h4KwZTNtAyw==" crossorigin="anonymous" referrerpolicy="no-referrer" media="(prefers-color-scheme: dark)">
<style>
{PAGE_CSS}</style>
</head>
<body>
<div class="layout">
{file_list}
<article class="markdown-body">
{html}
</article>
</div>
<script src="https://cdnjs.cloudflare.com/ajax/libs/highlight.js/11.12.0/highlight.min.js" integrity="sha512-gzqHAlI1hVdzJ4wiQj/MkppDr6zgEdCoBsrXKRidcaZsSPvNQ3Fy5p7PpMt/8mltxTxMHj1Ur5NWbJdqIfpxgA==" crossorigin="anonymous" referrerpolicy="no-referrer"></script>
<script>hljs.highlightAll();</script>
<script src="https://cdnjs.cloudflare.com/ajax/libs/mermaid/12.4.1/mermaid.min.js" integrity="sha512-emFFPYePijlf582lkUxroFFhHkTnsz9HvemlDA4i1TS2G+LX12HVNMoCOnEP2x/Quu8rtcXXKNOnFLWoyI2Uyw==" crossorigin="anonymous" referrerpolicy="no-referrer"></script>
<script>
{MERMAID_INIT_JS}</script>
<script>
{LIVE_RELOAD_JS}</script>
</body>
</html>"#
    )
}

/// HTML のタグの中身として埋め込めるように、`&`、`<`、`>` をエスケープする。
///
/// `&` を最初に置き換える。後にすると、`&lt;` の `&` まで `&amp;` になってしまう。
fn escape_html(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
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
    fn render_page_uses_title_as_page_title() {
        let page = render_page("doc.md", "", "<h1>Hi</h1>");

        assert!(page.contains("<title>doc.md</title>"));
    }

    #[test]
    fn render_page_escapes_title() {
        assert!(render_page("<b>.md", "", "").contains("<title>&lt;b&gt;.md</title>"));
    }

    #[test]
    fn render_page_escapes_ampersand_in_title_only_once() {
        assert!(render_page("a&b<c.md", "", "").contains("<title>a&amp;b&lt;c.md</title>"));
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
        assert!(html.contains(">&lt;b&gt;.md</a>"));
    }
}
