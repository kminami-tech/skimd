//! Markdown を、ブラウザに見せる HTML のページにする。ファイルもネットワークも扱わない。

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

use askama::Template;
use pulldown_cmark::{BlockQuoteKind, CodeBlockKind, Event, Options, Tag, TagEnd};

use crate::url_path::url_path_of;

// CSS と JS は、エディタで扱いやすいように別のファイルに書き、コンパイル時に埋め込む。
// `templates/page.html` から定数として参照する。
const PAGE_CSS: &str = include_str!("../static/page.css");
const PAGE_JS: &str = include_str!("../static/page.js");
// htmx は CDN から読まず、ページに直接入れる(ADR 0010)
const HTMX_JS: &str = include_str!("../static/vendor/htmx-2.0.11.min.js");
const HTMX_SSE_JS: &str = include_str!("../static/vendor/htmx-ext-sse-2.2.4.min.js");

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
    // 見出しの id は見出しの文字から作るので、終わりまで読んでから付けられるように、いったん集める
    let mut events: Vec<Event> = parser.collect();
    add_heading_ids(&mut events);
    let mut html_output = String::new();
    pulldown_cmark::html::push_html(&mut html_output, events.into_iter());
    html_output
}

/// id のない見出しに、GitHub と同じ規則で id を付ける。目次のリンク(`[概要](#概要)`)で移動できるようにするため。
///
/// 同じ id が 2 回目以降に出たら、GitHub と同じく `-1`、`-2` を付ける。
///
/// id がすでにある見出しには付けない。今は `ENABLE_HEADING_ATTRIBUTES` を立てていないので、
/// 見出しはいつも id なしで届く。立てて `# 見出し {#custom-id}` が使えるようになったときに、
/// 自分で指定した id を上書きしないための備え。
// TODO: `ENABLE_HEADING_ATTRIBUTES` を立てるときは、自分で指定した id も `seen` に数える。
// 今のままだと、`# 概要 {#a}` と `# A` が、どちらも id="a" になってぶつかる
// ponytail: `# A`、`# A`、`# A-1` のように、番号を付けた id が別の見出しとぶつかる場合は区別しない。
// GitHub(github-slugger)はぶつからない番号を探す。困ったらそれに合わせる
fn add_heading_ids(events: &mut [Event]) {
    let mut seen: HashMap<String, usize> = HashMap::new();
    for i in 0..events.len() {
        if !matches!(events[i], Event::Start(Tag::Heading { id: None, .. })) {
            continue;
        }
        let text: String = events[i + 1..]
            .iter()
            .take_while(|event| !matches!(event, Event::End(TagEnd::Heading(_))))
            .filter_map(|event| match event {
                Event::Text(text) | Event::Code(text) => Some(text.as_ref()),
                _ => None,
            })
            .collect();
        let slug = slugify(&text);
        let count = seen.entry(slug.clone()).or_insert(0);
        let unique = if *count == 0 {
            slug
        } else {
            format!("{slug}-{count}")
        };
        *count += 1;
        if let Event::Start(Tag::Heading { id, .. }) = &mut events[i] {
            *id = Some(unique.into());
        }
    }
}

/// 見出しの文字を、GitHub と同じ規則で id にする。
///
/// 小文字にし、文字・数字・`-`・`_`・空白以外を消し、空白を `-` にする。日本語は文字なので残る。
fn slugify(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | ' '))
        .map(|c| if c == ' ' { '-' } else { c })
        .collect()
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
    tree: DirNode,
}

/// ファイル一覧の木の、1 つのディレクトリ。`templates/file_tree.html` で、中身を `<ul>` にする。
///
/// 中のディレクトリも `DirNode` なので、テンプレートの中で自分自身を描いて入れ子にする。
#[derive(Template, Default)]
#[template(path = "file_tree.html")]
struct DirNode {
    name: String,
    /// 開いているファイルがこの中にあるときだけ開く。
    open: bool,
    dirs: Vec<DirNode>,
    files: Vec<FileLink>,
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
    /// 開いているファイルの URL のパス。変更の通知を受け取り、本文を取り直すのに使う。
    url_path: &'a str,
    file_list: &'a str,
    html: &'a str,
}

