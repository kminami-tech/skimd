//! Markdown のドキュメントを、ブラウザで手早くプレビューする CLI。

use std::{
    fs::File,
    os::unix::process::CommandExt,
    path::{Path, PathBuf},
    process::Stdio,
    time::{Duration, Instant},
};

use clap::{Parser, Subcommand};
use record::Record;
use server::Server;

mod page;
mod record;
mod root;
mod server;
mod url_path;

/// Markdown のドキュメントを、ブラウザで手早くプレビューする
#[derive(Parser, Debug)]
#[command(
    version,
    about,
    args_conflicts_with_subcommands = true,
    subcommand_negates_reqs = true
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Command>,

    /// プレビューする Markdown ファイル、またはディレクトリ(サブコマンドと同じ名前なら `./list` のように書く)
    #[arg(required = true)]
    pub path: Option<PathBuf>,

    /// バックグラウンドで動くサーバーとして起動する。skimd が自分を起動し直すときに付ける
    #[arg(long, hide = true)]
    pub server_id: Option<String>,
}

#[derive(Subcommand, Debug, PartialEq, Eq)]
pub enum Command {
    /// バックグラウンドで動いているサーバーを一覧する
    List,
    /// バックグラウンドで動いているサーバーを止める
    Stop {
        /// 止めるサーバーの ID
        #[arg(required_unless_present = "all")]
        id: Option<String>,
        /// すべて止める
        #[arg(long, conflicts_with = "id")]
        all: bool,
    },
}

/// サーバーが起動して記録を書くまで待つ時間。
const START_TIMEOUT: Duration = Duration::from_secs(5);

/// CLI の本体。
///
/// パスを指定すると、ドキュメントをブラウザでプレビューする。
/// ディレクトリを指定すると、そこをルートにして、README.md(なければ一覧の先頭)を開く。
/// ファイルを指定すると、その親ディレクトリをルートにして、そのファイルを開く。
/// サーバーはバックグラウンドで動かす(ADR 0013)。同じルートのサーバーが動いていれば、それを使う。
///
/// # Errors
///
/// 指定したパスが存在しないとき、Markdown ファイルでないとき、
/// ディレクトリに Markdown ファイルが 1 つもないとき、サーバーを起動できないとき、
/// 止めるサーバーが見つからないときにエラーを返す。
pub fn run(cli: &Cli) -> anyhow::Result<()> {
    let dir = record::dir();
    match &cli.command {
        Some(Command::List) => {
            for r in record::list(&dir) {
                println!(
                    "{}  http://127.0.0.1:{}  {}",
                    r.id,
                    r.port,
                    r.root.display()
                );
            }
            return Ok(());
        }
        Some(Command::Stop { id, all }) => return stop(&dir, id.as_deref(), *all),
        None => {}
    }

    let path = cli
        .path
        .as_deref()
        .ok_or_else(|| anyhow::anyhow!("path is required"))?;
    let (path, root, start) = resolve(path)?;

    if let Some(id) = &cli.server_id {
        let server = Server::bind()?;
        Record {
            id: id.clone(),
            pid: std::process::id(),
            port: server.port(),
            root: root.clone(),
        }
        .write(&dir)?;
        return server.serve(&root);
    }

    let record = match record::list(&dir).into_iter().find(|r| r.root == root) {
        Some(record) => record,
        None => start_in_background(&dir, &path)?,
    };
    let url = server::url(record.port, &start);
    println!("{}  {url}", record.id);
    open_browser(&url);
    Ok(())
}

/// 指定されたパスを確かめ、(絶対パス、ルート、最初に開くファイル)を返す。
fn resolve(path: &Path) -> anyhow::Result<(PathBuf, PathBuf, PathBuf)> {
    anyhow::ensure!(path.exists(), "{} not found", path.display());
    // URL にはファイルの絶対パスを入れるので(ADR 0011)、絶対パスにしておく
    let abs = path.canonicalize()?;

    if abs.is_dir() {
        let files = root::markdown_files(&abs);
        let Some(start) = root::start_page(&files) else {
            anyhow::bail!("no Markdown files in {}", path.display());
        };
        let start = abs.join(start);
        Ok((abs.clone(), abs, start))
    } else {
        anyhow::ensure!(
            root::is_markdown(&abs),
            "{} is not a Markdown file",
            path.display()
        );
        let root = abs.parent().unwrap_or(Path::new("/")).to_path_buf();
        Ok((abs.clone(), root, abs))
    }
}

