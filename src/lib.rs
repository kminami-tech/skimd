//! Markdown のドキュメントを、ブラウザで手早くプレビューする CLI。

use std::path::PathBuf;

use clap::Parser;
use server::Server;

mod page;
mod server;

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
pub fn run(cli: &Cli) -> anyhow::Result<()> {
    anyhow::ensure!(cli.path.is_file(), "{} not found", cli.path.display());

    let server = Server::bind()?;
    let url = server.url();
    println!("{url}");
    if let Err(e) = webbrowser::open(&url) {
        eprintln!("failed to open browser: {e}. Open {url} manually.");
    }

    server.serve(&cli.path);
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
