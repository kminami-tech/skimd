//! Markdown のドキュメントを、ブラウザで手早くプレビューする CLI。

use std::path::PathBuf;

use clap::Parser;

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
    if !cli.path.is_file() {
        let filename = cli.path.display();
        return Err(anyhow::anyhow!("{filename} not found"));
    }

    let server = tiny_http::Server::http("127.0.0.1:0").map_err(|e| anyhow::anyhow!(e))?;

    // OS が選んだポートを含む URL
    let url = format!("http://{}/", server.server_addr());
    println!("{url}");
    if let Err(e) = webbrowser::open(&url) {
        eprintln!("failed to open browser: {e}. Open {url} manually.");
    }

    server::serve(&server, &cli.path);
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
