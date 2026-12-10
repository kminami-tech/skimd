//! バイナリを実際に起動して、CLI としての約束(入力・出力・終了コード)を確かめる。

use assert_cmd::Command;

fn cmd() -> Command {
    Command::cargo_bin("skimd").unwrap()
}

/// 成功して、エラー出力が空であることを確かめ、標準出力を返す。
fn stdout_of(cmd: &mut Command) -> String {
    let assert = cmd.assert().success().stderr("");
    String::from_utf8(assert.get_output().stdout.clone()).unwrap()
}

#[test]
fn help_shows_usage() {
    insta::assert_snapshot!(stdout_of(cmd().arg("--help")));
}

#[test]
fn unknown_option_fails_with_exit_code_2() {
    cmd().arg("--no-such-option").assert().code(2).stdout("");
}

#[test]
fn missing_file_fails_with_exit_code_1() {
    cmd()
        .arg("no-such-file.md")
        .assert()
        .code(1)
        .stderr(predicates::str::contains("no-such-file.md"));
}

#[test]
fn non_markdown_file_fails_with_exit_code_1() {
    cmd()
        .arg("tests/cli.rs")
        .assert()
        .code(1)
        .stderr(predicates::str::contains("not a Markdown file"));
}

#[test]
fn directory_without_markdown_fails_with_exit_code_1() {
    let dir = std::env::temp_dir().join("skimd-empty-dir-test");
    std::fs::create_dir_all(&dir).unwrap();
    cmd()
        .arg(&dir)
        .assert()
        .code(1)
        .stderr(predicates::str::contains("no Markdown files"));
}

/// バックグラウンドのサーバーを試すための環境。記録のディレクトリを分け、ブラウザは開かない。
fn background_cmd(runtime_dir: &std::path::Path) -> Command {
    let mut cmd = cmd();
    cmd.env("XDG_RUNTIME_DIR", runtime_dir)
        .env("BROWSER", "true");
    cmd
}

/// 記録のディレクトリ。テストが失敗しても、落ちたときにサーバーをすべて止める。
struct RuntimeDir(std::path::PathBuf);

impl RuntimeDir {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}

impl std::ops::Deref for RuntimeDir {
    type Target = std::path::Path;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl Drop for RuntimeDir {
    fn drop(&mut self) {
        let _ = background_cmd(self).args(["stop", "--all"]).ok();
    }
}

/// `url` に GET して、ステータス行を返す。
fn status_line(url: &str) -> String {
    use std::io::{Read, Write};
    let rest = url.strip_prefix("http://").unwrap();
    let (host, path) = rest.split_at(rest.find('/').unwrap());
    let mut stream = std::net::TcpStream::connect(host).unwrap();
    write!(stream, "GET {path} HTTP/1.0\r\n\r\n").unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).unwrap();
    response.lines().next().unwrap().to_string()
}

#[test]
fn background_server_can_be_listed_reused_and_stopped() {
    let runtime_dir = RuntimeDir::new("skimd-cli-background");
    let fixture = std::fs::canonicalize("tests/fixtures").unwrap();

    // 起動すると、ID と URL を出してすぐ戻る
    let out = stdout_of(background_cmd(&runtime_dir).arg(&fixture));
    let (id, url) = out.trim().split_once("  ").unwrap();
    assert_eq!(id.len(), 4);
    assert!(status_line(url).ends_with(" 200 OK"));

    // 一覧に出る
    let list = stdout_of(background_cmd(&runtime_dir).arg("list"));
    assert!(list.starts_with(&format!("{id}  ")), "{list}");
    assert!(
        list.trim_end().ends_with(fixture.to_str().unwrap()),
        "{list}"
    );

    // 同じルートなら、同じサーバーを使う
    let again = stdout_of(background_cmd(&runtime_dir).arg(&fixture));
    assert_eq!(again, out);

    // 止めると、一覧から消え、つながらなくなる
    stdout_of(background_cmd(&runtime_dir).args(["stop", id]));
    assert_eq!(stdout_of(background_cmd(&runtime_dir).arg("list")), "");
    let port = url.split(['/', ':']).nth(4).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(200));
    assert!(std::net::TcpStream::connect(format!("127.0.0.1:{port}")).is_err());
}

#[test]
fn stop_all_stops_every_background_server() {
    let runtime_dir = RuntimeDir::new("skimd-cli-stop-all");
    stdout_of(background_cmd(&runtime_dir).arg("tests/fixtures"));
    stdout_of(background_cmd(&runtime_dir).arg("tests/fixtures/sub"));
    assert_eq!(
        stdout_of(background_cmd(&runtime_dir).arg("list"))
            .lines()
            .count(),
        2
    );

    stdout_of(background_cmd(&runtime_dir).args(["stop", "--all"]));
    assert_eq!(stdout_of(background_cmd(&runtime_dir).arg("list")), "");
}

#[test]
fn stop_unknown_id_fails_with_exit_code_1() {
    let runtime_dir = RuntimeDir::new("skimd-cli-stop-unknown");
    background_cmd(&runtime_dir)
        .args(["stop", "zzzz"])
        .assert()
        .code(1)
        .stderr(predicates::str::contains("no server with ID zzzz"));
}
