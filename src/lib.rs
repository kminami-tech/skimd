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
/// まだエラーを返す処理はない。
pub fn run(_cli: &Cli) -> anyhow::Result<()> {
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
}