/// ファイル一覧の HTML を作る。ディレクトリごとに分けた木の形にし、ディレクトリを先に並べる。
///
/// `files` はルートからの相対パスで、名前順に並んでいること。`current`(開いているファイルの絶対パス)と同じ項目を目立たせる。
#[must_use]
pub fn render_file_list(root: &Path, files: &[PathBuf], current: &Path) -> String {
    let mut tree = DirNode::default();
    for file in files {
        let path = root.join(file);
        let is_current = path == current;
        let mut dir = &mut tree;
        if let Some(parent) = file.parent() {
            for component in parent {
                let name = component.to_string_lossy();
                // 名前順に並んでいるので、同じディレクトリの中身は続けて来る。最後のディレクトリだけ見ればよい
                if dir.dirs.last().is_none_or(|last| last.name != name) {
                    dir.dirs.push(DirNode {
                        name: name.into_owned(),
                        ..DirNode::default()
                    });
                }
                dir = dir
                    .dirs
                    .last_mut()
                    .expect("直前に確かめたか、足したので必ずある");
                dir.open |= is_current;
            }
        }
        dir.files.push(FileLink {
            href: format!("/view{}", url_path_of(&path)),
            name: file
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            current: is_current,
        });
    }
    render(&FileListTemplate { tree })
}

