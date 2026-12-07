//! Markdown のドキュメントを、ブラウザで手早くプレビューする CLI。

use std::path::PathBuf;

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
/// ドキュメントのファイルが存在しないときにエラーを返す。
pub fn run(cli: &Cli) -> anyhow::Result<()> {
    if cli.path.is_file() {
        Ok(())
    } else {
        let filename = cli.path.display();
        Err(anyhow::anyhow!("{filename} not found"))
    }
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

/// HTML の断片をページ全体で包む。タイトルには `file_name` を使う。
#[must_use]
pub fn render_page(file_name: &str, html: &str) -> String {
    format!(
        r#"<!doctype html>
<html>
<head>
<meta charset="utf-8">
<title>{file_name}</title>
<link rel="stylesheet" href="https://cdnjs.cloudflare.com/ajax/libs/github-markdown-css/5.9.0/github-markdown.min.css" integrity="sha512-Ouq1+UcR9ENXndFyd/YA9i+ETLJmX3WoaMBF/nDzdqJbipKGL/SAbkO+qjDoxfD/dhZs4ZqgR9vXkolrK77xmQ==" crossorigin="anonymous" referrerpolicy="no-referrer">
</head>
<body>
<article class="markdown-body">
{html}
</article>
</body>
</html>"#
    )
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
}
