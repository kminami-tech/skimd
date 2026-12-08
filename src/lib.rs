//! Markdown のドキュメントを、ブラウザで手早くプレビューする CLI。

use std::path::{Path, PathBuf};

use clap::Parser;
use server::Server;

mod page;
mod root;
mod server;
mod url_path;

/// Markdown のドキュメントを、ブラウザで手早くプレビューする
#[derive(Parser, Debug)]
#[command(version, about)]
pub struct Cli {
    /// プレビューする Markdown ファイル、またはディレクトリ
    pub path: PathBuf,
}

/// CLI の本体。ドキュメントをブラウザでプレビューする。
///
/// ディレクトリを指定すると、そこをルートにして、README.md(なければ一覧の先頭)を開く。
/// ファイルを指定すると、その親ディレクトリをルートにして、そのファイルを開く。
///
/// # Errors
///
/// 指定したパスが存在しないとき、Markdown ファイルでないとき、
/// ディレクトリに Markdown ファイルが 1 つもないとき、サーバーを起動できないときにエラーを返す。
pub fn run(cli: &Cli) -> anyhow::Result<()> {
    anyhow::ensure!(cli.path.exists(), "{} not found", cli.path.display());
    // URL のパスはファイルの絶対パスなので(ADR 0004)、絶対パスにしておく
    let path = cli.path.canonicalize()?;

    let (root, start) = if path.is_dir() {
        let files = root::markdown_files(&path);
        let Some(start) = root::start_page(&files) else {
            anyhow::bail!("no Markdown files in {}", cli.path.display());
        };
        let start = path.join(start);
        (path, start)
    } else {
        anyhow::ensure!(
            root::is_markdown(&path),
            "{} is not a Markdown file",
            cli.path.display()
        );
        (path.parent().unwrap_or(Path::new("/")).to_path_buf(), path)
    };

    let server = Server::bind()?;
    let url = server.url(&start);
    println!("{url}");
    if let Err(e) = webbrowser::open(&url) {
        eprintln!("failed to open browser: {e}. Open {url} manually.");
    }

    server.serve(&root);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_definition_is_valid() {
        use clap::CommandFactory;
        Cli::command().debug_assert();
    }
}
