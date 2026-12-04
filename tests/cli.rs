//! バイナリを実際に起動して、CLI としての約束(入力・出力・終了コード)を確かめる。

use assert_cmd::Command;
use predicates::str::starts_with;

fn cmd() -> Command {
    Command::cargo_bin("app").unwrap()
}

/// 成功して、エラー出力が空であることを確かめ、標準出力を返す。
fn stdout_of(cmd: &mut Command) -> String {
    let assert = cmd.assert().success().stderr("");
    String::from_utf8(assert.get_output().stdout.clone()).unwrap()
}

#[test]
fn greets_world_by_default() {
    assert_eq!(stdout_of(&mut cmd()), "Hello, world!\n");
}

#[test]
fn greets_given_name() {
    assert_eq!(stdout_of(cmd().arg("Rust")), "Hello, Rust!\n");
}

#[test]
fn help_shows_usage() {
    insta::assert_snapshot!(stdout_of(cmd().arg("--help")));
}

#[test]
fn blank_name_fails_with_exit_code_1() {
    cmd()
        .arg(" ")
        .assert()
        .code(1)
        .stdout("")
        .stderr(starts_with("Error: 名前が空です\n"));
}

#[test]
fn unknown_option_fails_with_exit_code_2() {
    cmd().arg("--no-such-option").assert().code(2).stdout("");
}