/// 自分自身を `--server-id` 付きで起動し直し、サーバーが記録を書くまで待つ(ADR 0013)。
fn start_in_background(dir: &Path, path: &Path) -> anyhow::Result<Record> {
    std::fs::create_dir_all(dir)?;
    let id = record::new_id(dir);
    let log_path = record::log_path(dir, &id);
    let log = File::create(&log_path)?;
    let mut child = std::process::Command::new(std::env::current_exe()?)
        .arg("--server-id")
        .arg(&id)
        .arg(path)
        .stdin(Stdio::null())
        .stdout(log.try_clone()?)
        .stderr(log)
        // ターミナルで Ctrl+C を押しても、一緒に止まらないようにする
        .process_group(0)
        .spawn()?;

    let deadline = Instant::now() + START_TIMEOUT;
    loop {
        if let Some(record) = Record::read(dir, &id) {
            return Ok(record);
        }
        if let Some(status) = child.try_wait()? {
            let log = std::fs::read_to_string(&log_path).unwrap_or_default();
            record::remove(dir, &id);
            anyhow::bail!("server exited ({status}): {log}");
        }
        anyhow::ensure!(
            Instant::now() < deadline,
            "server did not start. See {}",
            log_path.display()
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// `id` のサーバー(`all` ならすべて)を止める。
fn stop(dir: &Path, id: Option<&str>, all: bool) -> anyhow::Result<()> {
    let records = record::list(dir);
    let targets: Vec<_> = records
        .iter()
        .filter(|r| all || Some(r.id.as_str()) == id)
        .collect();
    if let (false, Some(id)) = (all, id) {
        anyhow::ensure!(!targets.is_empty(), "no server with ID {id}");
    }
    for r in targets {
        r.stop(dir)?;
    }
    Ok(())
}

fn open_browser(url: &str) {
    if let Err(e) = webbrowser::open(url) {
        eprintln!("failed to open browser: {e}. Open {url} manually.");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Cli, clap::Error> {
        Cli::try_parse_from(std::iter::once("skimd").chain(args.iter().copied()))
    }

    #[test]
    fn cli_definition_is_valid() {
        use clap::CommandFactory;
        Cli::command().debug_assert();
    }

    #[test]
    fn path_is_parsed_as_path() {
        let cli = parse(&["docs/"]).unwrap();
        assert_eq!(cli.command, None);
        assert_eq!(cli.path, Some(PathBuf::from("docs/")));
    }

    #[test]
    fn path_named_like_subcommand_can_be_given_with_dot_slash() {
        let cli = parse(&["./list"]).unwrap();
        assert_eq!(cli.command, None);
        assert_eq!(cli.path, Some(PathBuf::from("./list")));
    }

    #[test]
    fn list_is_parsed_as_subcommand() {
        assert_eq!(parse(&["list"]).unwrap().command, Some(Command::List));
    }

    #[test]
    fn stop_takes_id_or_all() {
        assert_eq!(
            parse(&["stop", "a3f9"]).unwrap().command,
            Some(Command::Stop {
                id: Some("a3f9".into()),
                all: false
            })
        );
        assert_eq!(
            parse(&["stop", "--all"]).unwrap().command,
            Some(Command::Stop {
                id: None,
                all: true
            })
        );
        assert!(parse(&["stop"]).is_err());
        assert!(parse(&["stop", "a3f9", "--all"]).is_err());
    }

    #[test]
    fn path_is_required_without_subcommand() {
        assert!(parse(&[]).is_err());
    }

    #[test]
    fn path_and_subcommand_cannot_be_combined() {
        assert!(parse(&["list", "docs/"]).is_err());
    }
}
