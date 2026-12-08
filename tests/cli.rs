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