/// ファイル一覧と HTML の断片を、ページ全体で包む。`path` は開いているファイルの絶対パスで、タイトルにはファイル名を使う。
///
/// ページは `/events/` + ファイルのパスにつなぎ、変更の通知を受けたら本文だけを差し替える(ADR 0010、0011)。
#[must_use]
pub fn render_page(path: &Path, file_list: &str, html: &str) -> String {
    render(&PageTemplate {
        file_name: &path.file_name().unwrap_or_default().to_string_lossy(),
        url_path: &url_path_of(path),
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
        assert_eq!(markdown_to_html("# Hello"), "<h1 id=\"hello\">Hello</h1>\n");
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
    fn markdown_to_html_gives_heading_id_like_github() {
        let html = markdown_to_html("## Hello `World`!\n");
        assert!(html.contains(r#"<h2 id="hello-world">"#));
    }

    #[test]
    fn markdown_to_html_keeps_japanese_in_heading_id() {
        let html = markdown_to_html("## 概要と、目的\n");
        assert!(html.contains(r#"<h2 id="概要と目的">"#));
    }

    #[test]
    fn markdown_to_html_numbers_duplicate_heading_ids() {
        let html = markdown_to_html("# A\n# A\n# A\n");
        assert!(html.contains(r#"id="a""#));
        assert!(html.contains(r#"id="a-1""#));
        assert!(html.contains(r#"id="a-2""#));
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
        let page = render_page(Path::new("/doc.md"), "", "<h1>Hi</h1>");

        assert!(page.contains("<title>doc.md</title>"));
    }

    #[test]
    fn render_page_escapes_title() {
        assert!(
            render_page(Path::new("/<b>.md"), "", "").contains("<title>&#60;b&#62;.md</title>")
        );
    }

    #[test]
    fn render_page_escapes_ampersand_in_title_only_once() {
        assert!(
            render_page(Path::new("/a&b<c.md"), "", "").contains("<title>a&#38;b&#60;c.md</title>")
        );
    }

    #[test]
    fn render_page_starts_with_doctype() {
        assert!(render_page(Path::new("/doc.md"), "", "").starts_with("<!doctype html>"));
    }

    #[test]
    fn render_page_declares_utf8() {
        assert!(render_page(Path::new("/doc.md"), "", "").contains(r#"<meta charset="utf-8">"#));
    }

    #[test]
    fn render_page_links_github_markdown_css() {
        assert!(render_page(Path::new("/doc.md"), "", "").contains("github-markdown-css/5.9.0/"));
    }

    #[test]
    fn render_page_wraps_body_in_markdown_body() {
        let page = render_page(Path::new("/doc.md"), "", "<h1>Hi</h1>");
        assert!(page.contains(r#"<article class="markdown-body""#));
        assert!(page.contains(">\n<h1>Hi</h1>\n</article>"));
    }

    #[test]
    fn render_page_supports_dark_mode() {
        assert!(
            render_page(Path::new("/doc.md"), "", "")
                .contains(r#"<meta name="color-scheme" content="light dark">"#)
        );
    }

    #[test]
    fn render_page_loads_highlight_js() {
        assert!(render_page(Path::new("/doc.md"), "", "").contains("highlight.js/11.12.0/"));
    }

    #[test]
    fn render_page_loads_mermaid() {
        assert!(render_page(Path::new("/doc.md"), "", "").contains("mermaid/12.4.1/"));
    }

    #[test]
    fn render_page_connects_to_change_events_of_document() {
        let page = render_page(Path::new("/docs/名前.md"), "", "");
        assert!(page.contains(r#"sse-connect="/events/docs/%E5%90%8D%E5%89%8D.md""#));
    }

    #[test]
    fn render_page_swaps_only_article_on_change() {
        let page = render_page(Path::new("/doc.md"), "", "");
        assert!(page.contains(r#"hx-get="/view/doc.md""#));
        assert!(page.contains(r#"hx-trigger="sse:change"#));
        assert!(page.contains(r#"hx-select="article""#));
    }

    #[test]
    fn render_page_embeds_htmx_instead_of_loading_from_cdn() {
        let page = render_page(Path::new("/doc.md"), "", "");
        assert!(page.contains(r#"htmx.defineExtension("sse""#));
        assert!(!page.contains("htmx.org"));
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
        let page = render_page(Path::new("/doc.md"), r#"<nav class="file-list"></nav>"#, "");
        assert!(page.contains(r#"<nav class="file-list"></nav>"#));
    }

    #[test]
    fn render_file_list_links_each_file_by_absolute_path() {
        let files = [PathBuf::from("a.md"), PathBuf::from("sub/名.md")];
        let html = render_file_list(Path::new("/r"), &files, Path::new("/r/a.md"));
        assert!(html.contains(r#"href="/view/r/a.md""#));
        assert!(html.contains(r#"href="/view/r/sub/%E5%90%8D.md">名.md</a>"#));
    }

    #[test]
    fn render_file_list_nests_files_in_directory() {
        let files = [PathBuf::from("a.md"), PathBuf::from("sub/b.md")];
        let html = render_file_list(Path::new("/r"), &files, Path::new("/r/a.md"));
        let sub = html.find("<summary>sub</summary>").unwrap();
        let b = html.find(">b.md</a>").unwrap();
        assert!(sub < b);
        assert!(html[sub..b].contains("<ul>"));
    }

    #[test]
    fn render_file_list_puts_directories_before_files() {
        let files = [PathBuf::from("a.md"), PathBuf::from("z/b.md")];
        let html = render_file_list(Path::new("/r"), &files, Path::new("/r/a.md"));
        assert!(html.find("<summary>z</summary>").unwrap() < html.find(">a.md</a>").unwrap());
    }

    #[test]
    fn render_file_list_merges_files_in_same_directory() {
        let files = [PathBuf::from("sub/a.md"), PathBuf::from("sub/b.md")];
        let html = render_file_list(Path::new("/r"), &files, Path::new("/r/sub/a.md"));
        assert_eq!(html.matches("<summary>sub</summary>").count(), 1);
    }

    #[test]
    fn render_file_list_opens_only_directories_of_current_file() {
        let files = [
            PathBuf::from("other/b.md"),
            PathBuf::from("sub/deep/a.md"),
            PathBuf::from("sub/x/c.md"),
        ];
        let html = render_file_list(Path::new("/r"), &files, Path::new("/r/sub/deep/a.md"));
        assert!(html.contains("<details open><summary>sub</summary>"));
        assert!(html.contains("<details open><summary>deep</summary>"));
        assert!(html.contains("<details><summary>other</summary>"));
        assert!(html.contains("<details><summary>x</summary>"));
    }

    #[test]
    fn render_file_list_marks_only_current_file() {
        let files = [PathBuf::from("a.md"), PathBuf::from("b.md")];
        let html = render_file_list(Path::new("/r"), &files, Path::new("/r/b.md"));
        assert!(html.contains(r#"<a href="/view/r/b.md" aria-current="page">b.md</a>"#));
        assert_eq!(html.matches("aria-current").count(), 1);
    }

    #[test]
    fn render_file_list_escapes_file_name() {
        let files = [PathBuf::from("<b>.md")];
        let html = render_file_list(Path::new("/r"), &files, Path::new("/r/x.md"));
        assert!(html.contains(">&#60;b&#62;.md</a>"));
    }
}
